//! What a JPEG or GIF header says its decode will cost, read before the decoder runs.
//!
//! - A progressive JPEG keeps every component's DCT coefficients in memory until the last scan,
//!   2 bytes a sample, on top of the decoded picture, and `image` does not count them against
//!   its allocation limit. A file of a few hundred bytes can claim 10,000 × 10,000 and cost
//!   900 MB. With the `jpeg` feature, [`jpeg_fits`] estimates the whole decode from the header
//!   and holds it to [`MAX_DECODE_BYTES`]. The header is read by `image`'s own JPEG decoder
//!   (`zune-jpeg`), with the options `image` gives it, so the size and frame type are the ones
//!   the decode will use: a reader of our own can be led to a different frame header than the
//!   decoder's (a second frame type it skips, a stray byte it steps over).
//! - A GIF frame can be larger than the GIF's own logical screen, which is all `image` reports
//!   as its size. [`gif_largest_frame`] reads every frame's size, for a caller to hold to the
//!   pixel limit.

/// The memory one picture's decode may take: `image`'s own default allocation limit, applied
/// here to what that limit does not count.
pub const MAX_DECODE_BYTES: u64 = 512 * 1024 * 1024;

/// Whether `bytes` may be decoded as far as their JPEG header goes: anything that is not a JPEG
/// (by `image`'s own test, the first three bytes), or a JPEG whose [`jpeg_decode_bytes`] is
/// within [`MAX_DECODE_BYTES`]. A JPEG whose header the decoder can't read does not fit: its
/// decode would fail anyway.
#[cfg(feature = "jpeg")]
pub fn jpeg_fits(bytes: &[u8]) -> bool {
    !bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || jpeg_decode_bytes(bytes).is_some_and(|n| n <= MAX_DECODE_BYTES)
}

/// The most memory a JPEG's decode can take, from its header as `image`'s decoder reads it:
/// the picture as `image` gives it (3 bytes a pixel, 1 in grey), and for a progressive JPEG 2
/// bytes a pixel for each component, as if none were subsampled. Measured against `image`
/// 0.25: baseline within 4%, progressive 4:4:4 and CMYK within 2%, progressive 4:2:0 a third
/// over (its colour is quarter size). `None` when the header doesn't read.
#[cfg(feature = "jpeg")]
pub fn jpeg_decode_bytes(bytes: &[u8]) -> Option<u64> {
    use zune_core::bytestream::ZCursor;
    use zune_core::options::DecoderOptions;
    let info = crate::quietly("the JPEG header reader", || {
        // As `image::codecs::jpeg::JpegDecoder` sets them.
        let options = DecoderOptions::default()
            .set_strict_mode(false)
            .set_max_width(usize::MAX)
            .set_max_height(usize::MAX);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        decoder.decode_headers().ok()?;
        decoder.info()
    })
    .ok()??;
    let pixels = u64::from(info.width) * u64::from(info.height);
    let components = u64::from(info.components);
    let picture = pixels * if components == 1 { 1 } else { 3 };
    let coefficients = if info.sof.is_progressive() {
        2 * pixels * components
    } else {
        0
    };
    Some(picture + coefficients)
}

/// The pixels of the largest frame in `bytes`, if they are a GIF: each image descriptor's
/// width × height, up to the trailer or the end of what reads. `None` for anything else.
pub fn gif_largest_frame(bytes: &[u8]) -> Option<u64> {
    if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return None;
    }
    let mut largest = 0;
    let packed = *bytes.get(10)?;
    let mut at = 13 + colour_table(packed);
    // Data sub-blocks: a length byte, that many bytes, until a length of 0.
    let skip_blocks = |mut at: usize| -> Option<usize> {
        loop {
            let len = usize::from(*bytes.get(at)?);
            at += 1 + len;
            if len == 0 {
                return Some(at);
            }
        }
    };
    loop {
        match bytes.get(at) {
            Some(0x2C) => {
                let Some(d) = bytes.get(at + 1..at + 10) else {
                    break;
                };
                let w = u64::from(u16::from_le_bytes([d[4], d[5]]));
                let h = u64::from(u16::from_le_bytes([d[6], d[7]]));
                largest = largest.max(w * h);
                // The LZW minimum code size, then the image data.
                at += 10 + colour_table(d[8]) + 1;
            }
            Some(0x21) => at += 2,
            _ => break,
        }
        let Some(next) = skip_blocks(at) else { break };
        at = next;
    }
    Some(largest)
}

/// The size of the colour table a GIF's packed byte says follows it.
fn colour_table(packed: u8) -> usize {
    if packed & 0x80 == 0 {
        0
    } else {
        3 << ((packed & 0x07) + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16 × 16 baseline JPEG from `image`, in `color`, its frame header changed to `marker`
    /// and `w` × `h`.
    #[cfg(feature = "jpeg")]
    fn jpeg(marker: u8, w: u16, h: u16, color: image::ColorType) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            16,
            16,
            image::Rgb([1, 2, 3]),
        ));
        let img = match color {
            image::ColorType::L8 => image::DynamicImage::ImageLuma8(img.to_luma8()),
            _ => img,
        };
        img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        let mut jpeg = out.into_inner();
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        jpeg[sof + 1] = marker;
        jpeg[sof + 5..sof + 7].copy_from_slice(&h.to_be_bytes());
        jpeg[sof + 7..sof + 9].copy_from_slice(&w.to_be_bytes());
        jpeg
    }

    #[cfg(feature = "jpeg")]
    #[test]
    fn a_jpeg_decode_is_estimated_from_the_decoders_own_header_read() {
        use image::ColorType::{L8, Rgb8};
        let px = 10_000 * 10_000;
        assert_eq!(
            jpeg_decode_bytes(&jpeg(0xC0, 10_000, 10_000, Rgb8)),
            Some(3 * px)
        );
        assert_eq!(jpeg_decode_bytes(&jpeg(0xC0, 10_000, 10_000, L8)), Some(px));
        assert_eq!(
            jpeg_decode_bytes(&jpeg(0xC2, 10_000, 10_000, Rgb8)),
            Some(9 * px)
        );
        assert_eq!(
            jpeg_decode_bytes(&jpeg(0xC2, 10_000, 10_000, L8)),
            Some(3 * px)
        );
        assert!(!jpeg_fits(&jpeg(0xC2, 10_000, 10_000, Rgb8)));
        assert!(jpeg_fits(&jpeg(0xC0, 10_000, 10_000, Rgb8)));
        assert!(jpeg_fits(&jpeg(0xC2, 7_000, 7_000, Rgb8)));
    }

    /// Changes that once led a header reader of our own to another frame header than the
    /// decoder's, or to none, letting a 10,000 × 10,000 progressive JPEG through (found by the
    /// adversarial review of this guard). Each must still be measured as the decoder reads it.
    #[cfg(feature = "jpeg")]
    #[test]
    fn a_jpeg_is_measured_as_the_decoder_reads_it_whatever_comes_before_its_frame() {
        let big = jpeg(0xC2, 10_000, 10_000, image::ColorType::Rgb8);
        let sof = big.windows(2).position(|m| m == [0xFF, 0xC2]).unwrap();
        let before_sof = |insert: &[u8]| [&big[..sof], insert, &big[sof..]].concat();
        let after_soi = |insert: &[u8]| [&big[..2], insert, &big[2..]].concat();
        for (what, bytes) in [
            (
                "an 8 × 8 lossless frame header first",
                after_soi(&[0xFF, 0xC3, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]),
            ),
            ("a stray byte", before_sof(&[0])),
            ("FF 00", before_sof(&[0xFF, 0])),
            ("RST0 in the header", after_soi(&[0xFF, 0xD0])),
            (
                "an APP0 of length 6",
                after_soi(&[0xFF, 0xE0, 0, 6, b'J', b'F', b'I', b'F']),
            ),
        ] {
            assert!(
                !jpeg_fits(&bytes),
                "{what}: {:?}",
                jpeg_decode_bytes(&bytes)
            );
        }
    }

    #[cfg(feature = "jpeg")]
    #[test]
    fn a_jpeg_whose_header_does_not_read_does_not_fit_and_anything_else_does() {
        assert!(!jpeg_fits(&[0xFF, 0xD8, 0xFF]));
        assert!(!jpeg_fits(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]));
        for other in [&b"GIF89a"[..], b"\x89PNG", b"", &[0xFF, 0xD8]] {
            assert!(jpeg_fits(other));
        }
    }

    /// Tampered GIFs never panic the frame reader, and never read past the end.
    #[test]
    fn tampered_gifs_never_panic_the_frame_reader() {
        let seeds = [gif((1, 1), &[(9, 9), (20, 20)]), gif((10, 10), &[])];
        let mut rng = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        for _ in 0..50_000 {
            let mut bytes = seeds[next() as usize % seeds.len()].clone();
            for _ in 0..1 + next() % 6 {
                let at = next() as usize % (bytes.len() + 1);
                match next() % 3 {
                    0 if at < bytes.len() => bytes[at] = next() as u8,
                    1 => bytes.truncate(at),
                    _ => bytes.insert(at, next() as u8),
                }
            }
            let _ = gif_largest_frame(&bytes);
        }
    }

    /// A GIF with a `screen` logical screen and one frame of each size in `frames`.
    fn gif(screen: (u16, u16), frames: &[(u16, u16)]) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend_from_slice(&screen.0.to_le_bytes());
        out.extend_from_slice(&screen.1.to_le_bytes());
        // A 2-colour global table.
        out.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
        for &(w, h) in frames {
            // A graphic control extension, then the frame with a 2-colour local table.
            out.extend_from_slice(&[0x21, 0xF9, 4, 0, 0, 0, 0, 0]);
            out.push(0x2C);
            out.extend_from_slice(&[0, 0, 0, 0]);
            out.extend_from_slice(&w.to_le_bytes());
            out.extend_from_slice(&h.to_le_bytes());
            out.extend_from_slice(&[0x80, 0, 0, 0, 1, 1, 1, 2, 2, 0x44, 0x01, 0]);
        }
        out.push(0x3B);
        out
    }

    #[test]
    fn every_gif_frame_is_measured_not_only_the_screen() {
        assert_eq!(
            gif_largest_frame(&gif((1, 1), &[(11_000, 11_000)])),
            Some(121_000_000)
        );
        assert_eq!(
            gif_largest_frame(&gif((10, 10), &[(10, 10), (300, 200), (5, 5)])),
            Some(60_000)
        );
        assert_eq!(gif_largest_frame(&gif((10, 10), &[])), Some(0));
        // Cut short: what was read is kept.
        let mut cut = gif((1, 1), &[(9, 9), (20, 20)]);
        cut.truncate(cut.len() - 6);
        assert_eq!(gif_largest_frame(&cut), Some(400));
        assert_eq!(gif_largest_frame(b"\x89PNG"), None);
    }
}
