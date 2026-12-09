// SPDX-License-Identifier: GPL-3.0-or-later
//! What happens to a page image (fixed-layout spec §7.1): a spread cut in half at import, and a
//! page fitted to a device's screen, grey on a black-and-white one, at finish.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat};

/// A device's screen in pixels, portrait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub color: bool,
}

/// `bytes` decoded as `format`. A PNG goes through [`deckle_limits::png::defused`] first, a
/// JPEG whose decode would pass `image`'s own allocation limit is refused ([`jpeg_fits`]), and
/// a decoder panic is an error, not a crash.
pub(crate) fn decode(bytes: &[u8], format: ImageFormat) -> Result<DynamicImage, String> {
    let bytes = deckle_limits::png::defused(bytes).map_err(|e| e.to_string())?;
    if !jpeg_fits(&bytes) {
        return Err("this page is too large to decode".to_owned());
    }
    deckle_limits::quietly("the page's decoder", || {
        image::load_from_memory_with_format(&bytes, format)
    })?
    .map_err(|e| e.to_string())
}

/// Whether a JPEG page's decode fits `image`'s own allocation limit, the bound on a page's
/// decode. A progressive JPEG's coefficients are not counted by that limit, so they are
/// estimated from the header ([`deckle_limits::picture::jpeg_fits`]). Anything that is not a
/// JPEG fits here.
pub(crate) fn jpeg_fits(bytes: &[u8]) -> bool {
    deckle_limits::picture::jpeg_fits(bytes)
}

/// JPEG quality for a fitted page.
const FIT_QUALITY: u8 = 85;
/// JPEG quality for a spread's halves, which may be fitted again later.
const SPLIT_QUALITY: u8 = 90;

/// `bytes` fitted to `screen`: scaled down to fit (never up), grey on a black-and-white screen,
/// and re-encoded in its own format (KF8 markup names each image's type). `None` when it already
/// fits as it is; an error when it isn't an image that decodes.
pub fn fit(bytes: &[u8], screen: Screen) -> Result<Option<Vec<u8>>, String> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    let img = decode(bytes, format)?;
    let too_big = img.width() > screen.width || img.height() > screen.height;
    let grey = matches!(img.color(), image::ColorType::L8 | image::ColorType::La8);
    if !too_big && (screen.color || grey) {
        return Ok(None);
    }
    let img = if too_big {
        img.resize(
            screen.width,
            screen.height,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let img = if screen.color {
        img
    } else {
        DynamicImage::ImageLuma8(img.to_luma8())
    };
    encode(&img, format, FIT_QUALITY).map(Some)
}

/// A comic EPUB (Deckle's own, from [`crate::convert`]) with each page image under `images/`
/// passed through [`fit`]: what an EPUB reader gets (fixed-layout spec §5, §7.1). A page that
/// won't decode stays as it was; the count of those comes back with the bytes.
pub fn fit_epub(epub: &[u8], screen: Screen) -> Result<(Vec<u8>, usize), String> {
    use deckle_limits::{MAX_COMIC_BYTES, MAX_COMIC_PAGE_BYTES};
    use std::io::Write;
    let mut zin = zip::ZipArchive::new(Cursor::new(epub)).map_err(|e| e.to_string())?;
    crate::check_declared_sizes(&zin, MAX_COMIC_PAGE_BYTES, MAX_COMIC_BYTES)
        .map_err(|e| e.to_string())?;
    let mut budget = deckle_limits::Budget::new(MAX_COMIC_BYTES);
    let mut zout = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut failed = 0;
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map_err(|e| e.to_string())?.into_owned();
        let mut bytes = budget
            .read(&mut f, MAX_COMIC_PAGE_BYTES)
            .map_err(|e| format!("{name}: {e}"))?;
        let page = name.contains("/images/") && image::guess_format(&bytes).is_ok();
        if page {
            match fit(&bytes, screen) {
                Ok(Some(fitted)) => bytes = fitted,
                Ok(None) => {}
                Err(_) => failed += 1,
            }
        }
        // `mimetype` and images stored, the rest deflated, as the importer writes them.
        let method = if name == "mimetype" || page {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        zout.start_file(
            name.as_str(),
            zip::write::SimpleFileOptions::default().compression_method(method),
        )
        .map_err(|e| e.to_string())?;
        zout.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let out = zout.finish().map_err(|e| e.to_string())?;
    Ok((out.into_inner(), failed))
}

/// Which half of a spread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Left,
    Right,
}

/// The `half` of a landscape page, re-encoded in its own format (a GIF's as PNG), with that
/// format.
pub fn split(bytes: &[u8], half: Half) -> Result<(Vec<u8>, ImageFormat), String> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    let img = decode(bytes, format)?;
    let (w, h) = (img.width(), img.height());
    let left = w / 2;
    let cut = match half {
        Half::Left => img.crop_imm(0, 0, left, h),
        Half::Right => img.crop_imm(left, 0, w - left, h),
    };
    let format = if format == ImageFormat::Gif {
        ImageFormat::Png
    } else {
        format
    };
    Ok((encode(&cut, format, SPLIT_QUALITY)?, format))
}

/// The pixel size of `half` of a `width`-wide page.
pub fn half_width(width: u32, half: Half) -> u32 {
    match half {
        Half::Left => width / 2,
        Half::Right => width - width / 2,
    }
}

fn encode(img: &DynamicImage, format: ImageFormat, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
            // JPEG has no alpha: grey stays one channel, anything else becomes RGB.
            let r = match img {
                DynamicImage::ImageLuma8(l) => l.write_with_encoder(enc),
                other => other.to_rgb8().write_with_encoder(enc),
            };
            r.map_err(|e| e.to_string())?;
            return Ok(ensure_jfif(buf.into_inner()));
        }
        ImageFormat::Gif => DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut buf, format),
        _ => img.write_to(&mut buf, format),
    }
    .map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}

/// A JFIF APP0 segment after SOI when the encoder wrote none (as `normalize` does for covers:
/// Kindles read JFIF most reliably).
fn ensure_jfif(jpeg: Vec<u8>) -> Vec<u8> {
    if jpeg.len() > 4 && jpeg[0..2] == [0xFF, 0xD8] && jpeg[2..4] != [0xFF, 0xE0] {
        let mut out = Vec::with_capacity(jpeg.len() + 18);
        out.extend_from_slice(&[0xFF, 0xD8]);
        out.extend_from_slice(&[
            0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
            0x00, 0x01, 0x00, 0x00,
        ]);
        out.extend_from_slice(&jpeg[2..]);
        out
    } else {
        jpeg
    }
}

/// A 1×1 palette PNG whose `PLTE` is 4 bytes, not whole RGB entries: before the PNG guards it
/// panicked the decoder while it read the header.
#[cfg(test)]
pub(crate) fn damaged_palette_png() -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&[0, 0]).unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 3, 0, 0, 0]);
    chunk(&mut out, b"PLTE", &[7; 4]);
    chunk(&mut out, b"IDAT", &z.finish().unwrap());
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                image::Rgb([200, 30, 30])
            } else {
                image::Rgb([30, 30, 200])
            }
        });
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    const KINDLE: Screen = Screen {
        width: 1264,
        height: 1680,
        color: false,
    };

    #[test]
    fn a_big_page_is_scaled_to_fit_keeping_its_shape_and_turned_grey() {
        // A quarter-size stand-in for a 3000×4000 scan on a 1264×1680 Kindle (fast in debug).
        let small = Screen {
            width: 316,
            height: 420,
            color: false,
        };
        let fitted = fit(&image(750, 1000, ImageFormat::Jpeg), small)
            .unwrap()
            .unwrap();
        assert_eq!(&fitted[2..4], [0xFF, 0xE0], "JFIF");
        let img = image::load_from_memory(&fitted).unwrap();
        assert_eq!(image::guess_format(&fitted).unwrap(), ImageFormat::Jpeg);
        assert!(img.width() <= 316 && img.height() <= 420);
        // 3:4 kept: the height is the limit.
        assert_eq!((img.width(), img.height()), (315, 420));
        assert_eq!(img.color(), image::ColorType::L8);
    }

    #[test]
    fn a_small_page_is_never_scaled_up_but_still_greyed() {
        let png = image(300, 400, ImageFormat::Png);
        let fitted = fit(&png, KINDLE).unwrap().unwrap();
        assert_eq!(image::guess_format(&fitted).unwrap(), ImageFormat::Png);
        let img = image::load_from_memory(&fitted).unwrap();
        assert_eq!((img.width(), img.height()), (300, 400));
        assert_eq!(img.color(), image::ColorType::L8);
        // Already grey and small: left alone. On a colour screen, a small colour page too.
        assert_eq!(fit(&fitted, KINDLE).unwrap(), None);
        let colour = Screen {
            color: true,
            ..KINDLE
        };
        assert_eq!(fit(&png, colour).unwrap(), None);
    }

    #[test]
    fn a_gif_stays_a_gif_and_junk_is_an_error() {
        let fitted = fit(
            &image(300, 450, ImageFormat::Gif),
            Screen {
                width: 200,
                ..KINDLE
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(image::guess_format(&fitted).unwrap(), ImageFormat::Gif);
        assert!(fit(b"not an image", KINDLE).is_err());
    }

    #[test]
    fn a_progressive_jpeg_too_costly_to_decode_is_an_error() {
        let mut jpeg = image(16, 16, ImageFormat::Jpeg);
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        jpeg[sof + 1] = 0xC2;
        jpeg[sof + 5..sof + 9].copy_from_slice(&[0x34, 0x3A, 0x34, 0x3A]);
        assert!(!jpeg_fits(&jpeg));
        assert!(fit(&jpeg, KINDLE).is_err());
        assert!(split(&jpeg, Half::Left).is_err());
        assert!(jpeg_fits(&image(16, 16, ImageFormat::Jpeg)));
    }

    #[test]
    fn a_damaged_png_palette_is_an_error_not_a_crash() {
        let png = damaged_palette_png();
        assert!(fit(&png, KINDLE).is_err());
        assert!(split(&png, Half::Left).is_err());
    }

    #[test]
    fn a_spread_splits_into_its_halves() {
        let spread = image(201, 100, ImageFormat::Png);
        let (left, f) = split(&spread, Half::Left).unwrap();
        let (right, _) = split(&spread, Half::Right).unwrap();
        assert_eq!(f, ImageFormat::Png);
        let (l, r) = (
            image::load_from_memory(&left).unwrap().to_rgb8(),
            image::load_from_memory(&right).unwrap().to_rgb8(),
        );
        assert_eq!((l.width(), r.width()), (100, 101));
        assert_eq!(
            (half_width(201, Half::Left), half_width(201, Half::Right)),
            (100, 101)
        );
        assert_eq!(l.get_pixel(50, 50).0, [200, 30, 30]);
        assert_eq!(r.get_pixel(50, 50).0, [30, 30, 200]);
        let (_, f) = split(&image(40, 20, ImageFormat::Gif), Half::Left).unwrap();
        assert_eq!(f, ImageFormat::Png);
    }
}
