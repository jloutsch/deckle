// SPDX-License-Identifier: GPL-3.0-or-later
//! Tampered PNGs through the picture guards (`deckle_limits::png::defused`, `image_cap`).
//!
//! Each case starts from a valid PNG, changes its chunks (bytes, lengths, order, header fields,
//! chunks added that the decoder treats specially) and writes their CRCs again, so the decoder
//! reads past the CRC check into the chunk. Three things must hold for every case:
//!
//! - The input checks alone, with no panic catcher, keep the decoder from panicking. This is
//!   the check that fails if the decoder can be crashed in a new way: the catcher in
//!   `image_cap` would hide it.
//! - No colour profile or compressed text chunk reaches the decoder.
//! - `image_cap::load` and `orientation` return.
//!
//! `DECKLE_PNG_FUZZ_CASES` sets the number of cases (default 3,000), and `DECKLE_PNG_FUZZ_SEED`
//! the starting seed, for a longer run by hand.

use std::io::{Cursor, Write};

use deckle_core::image_cap;
use deckle_limits::png::defused;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const LEFT_OUT: [&[u8; 4]; 3] = [b"iCCP", b"zTXt", b"iTXt"];

/// Chunks the decoder reads specially, added at random.
const KINDS: [&[u8; 4]; 20] = [
    b"PLTE", b"tRNS", b"iCCP", b"zTXt", b"iTXt", b"tEXt", b"sBIT", b"gAMA", b"cHRM", b"sRGB",
    b"bKGD", b"hIST", b"sPLT", b"pHYs", b"eXIf", b"acTL", b"fcTL", b"fdAT", b"IDAT", b"IEND",
];

struct Chunk {
    kind: [u8; 4],
    data: Vec<u8>,
    /// A length field that lies about the data, when set.
    claimed: Option<u32>,
    bad_crc: bool,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}

fn chunks_of(png: &[u8]) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut at = SIGNATURE.len();
    while at + 12 <= png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        out.push(Chunk {
            kind: png[at + 4..at + 8].try_into().unwrap(),
            data: png[at + 8..at + 8 + len].to_vec(),
            claimed: None,
            bad_crc: false,
        });
        at += 12 + len;
    }
    out
}

fn assemble(chunks: &[Chunk]) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    for c in chunks {
        let mut crc = flate2::Crc::new();
        crc.update(&c.kind);
        crc.update(&c.data);
        let len = c.claimed.unwrap_or(c.data.len() as u32);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&c.kind);
        out.extend_from_slice(&c.data);
        out.extend_from_slice(&(crc.sum() ^ u32::from(c.bad_crc)).to_be_bytes());
    }
    out
}

/// A palette PNG, `side` × `side` at `depth` bits, with `entries` colours and a `tRNS`. An
/// interlaced one must be 1 × 1, where Adam7's one pass is the whole picture.
fn palette_png(side: u32, depth: u8, entries: usize, interlace: u8) -> Vec<u8> {
    let row = 1 + (side as usize * depth as usize).div_ceil(8);
    let mut pixels = vec![0u8; row * side as usize];
    for (i, b) in pixels.iter_mut().enumerate() {
        if i % row != 0 {
            *b = (i * 37) as u8 & if depth == 8 { 0xff } else { 0x55 };
        }
    }
    let ihdr = [
        &side.to_be_bytes()[..],
        &side.to_be_bytes(),
        &[depth, 3, 0, 0, interlace],
    ]
    .concat();
    let chunks = [
        Chunk {
            kind: *b"IHDR",
            data: ihdr,
            claimed: None,
            bad_crc: false,
        },
        Chunk {
            kind: *b"PLTE",
            data: vec![90; entries * 3],
            claimed: None,
            bad_crc: false,
        },
        Chunk {
            kind: *b"tRNS",
            data: vec![128; entries.min(4)],
            claimed: None,
            bad_crc: false,
        },
        Chunk {
            kind: *b"IDAT",
            data: zlib(&pixels),
            claimed: None,
            bad_crc: false,
        },
        Chunk {
            kind: *b"IEND",
            data: Vec::new(),
            claimed: None,
            bad_crc: false,
        },
    ];
    assemble(&chunks)
}

/// Valid PNGs to start from: the `image` encoder's colour types, and palettes it can't write.
fn seeds() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let encode = |img: image::DynamicImage| {
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    };
    let rgb = image::RgbImage::from_fn(5, 3, |x, y| image::Rgb([x as u8 * 40, y as u8 * 80, 7]));
    let base = image::DynamicImage::ImageRgb8(rgb);
    out.push(encode(base.clone()));
    out.push(encode(image::DynamicImage::ImageRgba8(base.to_rgba8())));
    out.push(encode(image::DynamicImage::ImageLuma8(base.to_luma8())));
    out.push(encode(image::DynamicImage::ImageLumaA8(
        base.to_luma_alpha8(),
    )));
    out.push(encode(image::DynamicImage::ImageLuma16(base.to_luma16())));
    out.push(encode(image::DynamicImage::ImageRgb16(base.to_rgb16())));
    for (side, depth, entries, interlace) in [
        (1, 8, 1, 0),
        (1, 8, 1, 1),
        (4, 8, 16, 0),
        (8, 1, 2, 0),
        (8, 2, 4, 0),
        (8, 4, 16, 0),
    ] {
        out.push(palette_png(side, depth, entries, interlace));
    }
    out
}

fn tamper(chunks: &mut Vec<Chunk>, rng: &mut Rng) {
    if chunks.is_empty() {
        chunks.push(Chunk {
            kind: *b"IHDR",
            data: rng.bytes(13),
            claimed: None,
            bad_crc: false,
        });
        return;
    }
    let i = rng.below(chunks.len());
    match rng.below(10) {
        0 => {
            for _ in 0..1 + rng.below(3) {
                if !chunks[i].data.is_empty() {
                    let at = rng.below(chunks[i].data.len());
                    chunks[i].data[at] = rng.next() as u8;
                }
            }
        }
        1 => {
            let len = rng.below(chunks[i].data.len() * 2 + 8);
            let extra = rng.bytes(len.saturating_sub(chunks[i].data.len()));
            chunks[i].data.truncate(len);
            chunks[i].data.extend(extra);
        }
        2 => {
            let kind = *rng.pick(&KINDS);
            let len = match &kind {
                b"PLTE" | b"tRNS" | b"hIST" | b"sPLT" => rng.below(800),
                _ => rng.below(64),
            };
            let mut data = rng.bytes(len);
            if LEFT_OUT.contains(&&kind) || rng.below(4) == 0 {
                data.extend(zlib(&vec![0; rng.below(4096)]));
            }
            chunks.insert(
                rng.below(chunks.len() + 1),
                Chunk {
                    kind,
                    data,
                    claimed: None,
                    bad_crc: false,
                },
            );
        }
        3 => {
            let c = &chunks[i];
            let copy = Chunk {
                kind: c.kind,
                data: c.data.clone(),
                claimed: None,
                bad_crc: false,
            };
            chunks.insert(rng.below(chunks.len() + 1), copy);
        }
        4 => {
            chunks.remove(i);
        }
        5 => {
            let j = rng.below(chunks.len());
            chunks.swap(i, j);
        }
        6 => {
            if let Some(ihdr) = chunks
                .iter_mut()
                .find(|c| &c.kind == b"IHDR" && c.data.len() >= 13)
            {
                let sizes: [u32; 9] = [0, 1, 2, 3, 7, 33, 64, 65_535, u32::MAX];
                match rng.below(5) {
                    0 => ihdr.data[0..4].copy_from_slice(&rng.pick(&sizes).to_be_bytes()),
                    1 => ihdr.data[4..8].copy_from_slice(&rng.pick(&sizes).to_be_bytes()),
                    2 => ihdr.data[8] = rng.pick(&[0, 1, 2, 3, 4, 8, 16, 255]),
                    3 => ihdr.data[9] = rng.pick(&[0, 1, 2, 3, 4, 5, 6, 7]),
                    _ => ihdr.data[12] = rng.pick(&[0, 1, 2]),
                }
            }
        }
        7 => {
            let len = rng.below(600);
            let raw = rng.bytes(len);
            chunks[i].data = zlib(&raw);
        }
        8 => {
            let real = chunks[i].data.len() as u32;
            chunks[i].claimed = Some(match rng.below(3) {
                0 => real.wrapping_add(1 + rng.below(16) as u32),
                1 => real.saturating_sub(1 + rng.below(16) as u32),
                _ => rng.pick(&[0x7fff_ffff, 0x8000_0000, u32::MAX]),
            });
        }
        _ => chunks[i].bad_crc = true,
    }
}

/// The chunk types in `png` up to `IEND`, a chunk that runs past the end included.
fn kinds(png: &[u8]) -> Vec<[u8; 4]> {
    let mut out = Vec::new();
    let mut at = SIGNATURE.len();
    while let Some(head) = png.get(at..at + 8) {
        let len = u32::from_be_bytes(head[0..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = head[4..8].try_into().unwrap();
        out.push(kind);
        if &kind == b"IEND" {
            break;
        }
        at += 12 + len;
    }
    out
}

/// What `image_cap::load` does, with no panic catcher.
fn load_uncaught(bytes: &[u8]) {
    let Ok(bytes) = defused(bytes) else { return };
    let Ok(reader) = image::ImageReader::new(Cursor::new(&*bytes)).with_guessed_format() else {
        return;
    };
    let Ok((w, h)) = reader.into_dimensions() else {
        return;
    };
    if image_cap::fits(w, h) {
        let _ = image::load_from_memory(&bytes);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn tampered_pngs_never_crash_the_decoder_or_reach_it_with_a_compressed_extra() {
    let cases: usize = std::env::var("DECKLE_PNG_FUZZ_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(3_000);
    let seed: u64 = std::env::var("DECKLE_PNG_FUZZ_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seeds = seeds();
    for png in &seeds {
        image_cap::load(png).expect("a seed decodes");
    }
    let mut rng = Rng(seed);
    for case in 0..cases {
        let mut chunks = chunks_of(&seeds[rng.below(seeds.len())]);
        for _ in 0..1 + rng.below(4) {
            tamper(&mut chunks, &mut rng);
        }
        let bytes = assemble(&chunks);
        let uncaught = std::panic::catch_unwind(|| load_uncaught(&bytes));
        assert!(
            uncaught.is_ok(),
            "case {case} (seed {seed}) crashed the decoder past the input checks: {}",
            hex(&bytes)
        );
        if let Ok(kept) = defused(&bytes) {
            let reached = kinds(&kept);
            assert!(
                !reached.iter().any(|k| LEFT_OUT.contains(&k)),
                "case {case} (seed {seed}) passed a compressed extra: {}",
                hex(&bytes)
            );
        }
        let _ = image_cap::load(&bytes);
        let _ = image_cap::orientation(&bytes);
    }
}
