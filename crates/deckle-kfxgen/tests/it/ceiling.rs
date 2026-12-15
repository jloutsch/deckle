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
use deckle_kfxgen::{Failure, Native, Refusal, epub_to_kfx};
use deckle_limits::{
    INLINE_PICTURE_RUNS, LINK_TARGET_RUNS, MAX_BOOK_BLOCKS, MAX_BOOK_CONTENT_BYTES,
    MAX_BOOK_DOM_NODES, MAX_BOOK_IMAGE_BYTES, MAX_BOOK_RUNS, MAX_BOOK_STYLES,
    MAX_CONTENT_FILE_BYTES, MAX_DOM_NODES, NOTE_MARKER_RUNS,
};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::support::process_peak_by;

/// The most live heap bytes one conversion may hold at once.
const CEILING: u64 = 1 << 30;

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

/// The book at `path` converts, under [`CEILING`].
fn converts_under_the_ceiling(what: &str, path: &Path) {
    let (got, peak) = convert_measured(what, path);
    if let Err(f) = &got {
        panic!("{what}: refused: {}", f.refusal);
    }
    assert!(peak < CEILING, "{what}: {} MB", peak / 1_000_000);
}

/// The book at `path` is refused as too large, under [`CEILING`].
fn is_refused_under_the_ceiling(what: &str, path: &Path) {
    let (got, peak) = convert_measured(what, path);
    match got {
        Err(Failure {
            refusal: Refusal::TooLarge { .. },
            ..
        }) => {}
        Err(f) => panic!("{what}: refused: {}", f.refusal),
        Ok(_) => panic!("{what}: converted"),
    }
    assert!(peak < CEILING, "{what}: {} MB", peak / 1_000_000);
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

/// A tiny PNG, for pictures a page names.
fn small_png() -> Vec<u8> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&[0, 0, 0], 1, 1, ExtendedColorType::Rgb8)
        .unwrap();
    out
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

/// Blocks to leave under a limit for the pages and headings the converter adds.
const SPARE_BLOCKS: usize = 100;

/// One-word paragraphs, a block each, to the block limit, in 4 files.
fn one_word_paragraphs() -> Vec<Part> {
    let total = MAX_BOOK_BLOCKS - SPARE_BLOCKS;
    pages_of(total, total.div_ceil(4), "", "<p>w</p>")
}

#[test]
#[ignore = "a measurement, for a release build"]
fn one_word_paragraphs_at_the_block_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &one_word_paragraphs());
    converts_under_the_ceiling("one-word paragraphs at the block limit", &path);
}

#[test]
#[ignore = "a measurement, for a release build"]
fn paragraphs_with_a_margin_span_at_the_block_limit() {
    let total = MAX_BOOK_BLOCKS - SPARE_BLOCKS;
    let unit = r#"<p><span style="margin-left: 1em">w</span></p>"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &pages_of(total, total.div_ceil(4), "", unit));
    converts_under_the_ceiling("paragraphs with a margin span at the block limit", &path);
}

/// The block limit's book, then a fifth file of one `<svg>` of pictures, each a block, to the
/// file's node limit: it is refused at the picture past the limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn an_svg_of_pictures_past_the_block_limit() {
    let mut parts = one_word_paragraphs();
    let images = r#"<image xlink:href="a.png"/>"#.repeat(MAX_DOM_NODES - 100);
    parts.push(Part::page(
        "svg.xhtml".to_owned(),
        "",
        &format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">{images}</svg>"#
        ),
    ));
    parts.push(Part::item("a.png", "image/png", small_png()));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    is_refused_under_the_ceiling("an svg of pictures past the block limit", &path);
}

/// Book nodes to fill: all but 2% of the limit, for the pages' own elements.
fn nodes_to_fill() -> usize {
    MAX_BOOK_DOM_NODES * 98 / 100
}

/// `paragraphs` paragraphs of 1,000 words in italics, each word a run, 50 to a page.
fn italic_pages(paragraphs: usize) -> Vec<Part> {
    let paragraph = format!("<p>{}</p>", "<i>w</i> ".repeat(1_000));
    pages_of(paragraphs, 50, "", &paragraph)
}

/// Words in italics, each a run of its own, to the run limit: 1,000 to a paragraph.
#[test]
#[ignore = "a measurement, for a release build"]
fn runs_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &italic_pages(MAX_BOOK_RUNS / 1_000));
    converts_under_the_ceiling("runs at the run limit", &path);
}

/// `notes` note markers, keys under 64 bytes (gate 2), each naming a note of its own in a
/// footnote aside, which becomes a pop-up, at most 60,000 to a page,
/// and when `back`, each note a link back to its marker.
fn note_pages(notes: usize, back: bool) -> Vec<Part> {
    let per_file = 60_000;
    (0..notes.div_ceil(per_file))
        .map(|f| {
            let n = per_file.min(notes - f * per_file);
            let markers: String = (0..n)
                .map(|i| format!(r##" w <a id="r{i}" epub:type="noteref" href="#n{i}">{i}</a>"##))
                .collect();
            let notes: String = (0..n)
                .map(|i| {
                    if back {
                        format!(r##"<span id="n{i}">N <a href="#r{i}">b</a></span>"##)
                    } else {
                        format!(r#"<span id="n{i}">N b</span>"#)
                    }
                })
                .collect();
            Part::page(
                format!("n{f}.xhtml"),
                "",
                &format!(r#"<p>{markers}</p><aside epub:type="footnote"><p>{notes}</p></aside>"#),
            )
        })
        .collect()
}

/// `links` links, 100 to a paragraph and 50,000 to a page, each to an anchor of its own beside it
/// when `own`, or all to the page's first.
fn link_pages(links: usize, own: bool) -> Vec<Part> {
    let per_file = 50_000;
    (0..links.div_ceil(per_file))
        .map(|f| {
            let k = per_file.min(links - f * per_file);
            let mut body = String::new();
            for i in 0..k {
                if i % 100 == 0 {
                    body += "<p>";
                }
                if own {
                    body += &format!(r##"<a href="#t{i}">w</a> <a id="t{i}"/>"##);
                } else if i == 0 {
                    body += r##"<a href="#t0">w</a> <a id="t0"/>"##;
                } else {
                    body += r##"<a href="#t0">w</a> "##;
                }
                if i % 100 == 99 || i == k - 1 {
                    body += "</p>";
                }
            }
            Part::page(format!("l{f}.xhtml"), "", &body)
        })
        .collect()
}

/// Links each to an anchor of its own, to the run limit: a link and its target each count.
#[test]
#[ignore = "a measurement, for a release build"]
fn links_to_anchors_of_their_own_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &link_pages(MAX_BOOK_RUNS / (1 + LINK_TARGET_RUNS), true),
    );
    converts_under_the_ceiling("links to anchors of their own at the run limit", &path);
}

/// Links all to one anchor a page, to the run limit (5 pages, 5 places).
#[test]
#[ignore = "a measurement, for a release build"]
fn links_to_one_anchor_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &link_pages(MAX_BOOK_RUNS - 5 * LINK_TARGET_RUNS, false),
    );
    converts_under_the_ceiling("links to one anchor at the run limit", &path);
}

/// Note markers to the run limit, each counting [`NOTE_MARKER_RUNS`] and its note's place
/// [`LINK_TARGET_RUNS`].
#[test]
#[ignore = "a measurement, for a release build"]
fn note_markers_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let notes = MAX_BOOK_RUNS / (NOTE_MARKER_RUNS + LINK_TARGET_RUNS);
    write_epub(&path, &note_pages(notes, false));
    converts_under_the_ceiling("note markers at the run limit", &path);
}

/// Note markers whose notes each link back, a run and a place more, to the run limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn note_markers_with_links_back_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let notes = MAX_BOOK_RUNS / (NOTE_MARKER_RUNS + 1 + 2 * LINK_TARGET_RUNS);
    write_epub(&path, &note_pages(notes, true));
    converts_under_the_ceiling("note markers with links back at the run limit", &path);
}

/// Words in italics for half the run limit and note markers for the other half.
#[test]
#[ignore = "a measurement, for a release build"]
fn italics_and_note_markers_at_the_run_limit() {
    let mut parts = italic_pages(MAX_BOOK_RUNS / 2 / 1_000);
    parts.extend(note_pages(
        MAX_BOOK_RUNS / 2 / (NOTE_MARKER_RUNS + LINK_TARGET_RUNS),
        false,
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("italics and note markers at the run limit", &path);
}

/// Words in a `<span>` of a style of its own (a colour and a size), `styled` of them, 1,000 to a
/// paragraph and 20,000 to a page, then `plain` words in italics.
fn styled_run_pages(styled: usize, plain: usize) -> Vec<Part> {
    let per_file = 20_000;
    let mut parts: Vec<Part> = (0..styled.div_ceil(per_file))
        .map(|f| {
            let k = per_file.min(styled - f * per_file);
            let mut body = String::new();
            for i in 0..k {
                let g = f * per_file + i;
                if i % 1_000 == 0 {
                    body += "<p>";
                }
                body += &format!(
                    r#"<span style="color: #{:06x}; font-size: {}.{:03}em">w</span> "#,
                    g % 0xFF_FFFF,
                    1 + g / 1000 % 3,
                    g % 1000
                );
                if i % 1_000 == 999 || i == k - 1 {
                    body += "</p>";
                }
            }
            Part::page(format!("s{f}.xhtml"), "", &body)
        })
        .collect();
    parts.extend(italic_pages(plain / 1_000));
    parts
}

/// Paragraphs of a style of their own (a margin and a colour), `styled` of them, 20,000 to a
/// page, then `plain` one-word paragraphs.
fn styled_paragraph_pages(styled: usize, plain: usize) -> Vec<Part> {
    let per_file = 20_000;
    let mut parts: Vec<Part> = (0..styled.div_ceil(per_file))
        .map(|f| {
            let k = per_file.min(styled - f * per_file);
            let body: String = (0..k)
                .map(|i| {
                    let g = f * per_file + i;
                    format!(
                        r#"<p style="margin-left: {a}.{b:03}em; color: #{c:06x}">w</p>"#,
                        a = g / 1000 % 5,
                        b = g % 1000,
                        c = g % 0xFF_FFFF,
                    )
                })
                .collect();
            Part::page(format!("s{f}.xhtml"), "", &body)
        })
        .collect();
    parts.extend(pages_of(plain, plain.div_ceil(4).max(1), "", "<p>w</p>"));
    parts
}

/// Words each of a style of its own, to the run limit: refused by the style limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn runs_with_a_style_each_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &styled_run_pages(MAX_BOOK_RUNS, 0));
    is_refused_under_the_ceiling("runs with a style each at the run limit", &path);
}

/// One word more of a style of its own than the style limit holds is refused.
#[test]
#[ignore = "a measurement, for a release build"]
fn runs_with_a_style_each_past_the_style_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &styled_run_pages(MAX_BOOK_STYLES + 1, 0));
    is_refused_under_the_ceiling("runs with a style each past the style limit", &path);
}

/// Paragraphs each of a style of its own, 120,000: refused by the style limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn paragraphs_with_a_style_each_near_the_block_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &styled_paragraph_pages(120_000, 0));
    is_refused_under_the_ceiling("paragraphs with a style each near the block limit", &path);
}

/// Words of styles of their own to the style limit, the rest of the run limit in italics.
#[test]
#[ignore = "a measurement, for a release build"]
fn styled_runs_at_the_style_and_run_limits() {
    let styled = MAX_BOOK_STYLES - 100;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &styled_run_pages(styled, MAX_BOOK_RUNS - styled.next_multiple_of(1_000)),
    );
    converts_under_the_ceiling("styled runs at the style and run limits", &path);
}

/// Paragraphs of styles of their own to the style limit, the rest of the block limit plain.
#[test]
#[ignore = "a measurement, for a release build"]
fn styled_paragraphs_at_the_style_and_block_limits() {
    let styled = MAX_BOOK_STYLES - 100;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &styled_paragraph_pages(styled, MAX_BOOK_BLOCKS - SPARE_BLOCKS - styled),
    );
    converts_under_the_ceiling("styled paragraphs at the style and block limits", &path);
}

/// Pages of tables of `columns` one-word cells a row, `cells` cells in all, 100,000 to a page.
fn table_pages(cells: usize, columns: usize) -> Vec<Part> {
    let row = format!("<tr>{}</tr>", "<td>w</td>".repeat(columns));
    let per_file = 100_000;
    (0..cells.div_ceil(per_file))
        .map(|f| {
            let k = per_file.min(cells - f * per_file);
            let rows = row.repeat(k / columns);
            Part::page(format!("f{f}.xhtml"), "", &format!("<table>{rows}</table>"))
        })
        .collect()
}

/// Native tables (20 columns) of one-word cells, each cell counted as a block, to the block
/// limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn table_cells_at_the_block_limit() {
    let cells = (MAX_BOOK_BLOCKS - SPARE_BLOCKS) / 20 * 20;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &table_pages(cells, 20));
    converts_under_the_ceiling("table cells at the block limit", &path);
}

/// Native tables of 400,000 one-word cells, past the block limit, are refused.
#[test]
#[ignore = "a measurement, for a release build"]
fn table_cells_past_the_block_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &table_pages(400_000, 20));
    is_refused_under_the_ceiling("table cells past the block limit", &path);
}

/// Tables too wide to be native (100 columns), whose rows are blocks: 600,000 cells.
#[test]
#[ignore = "a measurement, for a release build"]
fn wide_table_cells() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &table_pages(600_000, 100));
    converts_under_the_ceiling("wide table cells", &path);
}

/// Anchors (empty elements with an id), each a key its block keeps, to the node limit: an
/// anchor is 2 nodes (the element and its id), 100 to a paragraph.
#[test]
#[ignore = "a measurement, for a release build"]
fn anchors_at_the_node_limit() {
    let anchors = nodes_to_fill() / 2;
    let per_file = 100_000;
    let parts: Vec<Part> = (0..anchors.div_ceil(per_file))
        .map(|f| {
            let n = per_file.min(anchors - f * per_file);
            let body: String = (0..n)
                .map(|i| {
                    let open = if i % 100 == 0 { "<p>w" } else { "" };
                    let close = if i % 100 == 99 || i == n - 1 {
                        "</p>"
                    } else {
                        ""
                    };
                    format!(r#"{open}<a id="a{i}"/>{close}"#)
                })
                .collect();
            Part::page(format!("f{f}.xhtml"), "", &body)
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("anchors at the node limit", &path);
}

/// One file of anchors to the file's node limit, 100 to a paragraph, all inside 150 nested
/// `<div>`s, so one child of `<body>` holds them: the resolver keeps the values of a few
/// elements, not of each one asked (that took 1.1 GB).
#[test]
#[ignore = "a measurement, for a release build"]
fn anchors_of_one_nested_file_at_the_file_limit() {
    let anchors = MAX_DOM_NODES * 98 / 100 / 2 - 1_000;
    let mut body = "<div>".repeat(150);
    for i in 0..anchors {
        if i % 100 == 0 {
            body += "<p>w";
        }
        body += &format!(r#"<a id="a{i}"/>"#);
        if i % 100 == 99 || i == anchors - 1 {
            body += "</p>";
        }
    }
    body += &"</div>".repeat(150);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &[Part::page("f0.xhtml".into(), "", &body)]);
    converts_under_the_ceiling("anchors of one nested file at the file limit", &path);
}

/// Plain paragraphs read as HTML to the node limit, 240,000 to a page: refused by the block
/// limit in the walk, after the book is read and styled.
#[test]
#[ignore = "a measurement, for a release build"]
fn html_paragraphs_at_the_node_limit() {
    let total = nodes_to_fill();
    let per_file = 240_000;
    let parts: Vec<Part> = (0..total.div_ceil(per_file))
        .map(|f| {
            let body = "<p>w</p>".repeat(per_file.min(total - f * per_file));
            Part::spine_doc(
                format!("f{f}.xhtml"),
                format!(
                    "<html><head><title>T</title></head><body><p class=a>x</p>{body}</body></html>"
                ),
            )
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    is_refused_under_the_ceiling("HTML paragraphs at the node limit", &path);
}

/// Vertical pages of hidden paragraphs to the node limit: each element gets the marks a
/// vertical page's elements are given (gate 7), and none is a block.
#[test]
#[ignore = "a measurement, for a release build"]
fn hidden_vertical_paragraphs_at_the_node_limit() {
    let total = nodes_to_fill();
    let files = total.div_ceil(200_000);
    let per = total / files;
    let body = format!(
        r#"<p>Down.</p><div style="display: none">{}</div>"#,
        "<p>x</p>".repeat(per)
    );
    let parts: Vec<Part> = (0..files)
        .map(|f| {
            Part::spine_doc(
                format!("f{f}.xhtml"),
                format!(
                    r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body style="writing-mode: vertical-rl">{body}</body></html>"#
                ),
            )
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("hidden vertical paragraphs at the node limit", &path);
}

/// Pages that are not XML (read as HTML), each just under the file limit, to the book's
/// content limit: paragraphs of about 2,000 bytes of words.
#[test]
#[ignore = "a measurement, for a release build"]
fn html_text_at_the_content_limit() {
    let per_file = usize::try_from(MAX_CONTENT_FILE_BYTES).unwrap() - (64 << 10);
    let files = usize::try_from(MAX_BOOK_CONTENT_BYTES).unwrap() / per_file;
    let paragraph = format!("<p>{}</p>", "words of a long night ".repeat(90));
    let page = {
        // An unquoted attribute: not XML from the first tag.
        let mut p = String::from("<html><head><title>T</title></head><body><p class=a>x</p>");
        while p.len() + paragraph.len() + 16 < per_file {
            p += &paragraph;
        }
        p + "</body></html>"
    };
    let parts: Vec<Part> = (0..files)
        .map(|f| Part::spine_doc(format!("f{f}.xhtml"), page.clone()))
        .collect();
    drop(page);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("HTML text at the content limit", &path);
}

/// Pages in windows-1252 whose text is euro signs, each a byte of the file and 3 of its text, to
/// the book's content limit as decoded: 2 files.
#[test]
#[ignore = "a measurement, for a release build"]
fn legacy_encoded_text_at_the_content_limit() {
    let decoded = usize::try_from(MAX_BOOK_CONTENT_BYTES).unwrap() / 2 - (1 << 20);
    // "\x80\x80\x80\x80 " is 5 bytes of the file and 13 of its text.
    let words = decoded / 13;
    let mut page = br#"<?xml version="1.0" encoding="windows-1252"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>"#.to_vec();
    for _ in 0..words / 400 {
        page.extend_from_slice(b"<p>");
        for _ in 0..400 {
            page.extend_from_slice(b"\x80\x80\x80\x80 ");
        }
        page.extend_from_slice(b"</p>");
    }
    page.extend_from_slice(b"</body></html>");
    let parts: Vec<Part> = (0..2)
        .map(|f| Part {
            href: format!("f{f}.xhtml"),
            media: XHTML,
            data: page.clone(),
            spine: true,
        })
        .collect();
    drop(page);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("windows-1252 text at the content limit", &path);
}

/// Pages whose paragraphs each name a DTD entity of 4,000 bytes of words, about 16 MB of text
/// a page as read from 16 KB, to the book's content limit as read.
#[test]
#[ignore = "a measurement, for a release build"]
fn entity_text_at_the_content_limit() {
    let page = format!(
        r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY e "{}">]><html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{}</body></html>"#,
        "word ".repeat(800),
        "<p>&e;</p>".repeat(3_990)
    );
    let docs = usize::try_from(MAX_BOOK_CONTENT_BYTES).unwrap() / 15_960_000;
    let parts: Vec<Part> = (0..docs)
        .map(|f| Part::spine_doc(format!("f{f}.xhtml"), page.clone()))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("entity text at the content limit", &path);
}

/// 80 pages of 16 KB whose DTD entity grows to 16 MB inside an attribute's value: refused by
/// the content limit at the fifth (1,350 MB converted before attributes were counted).
#[test]
#[ignore = "a measurement, for a release build"]
fn entity_text_in_attributes_past_the_content_limit() {
    let page = format!(
        r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY e "{}">]><html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p title="{}">x</p></body></html>"#,
        "word ".repeat(800),
        "&e;".repeat(3_990)
    );
    let parts: Vec<Part> = (0..80)
        .map(|f| Part::spine_doc(format!("f{f}.xhtml"), page.clone()))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    is_refused_under_the_ceiling("entity text in attributes past the content limit", &path);
}

/// The style units of the book `parts` make, as `read_book` counts them.
fn style_units(parts: &[Part]) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, parts);
    deckle_kfxgen::book::read_book(&path).unwrap().style_units
}

/// Pages each linking one stylesheet of 45,000 rules that match nothing, each page keeping
/// them, to the book's cascade limit: as many pages as its units allow.
#[test]
#[ignore = "a measurement, for a release build"]
fn kept_rules_at_the_book_cascade_limit() {
    let sheet: String = (0..45_000)
        .map(|i| format!(".k{i} {{ color: red }}\n"))
        .collect();
    let link = r#"<link rel="stylesheet" type="text/css" href="s.css"/>"#;
    let book = |files: usize| {
        let mut parts = pages_of(files, 1, link, "<p>x</p>");
        parts.push(Part::item("s.css", "text/css", sheet.clone().into_bytes()));
        parts
    };
    let (one, two) = (style_units(&book(1)), style_units(&book(2)));
    let files = (deckle_limits::MAX_BOOK_CASCADE_DECLS - one) / (two - one) + 1;
    eprintln!(
        "{one} units for a page, {} more a page: {files} pages",
        two - one
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &book(files));
    converts_under_the_ceiling("kept rules at the book cascade limit", &path);
}

/// One page just under the file limit of tags of 256 attributes, read as XML: refused by the
/// book's node limit once it is parsed.
#[test]
#[ignore = "a measurement, for a release build"]
fn attributes_of_one_file_at_the_file_limit() {
    let tag: String = (0..deckle_limits::MAX_TAG_ATTRIBUTES)
        .map(|i| format!(r#" b{i}="""#))
        .collect();
    let tag = format!("<a{tag}/>");
    let room = usize::try_from(MAX_CONTENT_FILE_BYTES).unwrap() - 1024;
    let parts = [Part::page(
        "f0.xhtml".to_owned(),
        "",
        &tag.repeat(room / tag.len()),
    )];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    is_refused_under_the_ceiling("attributes of one file at the file limit", &path);
}

/// Pictures the converter keeps as they are, each just under 1 MiB and a pixel, a page showing
/// each, to the limit on the bytes of pictures a book keeps.
#[test]
#[ignore = "a measurement, for a release build"]
fn kept_pictures_at_the_picture_limit() {
    let jpeg = padded_jpeg(1_040_000);
    let n = usize::try_from(MAX_BOOK_IMAGE_BYTES).unwrap() / jpeg.len();
    let imgs: String = (0..n)
        .map(|i| format!(r#"<p><img src="p{i}.jpg"/></p>"#))
        .collect();
    let mut parts = vec![Part::page("f0.xhtml".to_owned(), "", &imgs)];
    parts.extend((0..n).map(|i| Part::item(format!("p{i}.jpg"), "image/jpeg", jpeg.clone())));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    drop(parts);
    converts_under_the_ceiling("kept pictures at the picture limit", &path);
}

/// The largest picture the decoder allows: 16-bit RGBA of 6,986 × 6,986 (8 bytes a pixel and
/// 3 more for its 8-bit copy), within `image`'s 512 MiB.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_picture_at_the_decode_limit() {
    const SIDE: u32 = 6_986;
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::NoFilter)
        .write_image(
            &vec![0u8; SIDE as usize * SIDE as usize * 8],
            SIDE,
            SIDE,
            ExtendedColorType::Rgba16,
        )
        .unwrap();
    let parts = [
        Part::page("f0.xhtml".to_owned(), "", r#"<p><img src="p.png"/></p>"#),
        Part::item("p.png", "image/png", png),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    converts_under_the_ceiling("a picture at the decode limit", &path);
}

/// The book's font limit.
const MAX_BOOK_FONT_BYTES: usize = deckle_kfxgen::convert::MAX_BOOK_FONT_BYTES as usize;

/// Five TrueType fonts of 50 MiB, the most a font may be, within the book's font limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn fonts_at_the_book_font_limit() {
    let ttf = crate::convert_fonts::ttf_of(50 << 20);
    let n = MAX_BOOK_FONT_BYTES / ttf.len();
    let css: String = (0..n)
        .map(|i| format!("@font-face {{ font-family: \"F{i}\"; src: url(f{i}.ttf) }}\n"))
        .collect();
    let mut parts = vec![
        Part::page(
            "f0.xhtml".to_owned(),
            r#"<link rel="stylesheet" type="text/css" href="s.css"/>"#,
            "<p>x</p>",
        ),
        Part::item("s.css", "text/css", css.into_bytes()),
    ];
    parts.extend((0..n).map(|i| Part::item(format!("f{i}.ttf"), "font/ttf", ttf.clone())));
    drop(ttf);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &parts);
    drop(parts);
    converts_under_the_ceiling("fonts at the book font limit", &path);
}

/// The most a book built to sit at every limit at once may hold: it is not held under
/// [`CEILING`], as a book at one limit is. 2,580 MB measured (26.5 s; 3.8 GB of the process's
/// footprint, 3.3 GB resident).
const AT_ONCE: u64 = 2_800_000_000;

/// The share of `total` the `f`th of `files` takes.
fn share(total: usize, files: usize, f: usize) -> usize {
    total / files + usize::from(f < total % files)
}

/// A book at every limit at once, at `path`: `blocks` blocks and `runs` run units (half in note
/// markers, half in words in italics) as the converter counts them, the node and content limits
/// in 5 pages of one-word-sized paragraphs (the markers, the words in italics, anchors and
/// words), the book's cascade limit in pages keeping a sheet of rules, its pictures and its
/// fonts at their limits.
fn book_at_every_limit(path: &Path, blocks: usize, runs: usize) {
    const FILES: usize = 5;
    let link = r#"<link rel="stylesheet" type="text/css" href="s.css"/>"#;
    let sheet: String = (0..45_000)
        .map(|i| format!(".k{i} {{ color: red }}\n"))
        .collect();
    let sheet_book = |files: usize| {
        let mut parts = pages_of(files, 1, link, "<p>x</p>");
        parts.push(Part::item("s.css", "text/css", sheet.clone().into_bytes()));
        parts
    };
    let (one, two) = (style_units(&sheet_book(1)), style_units(&sheet_book(2)));
    let sheet_pages = (deckle_limits::MAX_BOOK_CASCADE_DECLS - one) / (two - one);

    let jpeg = padded_jpeg(1_040_000);
    let pictures = usize::try_from(MAX_BOOK_IMAGE_BYTES).unwrap() / jpeg.len();
    let ttf = crate::convert_fonts::ttf_of(50 << 20);
    let fonts = MAX_BOOK_FONT_BYTES / ttf.len();

    // A block a picture, a sheet page and a page's aside of notes; the rest paragraphs.
    let paragraphs = blocks - pictures - sheet_pages - FILES;
    let markers = runs / 2 / (NOTE_MARKER_RUNS + LINK_TARGET_RUNS);
    let italics = runs - (NOTE_MARKER_RUNS + LINK_TARGET_RUNS) * markers;
    // A paragraph is 1 node, a marker 3, its note 2, a word in italics 1, an anchor 2.
    let used = paragraphs + 5 * markers + italics + 3 * pictures + 10 * sheet_pages;
    let anchors = (nodes_to_fill() - used) / 2;
    let room = (usize::try_from(MAX_BOOK_CONTENT_BYTES).unwrap() - (2 << 20)) / FILES;
    let page = |f: usize| {
        let (paragraphs, markers) = (share(paragraphs, FILES, f), share(markers, FILES, f));
        let (italics, anchors) = (share(italics, FILES, f), share(anchors, FILES, f));
        let mut body = String::new();
        for j in 0..paragraphs {
            body += "<p>";
            if j < markers {
                body += &format!(r##"<a epub:type="noteref" href="#n{j}">{j}</a>"##);
            }
            for _ in (j * italics / paragraphs)..((j + 1) * italics / paragraphs) {
                body += "<i>w</i> ";
            }
            for a in (j * anchors / paragraphs)..((j + 1) * anchors / paragraphs) {
                body += &format!(r#"<a id="a{a}"/>"#);
            }
            body += "</p>";
        }
        body += r#"<aside epub:type="footnote"><p>"#;
        for j in 0..markers {
            body += &format!(r#"<span id="n{j}">N</span>"#);
        }
        body += "</p></aside>";
        let words = room.saturating_sub(body.len()) / paragraphs / 5;
        let filled = body.replace("<p>", &format!("<p>{}", "word ".repeat(words)));
        let head = if f == 0 {
            r#"<link rel="stylesheet" type="text/css" href="fonts.css"/>"#
        } else {
            ""
        };
        Part::page(format!("t{f}.xhtml"), head, &filled)
    };
    let mut parts: Vec<Part> = (0..FILES).map(page).collect();
    let fonts_css: String = (0..fonts)
        .map(|i| format!("@font-face {{ font-family: \"F{i}\"; src: url(f{i}.ttf) }}\n"))
        .collect();
    parts.push(Part::item("fonts.css", "text/css", fonts_css.into_bytes()));
    parts.extend((0..fonts).map(|i| Part::item(format!("f{i}.ttf"), "font/ttf", ttf.clone())));
    drop(ttf);
    let imgs: String = (0..pictures)
        .map(|i| format!(r#"<p><img src="p{i}.jpg"/></p>"#))
        .collect();
    parts.push(Part::page("pictures.xhtml".to_owned(), "", &imgs));
    parts
        .extend((0..pictures).map(|i| Part::item(format!("p{i}.jpg"), "image/jpeg", jpeg.clone())));
    drop(jpeg);
    parts.extend(sheet_book(sheet_pages));
    write_epub(path, &parts);
}

/// The book at every limit at once, its blocks and run units each at their limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_book_at_every_limit_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_at_every_limit(&path, MAX_BOOK_BLOCKS, MAX_BOOK_RUNS);
    let (got, peak) = convert_measured("a book at every limit at once", &path);
    if let Err(f) = &got {
        panic!("refused: {}", f.refusal);
    }
    assert!(peak < AT_ONCE, "{} MB", peak / 1_000_000);
}

/// The book at every limit at once with one block more, or one run more, is refused: it holds
/// as many of each as the limits allow.
#[test]
#[ignore = "a measurement, for a release build"]
fn one_more_block_or_run_than_the_book_at_every_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    for (blocks, runs, refusal) in [
        (
            MAX_BOOK_BLOCKS + 1,
            MAX_BOOK_RUNS,
            format!("this book has more than {MAX_BOOK_BLOCKS} paragraphs and other blocks"),
        ),
        (
            MAX_BOOK_BLOCKS,
            MAX_BOOK_RUNS + 1,
            "this book has more styled parts and notes than the built-in converter takes"
                .to_owned(),
        ),
    ] {
        book_at_every_limit(&path, blocks, runs);
        match deckle_kfxgen::convert::convert(&path, &ConvertOptions::default()) {
            Err(e) => assert_eq!(e.to_string(), refusal),
            Ok(_) => panic!("{blocks} blocks and {runs} runs converted"),
        }
    }
}

/// The generator is handed the model and lets its chapters go once it has read them: 100,000
/// one-word paragraphs peak under 650 MB (774 MB when the model was held to the end: 554 MB
/// measured).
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

/// An archive at `path` of `files` (each a name and its bytes) after the `mimetype` and a
/// container naming `content.opf`, stored.
fn write_files(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(false);
    let head: [(&str, &[u8]); 2] = [
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
    ];
    for (name, data) in head.iter().chain(files) {
        zip.start_file(*name, stored).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

/// The book at `path` is refused as too large, holding under 200 MB.
fn is_refused_under_200_mb(what: &str, path: &Path) {
    let (got, peak) = convert_measured(what, path);
    match got {
        Err(Failure {
            refusal: Refusal::TooLarge { what: why },
            ..
        }) => assert!(why.contains("entities make more than"), "{what}: {why}"),
        Err(f) => panic!("{what}: refused: {}", f.refusal),
        Ok(_) => panic!("{what}: converted"),
    }
    assert!(peak < 200_000_000, "{what}: {} MB", peak / 1_000_000);
}

/// An entity of 4,000 bytes declared as a parameter entity, which `roxmltree` expands as
/// `&e;` too.
fn parameter_entity_doctype(root: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><!DOCTYPE {root} [<!ENTITY % e "{}">]>"#,
        "word ".repeat(800)
    )
}

const PAGE: &[u8] = br#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>Hi.</p></body></html>"#;

/// A 900 KB OPF naming such an entity 300,000 times in its description peaked at 2,413 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn an_opf_of_parameter_entity_names() {
    let opf = format!(
        r#"{}<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language><dc:description>{}</dc:description></metadata><manifest><item id="c" href="c.xhtml" media-type="{XHTML}"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        parameter_entity_doctype("package"),
        "&e;".repeat(300_000)
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_files(&path, &[("content.opf", opf.as_bytes()), ("c.xhtml", PAGE)]);
    is_refused_under_200_mb("an OPF of 300,000 parameter entity names", &path);
}

/// A 150 KB EPUB 3 nav naming such an entity 50,000 times in a contents link peaked at
/// 2,467 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_nav_of_parameter_entity_names() {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="{XHTML}" properties="nav"/><item id="c" href="c.xhtml" media-type="{XHTML}"/></manifest><spine><itemref idref="c"/></spine></package>"#
    );
    let nav = format!(
        r#"{}<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>N</title></head><body><nav epub:type="toc"><ol><li><a href="c.xhtml">{}</a></li></ol></nav></body></html>"#,
        parameter_entity_doctype("html"),
        "&e;".repeat(50_000)
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_files(
        &path,
        &[
            ("content.opf", opf.as_bytes()),
            ("nav.xhtml", nav.as_bytes()),
            ("c.xhtml", PAGE),
        ],
    );
    is_refused_under_200_mb("a nav of 50,000 parameter entity names", &path);
}

/// A 9 KB spine page whose root is `<h:html>`, naming 1,500 times an entity that names one of
/// 4,000 bytes 200 times, peaked at 2,412 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_prefixed_page_of_nested_entity_names() {
    let page = format!(
        r#"<?xml version="1.0"?><!DOCTYPE h:html [<!ENTITY a "{}"><!ENTITY e "{}">]><h:html xmlns:h="http://www.w3.org/1999/xhtml"><h:head><h:title>T</h:title></h:head><h:body><h:p>{}</h:p></h:body></h:html>"#,
        "x".repeat(4_000),
        "&a;".repeat(200),
        "&e;".repeat(1_500)
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(&path, &[Part::spine_doc("c.xhtml".into(), page)]);
    is_refused_under_200_mb("a 9 KB prefixed page of nested entity names", &path);
}

/// Pages of `pictures` pictures among words (`w<img/>`), 1,000 to a paragraph, 25 paragraphs
/// to a page, each the same tiny PNG.
fn pictures_among_words(pictures: usize) -> Vec<Part> {
    let unit = r#"w<img src="a.png" alt=""/>"#;
    let mut parts: Vec<Part> = (0..pictures.div_ceil(25_000))
        .map(|f| {
            let n = 25_000.min(pictures - f * 25_000);
            let body: String = (0..n.div_ceil(1_000))
                .map(|k| format!("<p>{}</p>", unit.repeat(1_000.min(n - k * 1_000))))
                .collect();
            Part::page(format!("f{f}.xhtml"), "", &body)
        })
        .collect();
    parts.push(Part::item("a.png", "image/png", small_png()));
    parts
}

/// Pictures among words to the run limit, each [`INLINE_PICTURE_RUNS`] units. Counted by no
/// limit before, 400,000 peaked at 1,625 MB and were refused only when the KFX was read back.
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_among_words_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &pictures_among_words(MAX_BOOK_RUNS / INLINE_PICTURE_RUNS),
    );
    converts_under_the_ceiling("pictures among words at the run limit", &path);
}

/// One picture among words more than the run limit holds is refused.
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_among_words_past_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_epub(
        &path,
        &pictures_among_words(MAX_BOOK_RUNS / INLINE_PICTURE_RUNS + 1),
    );
    is_refused_under_the_ceiling("pictures among words past the run limit", &path);
}

/// Pictures each alone in a paragraph, 12,000 to a page, each `n`th of them a width of its
/// own (`A.BBB%`, 99,000 widths) and the others one shared width.
fn pictures_of_widths(pictures: usize, distinct: usize) -> Vec<Part> {
    let mut parts: Vec<Part> = (0..pictures.div_ceil(12_000))
        .map(|f| {
            let n = 12_000.min(pictures - f * 12_000);
            let body: String = (f * 12_000..f * 12_000 + n)
                .map(|i| {
                    let w = if i < distinct { 1_000 + i } else { 500 };
                    format!(
                        r#"<p><img src="a.png" alt="" style="width: {}.{:03}%"/></p>"#,
                        w / 1_000,
                        w % 1_000
                    )
                })
                .collect();
            Part::page(format!("f{f}.xhtml"), "", &body)
        })
        .collect();
    parts.push(Part::item("a.png", "image/png", small_png()));
    parts
}

/// Pictures of as many widths of their own as the style limit holds, the rest of the block
/// limit sharing one: each width is a style. Counted by no limit before, 149,000 of their own
/// converted at 1,205 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_of_their_own_widths_at_the_style_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let pictures = MAX_BOOK_BLOCKS - SPARE_BLOCKS;
    write_epub(&path, &pictures_of_widths(pictures, MAX_BOOK_STYLES - 100));
    converts_under_the_ceiling("pictures of their own widths at the style limit", &path);
}

/// The same with every picture a width of its own: refused at the style limit.
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_of_their_own_widths_past_the_style_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let pictures = 149_000;
    write_epub(&path, &pictures_of_widths(pictures, pictures));
    let (got, peak) = convert_measured("149,000 pictures of their own widths", &path);
    match got {
        Err(Failure {
            refusal: Refusal::TooLarge { what },
            ..
        }) => assert_eq!(
            what,
            format!(
                "this book has more than {MAX_BOOK_STYLES} different styles of text and paragraphs"
            )
        ),
        Err(f) => panic!("refused: {}", f.refusal),
        Ok(_) => panic!("converted"),
    }
    assert!(peak < CEILING, "{} MB", peak / 1_000_000);
}

/// One paragraph of `runs` runs, one file, each run given by `run(i)`.
fn one_paragraph(runs: usize, run: impl Fn(usize) -> String) -> Vec<Part> {
    let body: String = (0..runs).map(run).collect();
    vec![Part::page("f0.xhtml".into(), "", &format!("<p>{body}</p>"))]
}

/// The worst case for runs: all of them in one paragraph of one file, alternating `<i>` and
/// `<b>` (two styles). The generator holds about 4.1 KB a run and, while it makes a
/// paragraph, about 1.5 KB more a run of that paragraph: 240,000 peaked at 1,354 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn one_paragraph_of_runs_at_the_run_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let alternating = |i: usize| {
        if i.is_multiple_of(2) {
            "<i>w</i>"
        } else {
            "<b>w</b>"
        }
        .to_owned()
    };
    write_epub(&path, &one_paragraph(MAX_BOOK_RUNS, alternating));
    converts_under_the_ceiling("one paragraph of runs at the run limit", &path);
}

/// One paragraph of runs each in a language of its own, so each a style, to the run limit:
/// past the style limit no style is made, and the book is refused after the paragraph. Checked
/// once a paragraph, with no stop, 200,000 peaked at 1,305 MB.
#[test]
#[ignore = "a measurement, for a release build"]
fn one_paragraph_of_runs_past_the_style_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let own = |i: usize| format!(r#"<span lang="x-a{i}">w</span>"#);
    write_epub(&path, &one_paragraph(MAX_BOOK_RUNS, own));
    let (got, peak) = convert_measured("one paragraph of runs of their own language", &path);
    match got {
        Err(Failure {
            refusal: Refusal::TooLarge { what },
            ..
        }) => assert!(what.contains("different styles"), "{what}"),
        Err(f) => panic!("refused: {}", f.refusal),
        Ok(_) => panic!("converted"),
    }
    assert!(peak < CEILING, "{} MB", peak / 1_000_000);
}

/// Pictures among words each of a width of its own, more than the style limit holds: each
/// width is a style (`s_ipic`), refused as it is made.
#[test]
#[ignore = "a measurement, for a release build"]
fn pictures_among_words_of_their_own_widths_past_the_style_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let pictures = 2 * MAX_BOOK_STYLES;
    let body: String = (0..pictures / 1_000)
        .map(|k| {
            let words: String = (k * 1_000..(k + 1) * 1_000)
                .map(|i| {
                    format!(
                        r#"w<img src="a.png" alt="" style="width: {}.{:03}em"/>"#,
                        1 + i / 1_000,
                        i % 1_000
                    )
                })
                .collect();
            format!("<p>{words}</p>")
        })
        .collect();
    write_epub(
        &path,
        &[
            Part::page("f0.xhtml".into(), "", &body),
            Part::item("a.png", "image/png", small_png()),
        ],
    );
    let (got, peak) = convert_measured("pictures among words of their own widths", &path);
    match got {
        Err(Failure {
            refusal: Refusal::TooLarge { what },
            ..
        }) => assert!(what.contains("different styles"), "{what}"),
        Err(f) => panic!("refused: {}", f.refusal),
        Ok(_) => panic!("converted"),
    }
    assert!(peak < CEILING, "{} MB", peak / 1_000_000);
}
