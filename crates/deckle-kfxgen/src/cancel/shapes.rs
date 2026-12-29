// SPDX-License-Identifier: GPL-3.0-only
//! Slow books against a 50 ms deadline: each stops with `TimedOut` within 2 s, on a loaded
//! machine and in a debug build. Each shape runs well past 50 ms without a deadline (the
//! ignored `slow_shapes_without_a_deadline` measures them), and each test asserts the error,
//! so none passes by finishing first. The book is read, or converted, before the deadline is
//! set when the shape's work is in a later step, so the deadline passes in that step's loop.
//! A step run alone whose release build takes under about 0.3 s gets [`STEP_DEADLINE`]
//! instead, which its first clock read sees passed.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::with_deadline;
use crate::book::{self, read_book};
use crate::convert::{
    self, CalibreOpf, ConvertOptions, ItemError, Resolver, Serials, TextBudget, Walk,
    inline_blocks_as_spans, rename_by_display, spine_items,
};
use crate::css::DEFAULT_PROFILE;
use crate::generate::chapters::{Chapter, read_chapters};
use crate::generate::{GenerateError, chapter_content, generate};
use crate::pyvalue::PyValue;

const DEADLINE: Duration = Duration::from_millis(50);
/// The deadline of a step run alone that is too quick for [`DEADLINE`] in a release build
/// (200,000 blank paragraphs take 74 ms there): nothing else runs under it.
const STEP_DEADLINE: Duration = Duration::from_millis(1);
const WITHIN: Duration = Duration::from_secs(2);

/// How a shape ended: whether with its step's `TimedOut`, what it gave, and how long it ran.
struct Outcome {
    timed_out: bool,
    got: String,
    took: Duration,
}

/// A slow book and the step it is slow in, run with the deadline given, if any.
type Shape = fn(Option<Duration>) -> Outcome;

/// `f`, with `deadline` set if one is given.
fn run<T, E: std::fmt::Debug>(
    deadline: Option<Duration>,
    f: impl FnOnce() -> Result<T, E>,
    timed_out: impl Fn(&E) -> bool,
) -> Outcome {
    let start = Instant::now();
    let got = match deadline {
        Some(d) => with_deadline(d, f),
        None => f(),
    };
    let took = start.elapsed();
    Outcome {
        timed_out: got.as_ref().is_err_and(&timed_out),
        got: format!("{:?}", got.map(|_| ())),
        took,
    }
}

/// `shape` stops with `TimedOut` within [`WITHIN`] of a [`DEADLINE`] set.
fn stops(shape: Shape) {
    stops_after(shape, DEADLINE);
}

/// [`stops`] with a deadline of `deadline`: one past the steps before the slow one, which
/// check too.
fn stops_after(shape: Shape, deadline: Duration) {
    let Outcome {
        timed_out,
        got,
        took,
    } = shape(Some(deadline));
    assert!(timed_out, "{got}");
    assert!(took < WITHIN, "{took:?}");
}

/// [`stops`], on a thread whose stack holds a debug build's parser and walk at 250 levels.
fn stops_deep(shape: Shape) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || stops(shape))
        .unwrap()
        .join()
        .unwrap();
}

fn book_timed_out(e: &book::Error) -> bool {
    matches!(e, book::Error::TimedOut)
}

fn convert_timed_out(e: &convert::Error) -> bool {
    matches!(e, convert::Error::TimedOut)
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// An XHTML page of `body`, linking `s.css`.
fn page(body: &str) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><link rel="stylesheet" type="text/css" href="s.css"/></head><body>{body}</body></html>"#
    )
}

/// An EPUB 2 book at `dir/book.epub` of `pages` (name, whole file) in spine order, `s.css`
/// holding `css`, and `files` (name, media type, bytes) in its manifest.
fn epub(
    dir: &Path,
    pages: &[(String, String)],
    css: &str,
    files: &[(String, &str, &[u8])],
) -> PathBuf {
    let mut items = String::from(r#"<item id="css" href="s.css" media-type="text/css"/>"#);
    let mut spine = String::new();
    for (i, (name, _)) in pages.iter().enumerate() {
        items += &format!(r#"<item id="p{i}" href="{name}" media-type="application/xhtml+xml"/>"#);
        spine += &format!(r#"<itemref idref="p{i}"/>"#);
    }
    for (i, (name, media_type, _)) in files.iter().enumerate() {
        items += &format!(r#"<item id="f{i}" href="{name}" media-type="{media_type}"/>"#);
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
    );
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
        ("content.opf", opf.as_bytes()),
        ("s.css", css.as_bytes()),
    ];
    entries.extend(pages.iter().map(|(n, p)| (n.as_str(), p.as_bytes())));
    entries.extend(files.iter().map(|(n, _, d)| (n.as_str(), *d)));
    let path = dir.join("book.epub");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true);
    for (name, data) in entries {
        zip.start_file(name, stored).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    path
}

/// A book of one page of `body`, its stylesheet `css`.
fn one_page(dir: &Path, body: &str, css: &str) -> PathBuf {
    epub(dir, &[("a.xhtml".into(), page(body))], css, &[])
}

/// One pass of the block walk over every file of the book at `path`, read before.
fn walk(path: &Path, deadline: Option<Duration>) -> Outcome {
    let mut book = read_book(path).unwrap();
    let opf = CalibreOpf::new(&book).unwrap();
    let opts = ConvertOptions::default();
    let mut serials = Serials::default();
    run(
        deadline,
        || spine_items(&mut book, &opf, &opts, &mut serials, false, &mut Vec::new()),
        convert_timed_out,
    )
}

// ---------------------------------------------------------------------------------------
// Reading the book
// ---------------------------------------------------------------------------------------

/// `read_book` of a book of one page of `body`, its stylesheet `css`.
fn read(body: &str, css: &str, deadline: Option<Duration>) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let path = one_page(dir.path(), body, css);
    run(deadline, || read_book(&path), book_timed_out)
}

/// Bytes of a page just under [`deckle_limits::MAX_CONTENT_FILE_BYTES`].
fn just_under_the_file_limit() -> usize {
    usize::try_from(deckle_limits::MAX_CONTENT_FILE_BYTES).unwrap() - (1 << 20)
}

/// Paragraphs read as HTML (a bare `&` makes it not XML), just under the file limit.
fn html_at_the_file_limit(deadline: Option<Duration>) -> Outcome {
    let p = format!("<p>{}</p>", "word ".repeat(200));
    let body = format!(
        "<p>a & b</p>{}",
        p.repeat(just_under_the_file_limit() / p.len())
    );
    read(&body, "", deadline)
}

/// Tags of 256 attributes each, just under the file limit, read as HTML (a bare `&`) or as XML.
fn tags_of_256_attributes(xml: bool, deadline: Option<Duration>) -> Outcome {
    let attrs: String = (0..256).map(|i| format!(r#" a{i}="v""#)).collect();
    let tag = format!("<b{attrs}>x</b>");
    let lead = if xml { "<p>a</p>" } else { "<p>a & b</p>" };
    let body = format!(
        "{lead}{}",
        tag.repeat(just_under_the_file_limit() / tag.len())
    );
    read(&body, "", deadline)
}

/// One `<p>` of 80,000 attributes that the XML scan does not see, read as HTML: `html5ever`
/// compares each attribute with the ones before it (DIVERGENCES.md, "Files too large to read").
fn one_tag_of_80000_attributes(deadline: Option<Duration>) -> Outcome {
    let attrs: String = (0..80_000).map(|i| format!(" a{i}=1")).collect();
    let page = format!(
        r#"<html><head><title>T</title></head><body><script><x y="</script><p{attrs}>"</script></body></html>"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = epub(dir.path(), &[("a.xhtml".into(), page)], "", &[]);
    run(deadline, || read_book(&path), book_timed_out)
}

/// 50,000 rules whose subject every `<span>` is, each asking for an ancestor none has, against
/// 2,000 spans: about 100 million steps, the most one file may take.
fn rules_50000(deadline: Option<Duration>) -> Outcome {
    let css: String = (0..50_000)
        .map(|i| format!("q{i} span {{ color: red }}\n"))
        .collect();
    read(&"<p><span>x</span></p>".repeat(2_000), &css, deadline)
}

#[test]
fn an_html_file_at_the_file_limit_stops_while_it_is_parsed() {
    stops(html_at_the_file_limit);
}

#[test]
fn a_file_of_256_attribute_tags_read_as_html_stops() {
    stops(|d| tags_of_256_attributes(false, d));
}

/// Stopped before `roxmltree` parses it, which no check divides (0.7 s for this file in a
/// release build).
#[test]
fn a_file_of_256_attribute_tags_read_as_xml_stops() {
    stops(|d| tags_of_256_attributes(true, d));
}

#[test]
fn a_tag_of_80000_attributes_read_as_html_stops() {
    // Reading the file up to `html5ever` takes about 50 ms in a debug build.
    stops_after(one_tag_of_80000_attributes, Duration::from_millis(500));
}

#[test]
fn a_stylesheet_of_50000_rules_stops_while_it_is_matched() {
    stops(rules_50000);
}

// ---------------------------------------------------------------------------------------
// Converting it
// ---------------------------------------------------------------------------------------

/// The walk of one page of `body`, its stylesheet `css`.
fn walk_page(body: &str, css: &str, deadline: Option<Duration>) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    walk(&one_page(dir.path(), body, css), deadline)
}

fn anchors_240000(deadline: Option<Duration>) -> Outcome {
    let ids: String = (0..240_000)
        .map(|i| format!(r#"<a id="i{i}"></a>"#))
        .collect();
    walk_page(&format!("{ids}<p>x</p>"), "", deadline)
}

/// The same anchors inside one paragraph, through the inline walk alone: the earlier steps of
/// a pass check too, and would stop it first.
fn anchors_240000_in_a_paragraph(deadline: Option<Duration>) -> Outcome {
    let ids: String = (0..240_000)
        .map(|i| format!(r#"<a id="i{i}"></a>"#))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let book = read_book(&one_page(dir.path(), &format!("<p>x{ids}</p>"), "")).unwrap();
    let file = &book.files[0];
    let p = (file.dom.descendants())
        .find(|&n| file.dom.tag(n) == "p")
        .unwrap();
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let mut walk = Walk::new(file, &resolver, &mut serials);
    run(
        deadline,
        || walk.inline(p),
        |e| matches!(e, ItemError::Error(convert::Error::TimedOut)),
    )
}

/// `body`, its stylesheet `css`, through the search for blocks drawn inline alone (it runs
/// before the walk, which checks too).
fn search_for_inline_blocks(body: &str, css: &str, deadline: Option<Duration>) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let book = read_book(&one_page(dir.path(), body, css)).unwrap();
    let file = &book.files[0];
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(file, &resolver, &mut serials);
    run(
        deadline,
        || inline_blocks_as_spans(&walk).map(drop),
        |e| matches!(e, ItemError::Error(convert::Error::TimedOut)),
    )
}

/// One `<p>` of 60,000 spans drawn as blocks round a picture each, through both renaming
/// searches (`_rename_by_display`): each span is resolved and looked through for its picture.
fn picture_spans_60000_searched(deadline: Option<Duration>) -> Outcome {
    let body = format!(
        "<p>{}</p>",
        "<span class=\"c\"><img src=\"a.png\"/></span>".repeat(60_000)
    );
    let dir = tempfile::tempdir().unwrap();
    let book = read_book(&one_page(dir.path(), &body, ".c { display: block }")).unwrap();
    let file = &book.files[0];
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(file, &resolver, &mut serials);
    run(
        deadline,
        || rename_by_display(&walk).map(drop),
        |e| matches!(e, ItemError::Error(convert::Error::TimedOut)),
    )
}

/// 60,000 paragraphs, each a candidate the search resolves.
fn paragraphs_60000_searched(deadline: Option<Duration>) -> Outcome {
    let body = "<p>A short page of text.</p>".repeat(60_000);
    search_for_inline_blocks(&body, "", deadline)
}

/// One `<div>` drawn inline round 60,000 spans, each looked through for a block.
fn an_inline_div_of_60000_spans_searched(deadline: Option<Duration>) -> Outcome {
    let body = format!("<div>{}</div>", "<span>x</span>".repeat(60_000));
    search_for_inline_blocks(&body, "div { display: inline }", deadline)
}

fn rows_20000(deadline: Option<Duration>) -> Outcome {
    let rows = "<tr><td>a</td><td>b</td></tr>".repeat(20_000);
    walk_page(&format!("<table>{rows}</table>"), "", deadline)
}

/// A table of 20,000 rows through `_table_is_native` alone: the walk's checks before and after
/// it would stop it first.
fn rows_20000_searched_for_a_native_table(deadline: Option<Duration>) -> Outcome {
    let rows = "<tr><td>a</td><td>b</td></tr>".repeat(20_000);
    let body = format!("<table><tbody>{rows}</tbody></table>");
    let dir = tempfile::tempdir().unwrap();
    let book = read_book(&one_page(dir.path(), &body, "")).unwrap();
    let file = &book.files[0];
    let table = (file.dom.descendants())
        .find(|&n| file.dom.tag(n) == "table")
        .unwrap();
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let mut walk = Walk::new(file, &resolver, &mut serials);
    run(
        deadline,
        || convert::table_is_native_alone(&mut walk, table),
        |e| matches!(e, ItemError::Error(convert::Error::TimedOut)),
    )
}

/// 250 nested `<div>`s, each with a style of its own, round 5,000 paragraphs: each paragraph's
/// styles are resolved through the whole chain.
fn deep_style_chain(deadline: Option<Duration>) -> Outcome {
    let css: String = (0..250)
        .map(|i| format!(".d{i} {{ margin-left: {i}px; font-size: 101% }}\n"))
        .collect();
    let open: String = (0..250).map(|i| format!(r#"<div class="d{i}">"#)).collect();
    let body = format!(
        "{open}{}{}",
        "<p>A paragraph.</p>".repeat(5_000),
        "</div>".repeat(250)
    );
    walk_page(&body, &css, deadline)
}

#[test]
fn a_file_of_240000_anchors_stops_in_the_walk() {
    stops(anchors_240000);
}

#[test]
fn a_paragraph_of_240000_anchors_stops_in_the_inline_walk() {
    stops(anchors_240000_in_a_paragraph);
}

#[test]
fn paragraphs_stop_in_the_search_for_blocks_drawn_inline() {
    stops_after(paragraphs_60000_searched, STEP_DEADLINE);
}

#[test]
fn an_inline_div_stops_while_it_is_looked_through() {
    stops_after(an_inline_div_of_60000_spans_searched, STEP_DEADLINE);
}

#[test]
fn spans_drawn_as_blocks_stop_while_they_are_looked_through_for_pictures() {
    stops_after(picture_spans_60000_searched, STEP_DEADLINE);
}

#[test]
fn a_table_of_20000_rows_stops_in_the_walk() {
    stops(rows_20000);
}

#[test]
fn a_table_of_20000_rows_stops_while_it_is_checked_for_a_native_one() {
    stops(rows_20000_searched_for_a_native_table);
}

#[test]
fn paragraphs_under_a_deep_style_chain_stop_in_the_walk() {
    stops_deep(deep_style_chain);
}

// ---------------------------------------------------------------------------------------
// Pictures and fonts
// ---------------------------------------------------------------------------------------

/// A `side` × `side` grey PNG of 1 bit a pixel, its bits noise (from `seed`), its 1s clear:
/// drawn onto white and written again at the encoder's best level.
pub(crate) fn clear_noise(side: u32, mut seed: u32) -> Vec<u8> {
    fn chunk(png: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(kind);
        png.extend(body);
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        png.extend(crc.sum().to_be_bytes());
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for _ in 0..side {
        let row: Vec<u8> = std::iter::once(0)
            .chain((0..side.div_ceil(8)).map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            }))
            .collect();
        z.write_all(&row).unwrap();
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let ihdr = [
        &side.to_be_bytes()[..],
        &side.to_be_bytes(),
        &[1, 0, 0, 0, 0],
    ]
    .concat();
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"tRNS", &[0, 1]);
    chunk(&mut png, b"IDAT", &z.finish().unwrap());
    chunk(&mut png, b"IEND", b"");
    png
}

/// A WOFF of one `glyf` table that inflates to `size` bytes of zeros, with the tables
/// `_check_sfnt` asks for.
fn woff(size: usize) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&vec![0; size]).unwrap();
    let glyf = z.finish().unwrap();
    let small = [b"cmap", b"head", b"hhea", b"hmtx", b"maxp"];
    let tables = 1 + small.len();
    let mut dir = Vec::new();
    let mut body = Vec::new();
    let mut offset = 44 + 20 * tables;
    let mut entry = |tag: &[u8; 4], data: &[u8], orig: usize, body: &mut Vec<u8>| {
        dir.extend(tag);
        dir.extend((offset as u32).to_be_bytes());
        dir.extend((data.len() as u32).to_be_bytes());
        dir.extend((orig as u32).to_be_bytes());
        dir.extend(0u32.to_be_bytes());
        body.extend(data);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
        offset = 44 + 20 * tables + body.len();
    };
    entry(b"cmap", &[1; 54], 54, &mut body);
    entry(b"glyf", &glyf, size, &mut body);
    for tag in &small[1..] {
        entry(tag, &[2; 54], 54, &mut body);
    }
    let total = 44 + dir.len() + body.len();
    let mut out = b"wOFF\x00\x01\x00\x00".to_vec();
    out.extend((total as u32).to_be_bytes());
    out.extend((tables as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend(((size + 54 * 5 + 12 + 16 * tables) as u32).to_be_bytes());
    out.resize(44, 0);
    out.extend(dir);
    out.extend(body);
    out
}

/// `convert::images` of a book showing `pngs` (name, bytes).
fn pictures(pngs: &[(String, Vec<u8>)], deadline: Option<Duration>) -> Outcome {
    let files: Vec<(String, &str, &[u8])> = pngs
        .iter()
        .map(|(n, d)| (n.clone(), "image/png", &d[..]))
        .collect();
    let body: String = pngs
        .iter()
        .map(|(n, _)| format!(r#"<p><img src="{n}" alt=""/></p>"#))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = epub(dir.path(), &[("a.xhtml".into(), page(&body))], "", &files);
    let book = read_book(&path).unwrap();
    let opts = ConvertOptions::default();
    run(
        deadline,
        || convert::images(&book, &path, &opts),
        convert_timed_out,
    )
}

/// 500 transparent PNGs, each drawn onto white. Of 256 pixels, not 1,920, so that one picture,
/// which no check divides, ends well within the 2 s in a debug build.
fn drawn_pictures_500(deadline: Option<Duration>) -> Outcome {
    let pngs: Vec<(String, Vec<u8>)> = (0..500)
        .map(|i| (format!("p{i}.png"), clear_noise(256, i)))
        .collect();
    pictures(&pngs, deadline)
}

#[test]
fn many_drawn_pictures_stop_between_pictures() {
    stops(drawn_pictures_500);
}

/// 60 fonts, each a WOFF unpacking to 4 MiB.
fn fonts_60(deadline: Option<Duration>) -> Outcome {
    let font = woff(4 << 20);
    let names: Vec<String> = (0..60).map(|i| format!("f{i}.woff")).collect();
    let css: String = names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("@font-face {{ font-family: F{i}; src: url({n}) }}\n"))
        .collect();
    let files: Vec<(String, &str, &[u8])> = names
        .iter()
        .map(|n| (n.clone(), "font/woff", &font[..]))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = epub(
        dir.path(),
        &[("a.xhtml".into(), page("<p>x</p>"))],
        &css,
        &files,
    );
    let book = read_book(&path).unwrap();
    let opts = ConvertOptions::default();
    run(
        deadline,
        || convert::font_table(&book, &path, &opts),
        convert_timed_out,
    )
}

#[test]
fn a_font_table_of_many_fonts_stops_between_fonts() {
    stops(fonts_60);
}

// ---------------------------------------------------------------------------------------
// Generating the KFX
// ---------------------------------------------------------------------------------------

fn chapters_2000(deadline: Option<Duration>) -> Outcome {
    let pages: Vec<(String, String)> = (0..2_000)
        .map(|i| {
            let body = format!(
                "<h1>Chapter {i}</h1>{}",
                "<p>A short page of text.</p>".repeat(5)
            );
            (format!("f{i}.xhtml"), page(&body))
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = epub(dir.path(), &pages, "", &[]);
    let model = convert::convert(&path, &ConvertOptions::default())
        .unwrap()
        .model;
    run(
        deadline,
        || generate(&model),
        |e| matches!(e, GenerateError::TimedOut),
    )
}

/// One chapter of 100,000 paragraphs: too slow to convert in a debug build's suite, so only
/// measured (`slow_shapes_without_a_deadline`).
fn paragraphs_100000(deadline: Option<Duration>) -> Outcome {
    let body = "<p>A short page of text.</p>".repeat(100_000);
    let dir = tempfile::tempdir().unwrap();
    let path = one_page(dir.path(), &body, "");
    let model = convert::convert(&path, &ConvertOptions::default())
        .unwrap()
        .model;
    run(
        deadline,
        || generate(&model),
        |e| matches!(e, GenerateError::TimedOut),
    )
}

#[test]
fn a_book_of_2000_chapters_stops_in_the_generator() {
    stops(chapters_2000);
}

/// `v[key]`, `v` a dict holding it.
fn field<'v>(v: &'v mut PyValue, key: &str) -> &'v mut PyValue {
    let PyValue::Dict(pairs) = v else {
        panic!("not a dict")
    };
    let (_, value) = (pairs.iter_mut())
        .find(|(k, _)| k.as_str() == Some(key))
        .unwrap();
    value
}

/// The chapters a book of one page of `body` makes, its one chapter's blocks changed by
/// `edit`, read as the generator reads them.
fn chapters_of(body: &str, edit: impl FnOnce(&mut Vec<PyValue>)) -> Vec<Chapter> {
    let dir = tempfile::tempdir().unwrap();
    let path = one_page(dir.path(), body, "");
    let mut args = convert::convert(&path, &ConvertOptions::default())
        .unwrap()
        .model
        .args;
    let PyValue::List(chapters) = field(&mut args, "chapters") else {
        panic!("chapters: not a list")
    };
    let PyValue::List(blocks) = field(&mut chapters[0], "blocks") else {
        panic!("blocks: not a list")
    };
    edit(blocks);
    read_chapters(field(&mut args, "chapters")).unwrap()
}

/// `_build_chapter_content` alone of one chapter of 200,000 blank paragraphs, which emit no
/// entry: the loop over the chapter's entries after it has none to check.
fn blank_paragraphs_200000(deadline: Option<Duration>) -> Outcome {
    let chapters = chapters_of("<p>a</p><p>b</p>", |blocks| {
        let mut blank = blocks[1].clone();
        *field(&mut blank, "text") = PyValue::Str(" ".into());
        *blocks = vec![blank; 200_000];
    });
    run(
        deadline,
        || chapter_content(&chapters),
        |e| matches!(e, GenerateError::TimedOut),
    )
}

/// `_build_chapter_content` alone of one chapter of one box of 40,000 paragraphs: one block,
/// so the loop over blocks checks once, and 40,000 entries after it.
fn a_box_of_40000_paragraphs(deadline: Option<Duration>) -> Outcome {
    let body = r#"<div style="border: 1px solid black"><p>a</p><p>b</p></div>"#;
    let chapters = chapters_of(body, |blocks| {
        let PyValue::List(inner) = field(&mut blocks[0], "blocks") else {
            panic!("a box's blocks: not a list")
        };
        let paragraph = inner[0].clone();
        *inner = vec![paragraph; 40_000];
    });
    run(
        deadline,
        || chapter_content(&chapters),
        |e| matches!(e, GenerateError::TimedOut),
    )
}

#[test]
fn blank_paragraphs_stop_in_the_generator_loop_over_blocks() {
    stops_after(blank_paragraphs_200000, STEP_DEADLINE);
}

#[test]
fn a_box_of_many_paragraphs_stops_in_the_generator_loop_over_entries() {
    stops_after(a_box_of_40000_paragraphs, STEP_DEADLINE);
}

// ---------------------------------------------------------------------------------------
// Without a deadline
// ---------------------------------------------------------------------------------------

/// How long each shape runs without a deadline, and one drawn picture, the longest piece of
/// work no check divides: 1,920 pixels square (written whole) and 10,000 (100 megapixels,
/// the most `MAX_IMAGE_PIXELS` lets one picture have, fitted to 1,920).
#[test]
#[ignore = "a measurement, for a release build"]
fn slow_shapes_without_a_deadline() {
    let shapes: [(&str, Shape); 19] = [
        ("HTML at the file limit", html_at_the_file_limit),
        ("256-attribute tags as HTML", |d| {
            tags_of_256_attributes(false, d)
        }),
        ("256-attribute tags as XML", |d| {
            tags_of_256_attributes(true, d)
        }),
        (
            "a tag of 80,000 attributes as HTML",
            one_tag_of_80000_attributes,
        ),
        ("50,000 rules", rules_50000),
        ("240,000 anchors", anchors_240000),
        (
            "240,000 anchors in a paragraph",
            anchors_240000_in_a_paragraph,
        ),
        (
            "60,000 paragraphs searched for inline blocks",
            paragraphs_60000_searched,
        ),
        (
            "an inline div of 60,000 spans searched",
            an_inline_div_of_60000_spans_searched,
        ),
        (
            "a paragraph of 60,000 picture spans searched",
            picture_spans_60000_searched,
        ),
        ("20,000 rows", rows_20000),
        (
            "20,000 rows checked for a native table",
            rows_20000_searched_for_a_native_table,
        ),
        ("deep style chain", deep_style_chain),
        ("500 drawn pictures", drawn_pictures_500),
        ("60 fonts", fonts_60),
        ("2,000 chapters", chapters_2000),
        ("a chapter of 100,000 paragraphs", paragraphs_100000),
        (
            "200,000 blank paragraphs, generator alone",
            blank_paragraphs_200000,
        ),
        (
            "a box of 40,000 paragraphs, generator alone",
            a_box_of_40000_paragraphs,
        ),
    ];
    let on_thread = |shape: Shape, d: Option<Duration>| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || shape(d))
            .unwrap()
            .join()
            .unwrap()
    };
    for (name, shape) in shapes {
        let out = on_thread(shape, None);
        let got = &out.got[..out.got.len().min(120)];
        eprintln!("{name}: {:?} ({got})", out.took);
        // Deadlines through the run: the longest it ran past one is the longest stretch
        // between checks these points fell in.
        let mut over = Duration::ZERO;
        for d in std::iter::once(DEADLINE).chain([1, 3, 5, 7, 9].map(|k| out.took * k / 10)) {
            let stopped = on_thread(shape, Some(d));
            let late = stopped.took.saturating_sub(d);
            eprintln!(
                "  deadline {d:?}: stopped at {:?}, timed out {}",
                stopped.took, stopped.timed_out
            );
            over = over.max(late);
        }
        eprintln!("  longest past a deadline: {over:?}");
    }
    for side in [1_920, 10_000] {
        let out = pictures(&[("p.png".into(), clear_noise(side, 1))], None);
        eprintln!(
            "one drawn picture of {side} px: {:?} ({})",
            out.took, out.got
        );
    }
}
