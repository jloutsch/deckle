//! What a PNG must not hand the `png` decoder, dealt with before it sees the file.
//!
//! - A `PLTE` (palette) chunk whose length is not a whole number of RGB entries makes the
//!   decoder read past the palette's end and panic while it reads the header, before any size
//!   check can run. Such a file is refused.
//! - `iCCP` (colour profile), `zTXt` and `iTXt` (compressed text) are unpacked by the decoder
//!   with no limit on their unpacked size, so a 1 MB file could make it allocate a gigabyte for
//!   a one-pixel picture. Deckle needs none of them to show or re-encode a picture, so they are
//!   left out.

use std::borrow::Cow;
use std::fmt;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// The chunks left out: compressed, and never needed for the picture.
const LEFT_OUT: [&[u8; 4]; 3] = [b"iCCP", b"zTXt", b"iTXt"];

/// A PNG the decoder must not be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadPng;

impl fmt::Display for BadPng {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("this PNG's palette is damaged")
    }
}

impl std::error::Error for BadPng {}

/// `bytes` as the PNG decoder may see them. Anything that is not a PNG, and a PNG with none of
/// the chunks above, comes back as it was; a PNG with any of them comes back without them. A
/// palette that is not whole RGB entries is an error. A chunk whose length runs past the end
/// of the file is cut off with everything after it: the decoder could not have read it whole,
/// and its type is not to be trusted (a profile claiming 2 GiB must not slip through). Nothing
/// after `IEND` is looked at.
pub fn defused(bytes: &[u8]) -> Result<Cow<'_, [u8]>, BadPng> {
    if !bytes.starts_with(SIGNATURE) {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut left_out = Vec::new();
    let mut at = SIGNATURE.len();
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let Some(end) = at.checked_add(12 + len).filter(|&end| end <= bytes.len()) else {
            left_out.push(at..bytes.len());
            break;
        };
        if kind == b"PLTE" && !len.is_multiple_of(3) {
            return Err(BadPng);
        }
        if LEFT_OUT.iter().any(|k| kind == *k) {
            left_out.push(at..end);
        }
        if kind == b"IEND" {
            break;
        }
        at = end;
    }
    if left_out.is_empty() {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut kept = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for range in left_out {
        kept.extend_from_slice(&bytes[from..range.start]);
        from = range.end;
    }
    kept.extend_from_slice(&bytes[from..]);
    Ok(Cow::Owned(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chunk with a zero CRC: the walk never checks it.
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0; 4]);
        out
    }

    fn file(chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        for c in chunks {
            out.extend_from_slice(c);
        }
        out
    }

    #[test]
    fn profile_and_compressed_text_are_left_out_and_the_rest_kept_in_order() {
        let ihdr = chunk(b"IHDR", &[1; 13]);
        let idat = chunk(b"IDAT", b"pixels");
        let text = chunk(b"tEXt", b"k\0v");
        let iend = chunk(b"IEND", &[]);
        let bytes = file(&[
            ihdr.clone(),
            chunk(b"iCCP", b"profile"),
            text.clone(),
            chunk(b"zTXt", b"z"),
            idat.clone(),
            chunk(b"iTXt", b"i"),
            iend.clone(),
        ]);
        assert_eq!(
            defused(&bytes).unwrap().into_owned(),
            file(&[ihdr, text, idat, iend])
        );
    }

    #[test]
    fn a_palette_must_be_whole_rgb_entries() {
        for len in [1, 2, 4, 5, 7, 769] {
            let bytes = file(&[chunk(b"PLTE", &vec![0; len])]);
            assert_eq!(defused(&bytes), Err(BadPng), "{len}");
        }
        for len in [0, 3, 768] {
            let bytes = file(&[chunk(b"PLTE", &vec![0; len])]);
            assert!(matches!(defused(&bytes), Ok(Cow::Borrowed(_))), "{len}");
        }
    }

    #[test]
    fn other_files_and_whole_pngs_come_back_as_they_were() {
        for bytes in [
            b"GIF89a".to_vec(),
            Vec::new(),
            SIGNATURE.to_vec(),
            // Fewer than 8 bytes left: no chunk header to read.
            [SIGNATURE.as_slice(), b"\0\0\0"].concat(),
            // Nothing after `IEND` is looked at.
            file(&[chunk(b"IEND", &[]), chunk(b"PLTE", &[0; 4])]),
        ] {
            assert!(matches!(defused(&bytes), Ok(Cow::Borrowed(_))));
        }
    }

    /// A chunk claiming more than the file holds is cut off with the rest, whatever its type:
    /// the decoder could not read it whole, and a profile must not get through that way.
    #[test]
    fn a_chunk_that_runs_past_the_end_is_cut_off() {
        let ihdr = chunk(b"IHDR", &[1; 13]);
        for claim in [7u32, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
            let mut iccp = claim.to_be_bytes().to_vec();
            iccp.extend_from_slice(b"iCCP\x78\x01profile");
            let bytes = file(&[ihdr.clone(), iccp]);
            assert_eq!(
                defused(&bytes).unwrap().into_owned(),
                file(std::slice::from_ref(&ihdr)),
                "{claim}"
            );
        }
        // A cut-short PLTE is cut off too, not refused: the decoder never reads it.
        let mut plte = 400u32.to_be_bytes().to_vec();
        plte.extend_from_slice(b"PLTE\0\0\0\0");
        let bytes = file(&[ihdr.clone(), plte]);
        assert_eq!(defused(&bytes).unwrap().into_owned(), file(&[ihdr]));
    }
}
