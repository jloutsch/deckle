// SPDX-License-Identifier: GPL-3.0-only
//! What whole conversions hold at once: books converted through `epub_to_kfx`, as the app
//! converts them, and the most memory they took.
//!
//! Each test is a measurement for a release build, run alone so that no other test's memory is
//! counted: `cargo test --release -p deckle-kfxgen --test it -- --ignored --test-threads=1
//! --exact ceiling::<name> --nocapture`. The figure is live heap bytes, the most all threads
//! held at once (allocated less freed, [`process_peak_by`]), above what they held before: the
//! conversion's thread, the KFX bytes it hands back, nothing else. It is not resident memory,
//! which is higher.

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use deckle_kfxgen::convert::ConvertOptions;
use deckle_kfxgen::{Failure, Native, epub_to_kfx};
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::support::process_peak_by;

const XHTML: &str = "application/xhtml+xml";

/// A file of the archive: its href, media type and bytes, and whether the spine lists it.
struct Part {
    href: String,
    media: &'static str,
    data: Vec<u8>,
    spine: bool,
}

impl Part {
    /// A spine page whose `<body>` holds `body`, its `<head>` `head` besides a title.
    fn page(href: String, head: &str, body: &str) -> Part {
        Part::spine_doc(
            href,
            format!(
                r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>T</title>{head}</head><body>{body}</body></html>"#
            ),
        )
    }

    /// A manifest item the spine does not list.
    fn item(href: impl Into<String>, media: &'static str, data: Vec<u8>) -> Part {
        Part {
            href: href.into(),
            media,
            data,
            spine: false,
        }
    }

    /// A spine document of the markup `doc`, as given.
    fn spine_doc(href: String, doc: String) -> Part {
        Part {
            href,
            media: XHTML,
            data: doc.into_bytes(),
            spine: true,
        }
    }
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// An EPUB 2 at `path` of `parts`, stored (not compressed), with an NCX naming the first spine
/// page.
fn write_epub(path: &Path, parts: &[Part]) {
    let mut items =
        String::from(r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#);
    let mut spine = String::new();
    for (i, p) in parts.iter().enumerate() {
        items += &format!(
            r#"<item id="i{i}" href="{}" media-type="{}"/>"#,
            p.href, p.media
        );
        if p.spine {
            spine += &format!(r#"<itemref idref="i{i}"/>"#);
        }
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#
    );
    let first = parts.iter().find(|p| p.spine).map_or("", |p| &p.href);
    let ncx = format!(
        r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="x"/></head><docTitle><text>T</text></docTitle><navMap><navPoint id="p0" playOrder="0"><navLabel><text>One</text></navLabel><content src="{first}"/></navPoint></navMap></ncx>"#
    );
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(false);
    let head: [(&str, &[u8]); 4] = [
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
        ("content.opf", opf.as_bytes()),
        ("toc.ncx", ncx.as_bytes()),
    ];
    for (name, data) in head {
        zip.start_file(name, stored).unwrap();
        zip.write_all(data).unwrap();
    }
    for p in parts {
        zip.start_file(p.href.as_str(), stored).unwrap();
        zip.write_all(&p.data).unwrap();
    }
    zip.finish().unwrap();
}

/// `epub_to_kfx` on the book at `path`, with the most live heap bytes it held, printed with
/// its time and what it gave.
fn convert_measured(what: &str, path: &Path) -> (Result<Native, Failure>, u64) {
    let start = Instant::now();
    let (got, peak) = process_peak_by(|| epub_to_kfx(path, &ConvertOptions::default()));
    let gave = match &got {
        Ok(n) => format!(
            "{} MB of KFX, warnings {:?}",
            n.bytes.len() / 1_000_000,
            &n.warnings[..n.warnings.len().min(2)]
        ),
        Err(f) => format!("refused: {}", f.refusal),
    };
    eprintln!(
        "{what}: {} MB peak, {:.1} s, {gave}",
        peak / 1_000_000,
        start.elapsed().as_secs_f64()
    );
    (got, peak)
}

/// Spine pages `f0.xhtml`… holding `total` copies of `unit`, `per_file` to a page at most.
fn pages_of(total: usize, per_file: usize, head: &str, unit: &str) -> Vec<Part> {
    let files = total.div_ceil(per_file);
    (0..files)
        .map(|f| {
            let n = per_file.min(total - f * per_file);
            Part::page(format!("f{f}.xhtml"), head, &unit.repeat(n))
        })
        .collect()
}

/// A JPEG of one white pixel padded with comments to about `len` bytes: kept as it is
/// (within 1,920 px and 1 MiB), its pixel all it costs to decode.
fn padded_jpeg(len: usize) -> Vec<u8> {
    let mut one = Vec::new();
    JpegEncoder::new(&mut one)
        .write_image(&[255, 255, 255], 1, 1, ExtendedColorType::Rgb8)
        .unwrap();
    let mut out = one[..2].to_vec();
    while out.len() + one.len() + 8 < len {
        let n = (len - out.len() - one.len() - 4).min(65_533);
        out.extend([0xFF, 0xFE]);
        out.extend(u16::try_from(n + 2).unwrap().to_be_bytes());
        out.resize(out.len() + n, b'x');
    }
    out.extend(&one[2..]);
    out
}

/// The generator is handed the model and lets its chapters go once it has read them: 100,000
/// one-word paragraphs peak under 650 MB (774 MB when the model was held to the end: 595 MB measured).
#[test]
#[ignore = "a measurement, for a release build"]
fn the_generator_lets_the_chapters_go() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &pages_of(100_000, 25_000, "", "<p>w</p>"));
    let (got, peak) = convert_measured("100,000 one-word paragraphs", &path);
    got.unwrap();
    assert!(peak < 650_000_000, "{} MB", peak / 1_000_000);
}

/// Pictures are held at most about twice at once: as the KFX's entities and in the KFX as it
/// is written, not also in the fragments and in a buffer that grows by doubling. 200 pictures
/// of 1 MB peak under 2.5 times their bytes (3.3 times before: 690 MB for 208 MB).
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_are_held_about_twice() {
    let jpeg = padded_jpeg(1_040_000);
    let imgs: String = (0..200)
        .map(|i| format!(r#"<p><img src="p{i}.jpg"/></p>"#))
        .collect();
    let mut parts = vec![Part::page("f0.xhtml".to_owned(), "", &imgs)];
    parts.extend((0..200).map(|i| Part::item(format!("p{i}.jpg"), "image/jpeg", jpeg.clone())));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    let (got, peak) = convert_measured("200 pictures of 1 MB", &path);
    got.unwrap();
    let held = 200 * jpeg.len() as u64;
    assert!(
        peak < held * 5 / 2,
        "{} MB for {} MB",
        peak / 1_000_000,
        held / 1_000_000
    );
}
