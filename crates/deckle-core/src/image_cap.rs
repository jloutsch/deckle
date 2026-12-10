// SPDX-License-Identifier: GPL-3.0-or-later
//! Decoding a picture a file or a site gave us, held to
//! [`MAX_IMAGE_PIXELS`](deckle_limits::MAX_IMAGE_PIXELS) (size-limits design): the size is read
//! from the header first, so a small file claiming a huge picture is refused before anything is
//! allocated or converted. A PNG goes through [`deckle_limits::png::defused`] first, and a
//! decoder panic is an error. Comic pages are not decoded through here: `image`'s own 512 MiB
//! limit bounds one page's decode, and fitting it to a screen (`deckle_comic::pages::fit`)
//! briefly needs about as much again for the resize's floating-point copy, so a page can peak
//! near twice that.

use std::borrow::Cow;
use std::io::Cursor;

use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageResult};

/// Whether a `width` × `height` picture is within the pixel limit.
pub fn fits(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) <= deckle_limits::MAX_IMAGE_PIXELS
}

/// The error for a picture over the pixel limit.
pub fn too_large() -> ImageError {
    ImageError::Limits(LimitError::from_kind(LimitErrorKind::DimensionError))
}

/// [`image::load_from_memory`], refusing a picture over the pixel limit before decoding it: by
/// its size, any GIF frame's size, and a JPEG's decode estimated from its header
/// ([`deckle_limits::picture`]), which may cost more than the picture.
pub fn load(bytes: &[u8]) -> ImageResult<DynamicImage> {
    let bytes = defused(bytes)?;
    if !decode_fits(&bytes) {
        return Err(too_large());
    }
    no_panic(|| {
        let (width, height) = image::ImageReader::new(Cursor::new(&*bytes))
            .with_guessed_format()?
            .into_dimensions()?;
        if !fits(width, height) {
            return Err(too_large());
        }
        image::load_from_memory(&bytes)
    })
}

/// The EXIF orientation `bytes` carry, read with the same guards as [`load`].
pub fn orientation(bytes: &[u8]) -> Option<Orientation> {
    let bytes = defused(bytes).ok()?;
    no_panic(|| {
        image::ImageReader::new(Cursor::new(&*bytes))
            .with_guessed_format()?
            .into_decoder()?
            .orientation()
    })
    .ok()
}

/// Whether a JPEG's decode fits ([`jpeg_fits`](deckle_limits::picture::jpeg_fits)) and every
/// GIF frame the pixel limit. Anything else fits here, and is held to its size.
fn decode_fits(bytes: &[u8]) -> bool {
    use deckle_limits::picture::{gif_largest_frame, jpeg_fits};
    jpeg_fits(bytes)
        && gif_largest_frame(bytes).is_none_or(|n| n <= deckle_limits::MAX_IMAGE_PIXELS)
}

/// [`deckle_limits::png::defused`], as an `image` error.
fn defused(bytes: &[u8]) -> ImageResult<Cow<'_, [u8]>> {
    deckle_limits::png::defused(bytes)
        .map_err(|e| ImageError::Decoding(DecodingError::new(ImageFormat::Png.into(), e)))
}

/// `decode`, with a panic inside it caught as a decoding error and not printed.
fn no_panic<T>(decode: impl FnOnce() -> ImageResult<T>) -> ImageResult<T> {
    deckle_limits::quietly(
        "the picture's decoder",
        std::panic::AssertUnwindSafe(decode),
    )
    .unwrap_or_else(|why| {
        Err(ImageError::Decoding(DecodingError::new(
            ImageFormatHint::Unknown,
            why,
        )))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    /// A 1×1 GIF whose header claims `w` × `h`.
    fn gif_claiming(w: u16, h: u16) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1, 1, image::Rgb([1, 2, 3]))
            .write_to(&mut out, image::ImageFormat::Gif)
            .unwrap();
        let mut gif = out.into_inner();
        gif[6..8].copy_from_slice(&w.to_le_bytes());
        gif[8..10].copy_from_slice(&h.to_le_bytes());
        gif
    }

    /// A PNG chunk: length, type, data and CRC.
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
        out
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(data).unwrap();
        z.finish().unwrap()
    }

    /// A 1×1 PNG of colour type `color` (2 RGB, 3 palette), with `extra` chunks after `IHDR`.
    fn png(color: u8, extra: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend(chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, color, 0, 0, 0]));
        for c in extra {
            out.extend_from_slice(c);
        }
        let row: &[u8] = if color == 3 { &[0, 0] } else { &[0, 9, 9, 9] };
        out.extend(chunk(b"IDAT", &zlib(row)));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    /// A palette PNG whose `PLTE` is `len` bytes long.
    fn palette_png(len: usize) -> Vec<u8> {
        png(3, &[chunk(b"PLTE", &vec![7; len])])
    }

    #[test]
    fn a_palette_that_is_not_whole_entries_is_refused_not_a_crash() {
        assert_eq!(palette_png(4).len(), 83);
        for len in [1, 2, 4, 5, 7, 767] {
            let e = load(&palette_png(len)).unwrap_err();
            assert!(matches!(e, ImageError::Decoding(_)), "{len}: {e}");
            assert!(orientation(&palette_png(len)).is_none());
        }
        for len in [3, 6, 768] {
            let img = load(&palette_png(len)).unwrap();
            assert_eq!((img.width(), img.height()), (1, 1));
        }
    }

    /// A colour profile and compressed text are left out before decoding: the decoder unpacks
    /// them with no limit, so a 1 MB file could make it allocate a gigabyte for one pixel.
    #[test]
    fn a_png_colour_profile_and_compressed_text_are_not_unpacked() {
        let flood = zlib(&vec![0; 16 << 20]);
        let mut iccp = b"p\0\0".to_vec();
        iccp.extend_from_slice(&flood);
        let mut ztxt = b"k\0\0".to_vec();
        ztxt.extend_from_slice(&flood);
        let mut itxt = b"k\0\x01\0\0\0".to_vec();
        itxt.extend_from_slice(&flood);
        let bytes = png(
            2,
            &[
                chunk(b"iCCP", &iccp),
                chunk(b"zTXt", &ztxt),
                chunk(b"iTXt", &itxt),
            ],
        );
        let kept = defused(&bytes).unwrap();
        for kind in [b"iCCP", b"zTXt", b"iTXt"] {
            assert!(!kept.windows(4).any(|w| w == kind));
        }
        assert!(kept.windows(4).any(|w| w == b"IDAT"));
        let img = load(&bytes).unwrap();
        assert_eq!(img.to_rgb8().get_pixel(0, 0).0, [9, 9, 9]);
        // A PNG with none of them, and anything that isn't a PNG, is decoded as it came.
        assert!(matches!(defused(&palette_png(3)), Ok(Cow::Borrowed(_))));
        assert!(matches!(defused(&gif_claiming(1, 1)), Ok(Cow::Borrowed(_))));
    }

    /// A 16×16 baseline JPEG from `image`, its frame header changed to `marker` and `w` × `h`.
    fn jpeg_claiming(marker: u8, w: u16, h: u16) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(16, 16, image::Rgb([1, 2, 3]))
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        let mut jpeg = out.into_inner();
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        jpeg[sof + 1] = marker;
        jpeg[sof + 5..sof + 7].copy_from_slice(&h.to_be_bytes());
        jpeg[sof + 7..sof + 9].copy_from_slice(&w.to_be_bytes());
        jpeg
    }

    /// A progressive JPEG keeps its coefficients until the last scan, uncounted by `image`: a
    /// 10,000 × 10,000 claim in a file of a few hundred bytes took 900 MB to decode.
    #[test]
    fn a_progressive_jpeg_too_costly_to_decode_is_refused_before_decoding() {
        let e = load(&jpeg_claiming(0xC2, 10_000, 10_000)).unwrap_err();
        assert!(matches!(e, ImageError::Limits(_)), "{e}");
        // 7,000 × 7,000 progressive needs 441 MB, under the limit: the decoder sees it.
        assert!(decode_fits(&jpeg_claiming(0xC2, 7_000, 7_000)));
        assert!(load(&jpeg_claiming(0xC0, 16, 16)).is_ok());
    }

    /// `image` reports a GIF's logical screen as its size; a frame larger than the screen was
    /// decoded whole, past the pixel limit.
    #[test]
    fn a_gif_frame_over_the_pixel_limit_is_refused_whatever_the_screen() {
        let mut gif = gif_claiming(1, 1);
        let frame = gif.iter().position(|&b| b == 0x2C).unwrap();
        gif[frame + 5..frame + 7].copy_from_slice(&11_000u16.to_le_bytes());
        gif[frame + 7..frame + 9].copy_from_slice(&11_000u16.to_le_bytes());
        let e = load(&gif).unwrap_err();
        assert!(matches!(e, ImageError::Limits(_)), "{e}");
    }

    #[test]
    fn a_decoder_panic_is_an_error() {
        let e = no_panic::<()>(|| panic!("inside the decoder")).unwrap_err();
        assert!(e.to_string().contains("inside the decoder"), "{e}");
        assert_eq!(no_panic(|| Ok(1)).unwrap(), 1);
    }

    #[test]
    fn a_picture_over_the_pixel_limit_is_refused_before_decoding() {
        // 110 megapixels: under `image`'s own 512 MiB, over Deckle's 100 megapixels.
        let e = load(&gif_claiming(11_000, 10_000)).unwrap_err();
        assert!(matches!(e, ImageError::Limits(_)), "{e}");
        assert!(load(&gif_claiming(1, 1)).is_ok());
        assert!(fits(10_000, 10_000) && !fits(10_001, 10_000));
    }
}
