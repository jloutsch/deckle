// SPDX-License-Identifier: GPL-3.0-only
//! `convert`, every stage wired in `convert_oeb_to_kfx`'s order (plan Task 23): each source
//! fixture's whole model, and the KFX the generator makes from it.

use std::path::Path;

use deckle_kfx::fixtures;
use deckle_kfxgen::book::manifest_bytes;
use deckle_kfxgen::convert::{ConvertOptions, Converted, Error, convert, convert_into};
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::load::{Model, load_model};
use deckle_kfxgen::pyvalue::PyValue;
use deckle_limits::{MAX_CONTENT_FILE_BYTES, MAX_WARNING_CHARS, MAX_WARNINGS};

use crate::convert_args::sources;
use crate::convert_images::compare;
use crate::convert_support::model_diff;
use crate::support::{allocated_by, peak_by};
use crate::whole_book::NOT_PORTED;

/// The arguments that hold pictures.
const PICTURES: [&str; 2] = ["images", "cover_image"];

fn without_pictures(args: &PyValue) -> PyValue {
    let PyValue::Dict(pairs) = args else {
        panic!("args: not a dict")
    };
    let kept = pairs
        .iter()
        .filter(|(k, _)| !k.as_str().is_some_and(|k| PICTURES.contains(&k)));
    PyValue::Dict(kept.cloned().collect())
}

/// Where `ours` differs from `want`, kfxgen's arguments for the EPUB at `path`: every
/// argument by `model_diff` but the pictures, which follow Task 18's rule (`compare`): the
/// same hrefs, each picture kfxgen kept as the book has it byte for byte, each it made of the
/// same format, size and JPEG components. The pictures' order is not compared: Calibre lists
/// a book's pictures in another order from run to run.
pub(crate) fn args_diff(ours: &PyValue, want: &PyValue, path: &Path) -> Vec<String> {
    let mut out = model_diff(&without_pictures(ours), &without_pictures(want));
    let pictures = |args: &PyValue| -> Vec<(String, Vec<u8>)> {
        let Some(PyValue::Dict(pairs)) = args.get("images") else {
            panic!("images: not a dict")
        };
        let mut v: Vec<(String, Vec<u8>)> = pairs
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().unwrap().to_owned(),
                    v.as_bytes().unwrap().to_vec(),
                )
            })
            .collect();
        v.sort();
        v
    };
    let (mine, theirs) = (pictures(ours), pictures(want));
    let hrefs = |v: &[(String, Vec<u8>)]| v.iter().map(|(h, _)| h.clone()).collect::<Vec<_>>();
    if hrefs(&mine) != hrefs(&theirs) {
        out.push(format!(
            "[\"images\"]: {:?} where kfxgen has {:?}",
            hrefs(&mine),
            hrefs(&theirs)
        ));
    } else {
        for ((href, a), (_, b)) in mine.iter().zip(&theirs) {
            let raw = manifest_bytes(path, href).unwrap();
            out.extend(compare(&format!("[\"images\"][{href:?}]"), a, b, &raw));
        }
    }
    match (
        ours.get("cover_image").and_then(PyValue::as_bytes),
        want.get("cover_image").and_then(PyValue::as_bytes),
    ) {
        (None, None) => {}
        (Some(a), Some(b)) => {
            // The cover is one of the book's pictures, or made from one.
            let raw = (mine.iter().chain(&theirs))
                .map(|(h, _)| manifest_bytes(path, h).unwrap())
                .find(|r| r == b)
                .unwrap_or_default();
            out.extend(compare("[\"cover_image\"]", a, b, &raw));
        }
        (a, b) => out.push(format!(
            "[\"cover_image\"]: {} where kfxgen has {}",
            a.is_some(),
            b.is_some()
        )),
    }
    out
}

/// Whether the two models hold the same picture bytes.
fn same_pictures(ours: &PyValue, want: &PyValue) -> bool {
    let bytes = |args: &PyValue| {
        let mut v: Vec<(String, Vec<u8>)> = match args.get("images") {
            Some(PyValue::Dict(pairs)) => pairs
                .iter()
                .map(|(k, v)| (format!("{k:?}"), v.as_bytes().unwrap().to_vec()))
                .collect(),
            _ => Vec::new(),
        };
        v.sort();
        (
            v,
            args.get("cover_image")
                .and_then(PyValue::as_bytes)
                .map(<[u8]>::to_vec),
        )
    };
    bytes(ours) == bytes(want)
}

/// `ours` with `want`'s pictures, for a book whose pictures kfxgen made (re-encoded): the
/// rest of the book can still be compared byte for byte.
fn with_pictures_of(ours: &Model, want: &Model) -> Model {
    let PyValue::Dict(pairs) = &ours.args else {
        panic!("args: not a dict")
    };
    let pairs = pairs
        .iter()
        .map(|(k, v)| match k.as_str() {
            Some(name) if PICTURES.contains(&name) => {
                (k.clone(), want.args.get(name).unwrap().clone())
            }
            _ => (k.clone(), v.clone()),
        })
        .collect();
    Model {
        args: PyValue::Dict(pairs),
        ..ours.clone()
    }
}

/// Where the generator's bytes first differ from `expected.kfx` in `dir`, if they do.
fn kfx_diff(bytes: &[u8], dir: &Path) -> Option<String> {
    let want = std::fs::read(dir.join("expected.kfx")).unwrap();
    (bytes != want).then(|| {
        let at = bytes.iter().zip(&want).position(|(a, b)| a != b);
        format!(
            "bytes differ, first at offset {} (got {} bytes, want {})",
            at.unwrap_or(bytes.len().min(want.len())),
            bytes.len(),
            want.len()
        )
    })
}

/// How a converted book's KFX compared with kfxgen's.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Kfx {
    /// Byte for byte.
    Identical,
    /// Byte for byte once kfxgen's own pictures replace the ones made here.
    IdenticalWithKfxgensPictures,
    /// The generator refuses it, naming the feature.
    Unsupported(&'static str),
}

/// The KFX of `ours` against kfxgen's `expected.kfx` in `dir`: Err with where they differ.
pub(crate) fn check_kfx(ours: &Model, want: &Model, dir: &Path) -> Result<Kfx, String> {
    let out = match generate(ours) {
        Ok(out) => out,
        Err(GenerateError::Unsupported(f)) => return Ok(Kfx::Unsupported(f)),
        Err(e) => return Err(e.to_string()),
    };
    let Some(diff) = kfx_diff(&out.bytes, dir) else {
        return Ok(Kfx::Identical);
    };
    if same_pictures(&ours.args, &want.args) {
        return Err(diff);
    }
    let out = generate(&with_pictures_of(ours, want)).map_err(|e| e.to_string())?;
    match kfx_diff(&out.bytes, dir) {
        None => Ok(Kfx::IdenticalWithKfxgensPictures),
        Some(d) => Err(format!("with kfxgen's pictures, {d}")),
    }
}

fn converted(name: &str) -> (std::path::PathBuf, Converted) {
    let path = fixtures::kfxgen(&format!("sources/{name}.epub"));
    let got = convert(&path, &ConvertOptions::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
    (path, got)
}

/// For every source fixture, `convert` gives the model kfxgen gave: the whole argument tree,
/// pictures by Task 18's rule.
#[test]
fn convert_matches_every_model() {
    let names = sources();
    assert_eq!(names.len(), 72, "the source fixtures");
    let mut failures = Vec::new();
    for name in &names {
        let (path, got) = converted(name);
        let want = load_model(&fixtures::kfxgen(&format!("models/{name}")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for line in args_diff(&got.model.args, &want.args, &path) {
            failures.push(format!("{name}: {line}"));
        }
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    assert!(failures.is_empty(), "{} differences", failures.len());
}

/// For every source fixture, the generator makes kfxgen's KFX from `convert`'s model, byte
/// for byte: as it is where every picture passes through, with kfxgen's pictures where kfxgen
/// made some (`pictures_more`'s GIF, CMYK JPEG and oversize PNG; `transparent_pngs`'s PNGs Qt
/// drew onto white, whose pixels the port matches but not libpng's bytes, checked in
/// `convert_images`). The three books the generator does not port yet are refused by name.
#[test]
fn convert_then_generate_matches_expected_kfx() {
    let mut failures = Vec::new();
    let mut swapped = Vec::new();
    let mut identical = 0;
    for name in &sources() {
        let (_, got) = converted(name);
        let dir = fixtures::kfxgen(&format!("models/{name}"));
        let want = load_model(&dir).unwrap();
        let refused = NOT_PORTED.iter().find(|(n, _)| n == name).map(|(_, f)| *f);
        match (check_kfx(&got.model, &want, &dir), refused) {
            (Ok(Kfx::Identical), None) => identical += 1,
            (Ok(Kfx::IdenticalWithKfxgensPictures), None) => swapped.push(name.clone()),
            (Ok(Kfx::Unsupported(f)), Some(r)) if f == r => {}
            (got, _) => failures.push(format!("{name}: {got:?}, refused {refused:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // transparent_pngs: its alpha pictures are pixel-identical, not byte-identical (libpng via Qt).
    assert_eq!(swapped, ["pictures_more", "transparent_pngs"]);
    assert_eq!(identical, 72 - 2 - NOT_PORTED.len());
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// An EPUB 2 book at `path` of `a.xhtml` (a heading, a paragraph, an SVG drawing a word, an
/// audio clip, a table, a picture `x.png` that holds text), a stylesheet listed in the spine,
/// and `b.xhtml`, whose one paragraph kfxgen raises on (`text-align: 5px`); its NCX names
/// `a.xhtml`, an id `a.xhtml` lacks, and `b.xhtml`; `a.xhtml` has a read-aloud narration.
fn book_kfxgen_warns_about(path: &Path) {
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml" media-overlay="smil"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/><item id="css" href="s.css" media-type="text/css"/><item id="x" href="x.png" media-type="image/png"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx"><itemref idref="a"/><itemref idref="css"/><itemref idref="b"/></spine></package>"#;
    let point = |n: usize, label: &str, src: &str| {
        format!(
            r#"<navPoint id="p{n}" playOrder="{n}"><navLabel><text>{label}</text></navLabel><content src="{src}"/></navPoint>"#
        )
    };
    let ncx = format!(
        r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="x"/></head><docTitle><text>T</text></docTitle><navMap>{}{}{}</navMap></ncx>"#,
        point(1, "One", "a.xhtml"),
        point(2, "Gone", "a.xhtml#nowhere"),
        point(3, "Two", "b.xhtml"),
    );
    let a = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><h1>One</h1><p>Text.</p><svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text x="0" y="5">Hi</text></svg><audio src="x.mp3">Fallback.</audio><table><tr><td>a</td><td>b</td></tr></table><p><img src="x.png" alt=""/></p></body></html>"#;
    let b = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><link rel="stylesheet" type="text/css" href="s.css"/></head><body><p class="a">x</p></body></html>"#;
    let css = ".a { text-align: 5px }";
    let entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
        ("content.opf", opf.as_bytes(), opf.len() as u64),
        ("toc.ncx", ncx.as_bytes(), ncx.len() as u64),
        ("a.xhtml", a.as_bytes(), a.len() as u64),
        ("b.xhtml", b.as_bytes(), b.len() as u64),
        ("s.css", css.as_bytes(), css.len() as u64),
        ("x.png", b"text", 4),
    ];
    std::fs::write(path, fixtures::stored_zip(&entries)).unwrap();
}

/// What kfxgen logs as a warning and Calibre's spine reader too, in the order they log it:
/// a spine item that is no document, a file kfxgen raises on, words in an SVG picture, a
/// contents entry naming an id no block has and one naming a file that is left out, a table
/// written as rows, the narration and clip left out, and a picture kfxgen cannot read, which
/// it reads after the chapters (3b4340d). The texts are kfxgen's (a Python
/// `repr` written as Rust's `{:?}`), but for Calibre's, whose words are the port's.
#[test]
fn convert_says_what_kfxgen_warns_about() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_kfxgen_warns_about(&path);
    let opts = ConvertOptions {
        disable_native_tables: true,
        ..ConvertOptions::default()
    };
    let got = convert(&path, &opts).unwrap();
    let want = [
        r#"  Spine item "s.css" is not a document: left out"#,
        "  Spine item 2 parse failed (b.xhtml): AttributeError: compute_block_style: a \
         text-align Calibre reads as a number has no strip()",
        "  Words drawn in SVG pictures in 1 file are written after the picture, not over it \
         (#231)",
        // "One" lands on block 0, so the next missing id snaps to block 1.
        "  TOC anchor #nowhere not found in a.xhtml; snapping to block 1",
        r#"  TOC entry "Two" dropped: not in spine"#,
        "  1 table in 1 file written as one paragraph per row, so columns do not line up: \
         native tables are turned off (#219)",
        "  Left out, since kfxgen writes no audio or video: this book's read-aloud narration \
         and 1 audio or video clip in 1 file. The text and pictures are converted, with each \
         clip's fallback text (#248)",
        "  Skipping image \"x.png\": unsupported format (magic bytes 74657874); only JPEG and \
         PNG are emitted as KFX resources",
    ];
    assert_eq!(got.warnings, want);
}

/// A book whose only shown file kfxgen raises on shows nothing, and the warning saying why
/// comes back with the error (`convert_into`).
#[test]
fn the_warnings_said_before_an_error_come_back_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let page = r#"<head><title>T</title><style>.a { text-align: 5px }</style></head><body><p class="a">x</p></body>"#;
    book_of_pages(&path, &[("a.xhtml", page)], &[("One", "a.xhtml")]);
    let mut warnings = Vec::new();
    let got = convert_into(&path, &ConvertOptions::default(), &mut warnings);
    assert!(matches!(got, Err(Error::NoContent)), "{got:?}");
    assert_eq!(
        warnings,
        [
            "  Spine item 1 parse failed (a.xhtml): AttributeError: compute_block_style: a \
             text-align Calibre reads as a number has no strip()"
        ]
    );
}

/// A 15 MB NCX of entries naming a file kfxgen raises on, so shown nowhere, each with a title
/// of 1,000 two-byte characters: each title in a warning is cut at `MAX_WARNING_CHARS`
/// characters, and past `MAX_WARNINGS` lines only a count of the rest is kept, in the last.
#[test]
fn warnings_are_bounded_in_number_and_length() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let title = "é".repeat(1_000);
    let n = 15_000_000 / title.len() + 1;
    let points: Vec<(String, String)> = (0..n)
        .map(|i| (title.clone(), format!("b.xhtml#p{i}")))
        .collect();
    let points: Vec<(&str, &str)> = (points.iter())
        .map(|(t, s)| (t.as_str(), s.as_str()))
        .collect();
    let failing = r#"<head><title>T</title><style>.a { text-align: 5px }</style></head><body><p class="a">x</p></body>"#;
    book_of_pages(
        &path,
        &[("a.xhtml", "<p>Text.</p>"), ("b.xhtml", failing)],
        &points,
    );
    assert!(std::fs::metadata(&path).unwrap().len() > 15_000_000);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    assert_eq!(got.warnings.len(), MAX_WARNINGS);
    let cut = format!("{}…", "é".repeat(MAX_WARNING_CHARS));
    let dropped = format!("  TOC entry {cut:?} dropped: not in spine");
    assert!(got.warnings[0].starts_with("  Spine item 2 parse failed (b.xhtml)"));
    for w in &got.warnings[1..MAX_WARNINGS - 1] {
        assert_eq!(w, &dropped);
    }
    // The parse failure and `n` entries, less the lines kept before the count.
    assert_eq!(
        got.warnings.last().unwrap(),
        &format!("  and {} more warnings", 1 + n - (MAX_WARNINGS - 1))
    );
}

/// A name of 300 characters: `c` repeated, then `.ext`.
fn long_name(c: char, ext: &str) -> String {
    format!("{}.{ext}", c.to_string().repeat(300 - 1 - ext.len()))
}

/// The `i`th picture of [`book_of_long_names`].
fn long_picture(i: usize) -> String {
    format!("{i:04}{}", &long_name('p', "png")[4..])
}

/// `name` as a warning shows it: its first 200 characters and "…".
fn cut_name(name: &str) -> String {
    format!("{}…", &name[..MAX_WARNING_CHARS])
}

/// A book whose names are all 300 characters long ([`long_name`]): a page `a…` showing
/// `pictures` unreadable pictures ([`long_picture`]; bytes neither JPEG, PNG nor GIF) by
/// `<img>` (Calibre drops a picture no page uses), a stylesheet `s…` listed in the spine, a page
/// `f…` kfxgen raises on, and a contents entry naming an id `m…` the first page lacks.
fn book_of_long_names(path: &Path, pictures: usize) {
    let (page, sheet, failing) = (
        long_name('a', "xhtml"),
        long_name('s', "css"),
        long_name('f', "xhtml"),
    );
    let fragment = "m".repeat(300);
    let pics: Vec<String> = (0..pictures).map(long_picture).collect();
    let imgs: String = pics
        .iter()
        .map(|p| format!(r#"<img src="{p}"/>"#))
        .collect();
    let mut items = format!(
        r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="a" href="{page}" media-type="application/xhtml+xml"/><item id="s" href="{sheet}" media-type="text/css"/><item id="f" href="{failing}" media-type="application/xhtml+xml"/>"#
    );
    for (i, p) in pics.iter().enumerate() {
        items += &format!(r#"<item id="p{i}" href="{p}" media-type="image/png"/>"#);
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine toc="ncx"><itemref idref="a"/><itemref idref="s"/><itemref idref="f"/></spine></package>"#
    );
    let ncx = format!(
        r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="x"/></head><docTitle><text>T</text></docTitle><navMap><navPoint id="p0" playOrder="0"><navLabel><text>One</text></navLabel><content src="{page}#{fragment}"/></navPoint></navMap></ncx>"#
    );
    let xhtml = |head: &str, body: &str| {
        format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{head}</head><body>{body}</body></html>"#
        )
    };
    let a = xhtml("", &format!("<p>Text.</p>{imgs}"));
    let f = xhtml(
        "<style>.a { text-align: 5px }</style>",
        r#"<p class="a">x</p>"#,
    );
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
        ("content.opf", opf.as_bytes(), opf.len() as u64),
        ("toc.ncx", ncx.as_bytes(), ncx.len() as u64),
        (&page, a.as_bytes(), a.len() as u64),
        (&sheet, b"p {}", 4),
        (&failing, f.as_bytes(), f.len() as u64),
    ];
    for p in &pics {
        entries.push((p, b"not a picture", 13));
    }
    std::fs::write(path, fixtures::stored_zip(&entries)).unwrap();
}

/// Every kind of warning that names the book's files cuts the name at `MAX_WARNING_CHARS`:
/// a stylesheet in the spine, unreadable pictures, a page kfxgen raises on, an entry naming a
/// missing id. Past `MAX_WARNINGS` the pictures' own count is carried into the book's: 1,100
/// pictures and the three others give 996 picture lines kept and 104 counted.
#[test]
fn warnings_of_every_kind_are_cut_and_counted() {
    let picture = |i: usize| {
        format!(
            "  Skipping image {:?}: unsupported format (magic bytes 6e6f7420); only JPEG and \
             PNG are emitted as KFX resources",
            cut_name(&long_picture(i))
        )
    };
    let sheet = format!(
        "  Spine item {:?} is not a document: left out",
        cut_name(&long_name('s', "css"))
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("few.epub");
    book_of_long_names(&path, 2);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    // The pictures are read after the chapters (3b4340d).
    let chapters = [
        format!(
            "  Spine item 2 parse failed ({}): AttributeError: compute_block_style: a \
             text-align Calibre reads as a number has no strip()",
            cut_name(&long_name('f', "xhtml"))
        ),
        format!(
            "  TOC anchor #{} not found in {}; snapping to block 0",
            cut_name(&"m".repeat(300)),
            cut_name(&long_name('a', "xhtml"))
        ),
    ];
    let mut want = vec![sheet.clone()];
    want.extend(chapters.iter().cloned());
    want.extend([picture(0), picture(1)]);
    assert_eq!(got.warnings, want);

    let path = dir.path().join("many.epub");
    book_of_long_names(&path, 1_100);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    assert_eq!(got.warnings.len(), MAX_WARNINGS);
    assert_eq!(got.warnings[0], sheet);
    assert_eq!(got.warnings[1..3], chapters);
    for (i, w) in got.warnings[3..MAX_WARNINGS - 1].iter().enumerate() {
        assert_eq!(w, &picture(i));
    }
    assert_eq!(got.warnings[MAX_WARNINGS - 1], "  and 104 more warnings");
}

/// An EPUB 2 book at `path` of the pages `files` (name, `<body>` content) in that spine
/// order, with an NCX of `points` (label, src).
pub(crate) fn book_of_pages(path: &Path, files: &[(&str, &str)], points: &[(&str, &str)]) {
    book_with(path, files, points, "", None);
}

/// A span's left margin of 42 digits (#781) is past `MAX_NUMBER`, so no margin since kfxgen
/// 77a0698 (#867), and the book is made; calibre rounds a fraction to six places, so no CSS
/// length reaches the generator longer than deckle-kfx's decimal (38 digits) holds.
#[test]
fn a_span_margin_of_42_digits_is_no_margin() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    for digits in [
        format!("1{}", "0".repeat(41)),
        format!("1.{}1", "0".repeat(40)),
    ] {
        let page = format!(r#"<p>a <span style="margin-left: {digits}em">b</span> c</p>"#);
        book_of_pages(&path, &[("a.xhtml", &page)], &[]);
        let got = convert(&path, &ConvertOptions::default()).unwrap();
        assert!(generate(&got.model).is_ok(), "{digits}");
    }
}

/// QA's book on kfxgen #870: a 1e6px root on the first page only, so the second page's
/// 32px `<h1>` is 0.00003 of the 1e6px main size, which rounded to 0 at 4 places and was
/// divided by. Since kfxgen b4a3c25 a size above 0 is never written under 0.0001.
#[test]
fn a_small_heading_in_a_huge_main_size_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let prose = "words that run on for a while so the paragraph has some length.";
    let one = format!(
        "<head><title>p</title><style>html {{ font-size: 1000000px }} \
         p.d {{ font-size: 2rem; margin-left: 3rem }}</style></head>\
         <body><h1>One</h1><p class=\"d\">N1 {prose}</p><p>N1b {prose}</p>\
         <p>N1c {prose}</p></body>"
    );
    let two = format!("<h1>Two</h1><p>N2 after {prose}</p>");
    book_of_pages(
        &path,
        &[("c1.xhtml", &one), ("c2.xhtml", &two)],
        &[("One", "c1.xhtml"), ("Two", "c2.xhtml")],
    );
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let kfx = generate(&got.model).unwrap();
    let sizes: Vec<(i64, i32)> = kfx
        .fragments
        .iter()
        .filter(|f| f.ftype.as_str() == "$157")
        .filter_map(
            |f| match f.value.as_struct()?.get("$16")?.as_struct()?.get("$307")? {
                deckle_kfx::ion::Value::Decimal(d) => Some((d.coefficient as i64, d.exponent)),
                _ => None,
            },
        )
        .collect();
    assert!(sizes.contains(&(1, -4)), "{sizes:?}");
    assert!(sizes.iter().all(|&(c, _)| c != 0), "{sizes:?}");
}

/// [`book_of_pages`] with `meta` in the OPF's metadata and, if given, a PNG `cover.png` that
/// the metadata names as the cover. A page's content starting `<body` is its whole `<body>`;
/// one starting `<head` is its head and body.
fn book_with(
    path: &Path,
    files: &[(&str, &str)],
    points: &[(&str, &str)],
    meta: &str,
    cover: Option<&[u8]>,
) {
    let mut items =
        String::from(r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#);
    let mut meta = meta.to_owned();
    if cover.is_some() {
        items += r#"<item id="cov" href="cover.png" media-type="image/png"/>"#;
        meta += r#"<meta name="cover" content="cov"/>"#;
    }
    let mut spine = String::new();
    for (i, (name, _)) in files.iter().enumerate() {
        items += &format!(r#"<item id="f{i}" href="{name}" media-type="application/xhtml+xml"/>"#);
        spine += &format!(r#"<itemref idref="f{i}"/>"#);
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language>{meta}</metadata><manifest>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#
    );
    let nav: String = (points.iter().enumerate())
        .map(|(n, (label, src))| {
            format!(
                r#"<navPoint id="p{n}" playOrder="{n}"><navLabel><text>{label}</text></navLabel><content src="{src}"/></navPoint>"#
            )
        })
        .collect();
    let ncx = format!(
        r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="x"/></head><docTitle><text>T</text></docTitle><navMap>{nav}</navMap></ncx>"#
    );
    let pages: Vec<(String, String)> = (files.iter())
        .map(|(name, body)| {
            let body = if body.starts_with("<body") {
                format!("<head><title>T</title></head>{body}")
            } else if body.starts_with("<head") {
                (*body).to_owned()
            } else {
                format!("<head><title>T</title></head><body>{body}</body>")
            };
            let page = format!(r#"<html xmlns="http://www.w3.org/1999/xhtml">{body}</html>"#);
            ((*name).to_owned(), page)
        })
        .collect();
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
        ("content.opf", opf.as_bytes(), opf.len() as u64),
        ("toc.ncx", ncx.as_bytes(), ncx.len() as u64),
    ];
    for (name, page) in &pages {
        entries.push((name, page.as_bytes(), page.len() as u64));
    }
    if let Some(png) = cover {
        entries.push(("cover.png", png, png.len() as u64));
    }
    std::fs::write(path, fixtures::stored_zip(&entries)).unwrap();
}

/// A table whose first block goes with its page (a "Contents" page, which the title-page step
/// rebuilds from the entries) is not counted, as kfxgen counts only tables still in a chapter;
/// the block of another file with the same place in its file does not stand in for it.
#[test]
fn only_tables_still_in_a_chapter_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let files = [
        (
            "c.xhtml",
            r#"<h1>Contents</h1><table><tr><td><a href="a.xhtml">One</a></td></tr></table>"#,
        ),
        ("a.xhtml", "<h1>One</h1><p>Text.</p><p>More.</p>"),
    ];
    book_of_pages(
        &path,
        &files,
        &[("Contents", "c.xhtml"), ("One", "a.xhtml")],
    );
    let opts = ConvertOptions {
        disable_native_tables: true,
        ..ConvertOptions::default()
    };
    let got = convert(&path, &opts).unwrap();
    assert_eq!(got.warnings, Vec::<String>::new());
}

/// The page's file name is not copied once for each table written as rows (kfxgen's tuples
/// share one string): 2,000 tables in a file named by 20,000 characters cost about what they
/// cost in a file of a short name, where a copy each would add 40 MB.
#[test]
fn tables_written_as_rows_do_not_copy_their_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let body = "<table><tr><td>a</td></tr></table><p>x</p>".repeat(2_000);
    let opts = ConvertOptions {
        disable_native_tables: true,
        ..ConvertOptions::default()
    };
    let cost = |name: &str| {
        let path = dir.path().join(format!("{}.epub", name.len()));
        book_of_pages(&path, &[(name, &body)], &[("One", name)]);
        let (got, bytes) = allocated_by(|| convert(&path, &opts).unwrap());
        assert!(
            got.warnings
                .iter()
                .any(|w| w.starts_with("  2000 tables in 1 file"))
        );
        bytes
    };
    let short = cost("a.xhtml");
    let long = cost(&format!("{}.xhtml", "a".repeat(20_000)));
    assert!(
        long.saturating_sub(short) < 20_000_000,
        "{short} bytes, {long} with the long name"
    );
}

/// A PNG of `w` × `h` grey pixels.
pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
    let img =
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([90, 90, 90])));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn chapters_of(got: &Converted) -> &[PyValue] {
    got.model
        .args
        .get("chapters")
        .and_then(PyValue::as_list)
        .unwrap()
}

/// The cover found with the pictures reaches chapter assembly: a page showing only the cover
/// picture makes no chapter of its own (kfxgen's `_page_shows_something` with the cover's
/// href). Here no contents entry lands, so each other file is a chapter ("Section N").
#[test]
fn a_page_of_the_cover_alone_makes_no_chapter() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let files = [
        ("cover.xhtml", r#"<p><img src="cover.png" alt=""/></p>"#),
        ("a.xhtml", "<p>Text.</p>"),
    ];
    let cover = png(40, 60);
    book_with(
        &path,
        &files,
        &[("Gone", "missing.xhtml")],
        "",
        Some(&cover),
    );
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let titles: Vec<&str> = (chapters_of(&got).iter())
        .map(|c| c.get("title").and_then(PyValue::as_str).unwrap())
        .collect();
    assert_eq!(titles, ["Section 2"]);
    assert!(
        got.model
            .args
            .get("cover_image")
            .unwrap()
            .as_bytes()
            .is_some()
    );
}

/// A chapter running from a horizontal page onto a vertical one (no entry names the vertical
/// page, so it joins the chapter before) is cut where the writing mode changes, the second part
/// left out of the contents with no title printed (`_split_by_writing_mode`).
#[test]
fn a_chapter_joining_a_vertical_page_is_cut_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let files = [
        ("a.xhtml", "<h1>One</h1><p>Text.</p>"),
        (
            "b.xhtml",
            r#"<body style="writing-mode: vertical-rl"><p>Down.</p></body>"#,
        ),
        ("c.xhtml", "<h1>Two</h1><p>More.</p>"),
    ];
    book_of_pages(&path, &files, &[("One", "a.xhtml"), ("Two", "c.xhtml")]);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let chapters = chapters_of(&got);
    let texts: Vec<&str> = (chapters.iter())
        .map(|c| c.get("text").and_then(PyValue::as_str).unwrap())
        .collect();
    assert_eq!(texts, ["One\n\nText.", "Down.", "Two\n\nMore."]);
    assert_eq!(
        chapters[1].get("_omit_from_toc"),
        Some(&PyValue::Bool(true))
    );
    assert_eq!(
        chapters[1].get("_omit_title_heading"),
        Some(&PyValue::Bool(true))
    );
}

/// A book whose contents listing must be printed is read twice (`listing_rerun`'s shape). The
/// ruby's serial number runs on from the first pass, as kfxgen's counter does, so the one ruby
/// of the book is numbered 1 in the model; and the warning about the entry that snaps is said
/// once, the second pass's, not also the first's.
#[test]
fn the_second_pass_numbers_on_and_warns_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let files = [
        (
            "opening.xhtml",
            r#"<h1>Listing Rerun</h1><p>By Fixture Author</p><div class="toc"><p><a href="c1.xhtml">Chapter One</a></p><p><a href="c2.xhtml">Chapter Two</a></p></div>"#,
        ),
        (
            "c1.xhtml",
            "<h1>Chapter One</h1><p><ruby>漢<rt>かん</rt></ruby> first.</p>",
        ),
        ("c2.xhtml", "<h1>Chapter Two</h1><p>The second chapter.</p>"),
    ];
    let points = [
        ("Opening", "opening.xhtml"),
        ("Chapter One", "c1.xhtml"),
        ("Gone", "c1.xhtml#nowhere"),
        ("Chapter Two", "c2.xhtml"),
    ];
    book_of_pages(&path, &files, &points);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    // The listing is printed: the second pass made the model.
    let opening = chapters_of(&got)[0]
        .get("text")
        .and_then(PyValue::as_str)
        .unwrap();
    assert!(opening.contains("Chapter One"), "{opening:?}");
    let model = format!("{:?}", got.model.args);
    assert!(
        model.contains(r#"Tuple([Int(1), Str("かん")])"#),
        "the ruby is not numbered 1"
    );
    let snaps = (got.warnings.iter())
        .filter(|w| w.contains("TOC anchor #nowhere"))
        .count();
    assert_eq!(snaps, 1, "{:?}", got.warnings);
}

/// A book whose one file has no name: the OPF at an empty path (`full-path=""`) lists itself
/// as its document (`href=""`). kfxgen moves the keys of the ids ending a file to the next
/// block only for a file with an href (`if end_ids and href`); with none, no key is made of
/// the ids `f0` and `tail` ending it.
#[test]
fn ids_ending_a_file_of_no_name_make_no_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="f0" href="" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="f0" id="tail"/></spine></package>"#;
    let entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", container, container.len() as u64),
        ("", opf.as_bytes(), opf.len() as u64),
    ];
    std::fs::write(&path, fixtures::stored_zip(&entries)).unwrap();
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let blocks = chapters_of(&got)[0]
        .get("blocks")
        .and_then(PyValue::as_list)
        .unwrap();
    let last = blocks.last().unwrap();
    assert_eq!(last.get("text").and_then(PyValue::as_str), Some("en"));
    assert_eq!(last.get("anchor_keys"), Some(&PyValue::List(Vec::new())));
}

/// An EPUB 2 book at `path` of the pages `files` and an NCX of `points`, each given owned.
fn book_of(path: &Path, files: &[(String, String)], points: &[(String, String)]) {
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let points: Vec<(&str, &str)> = (points.iter())
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    book_of_pages(path, &files, &points);
}

/// The message of the refusal `convert` gives the book at `path`; it panics on a book that
/// converts.
fn refusal(path: &Path) -> String {
    match convert(path, &ConvertOptions::default()) {
        Ok(_) => panic!("{} converted", path.display()),
        Err(e) => e.to_string(),
    }
}

/// A book of `files` pages, each a link to an id of 32,000 letters round 240 words in italics:
/// each word's run copies the link's target, charged to its file's text budget, every file
/// well under its own.
fn book_of_long_links(path: &Path, files: usize) {
    let target = format!("c.xhtml#{}", "A".repeat(32_000));
    let body = format!(
        r#"<p><a href="{target}">{}</a></p>"#,
        "<i>w</i> ".repeat(240)
    );
    let files: Vec<(String, String)> = (0..files)
        .map(|i| (format!("f{i}.xhtml"), body.clone()))
        .collect();
    book_of(path, &files, &[("One".into(), "f0.xhtml".into())]);
}

/// The text budgets of a pass count together (`MAX_BOOK_TEXT_BUDGET`): a book whose files each
/// copy a long link target into every word is refused once they have copied 128 MB together,
/// before every file has made its copies; a book of fewer such files converts.
#[test]
fn files_that_together_copy_too_much_text_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("few.epub");
    book_of_long_links(&path, 5);
    convert(&path, &ConvertOptions::default()).unwrap();
    let path = dir.path().join("many.epub");
    book_of_long_links(&path, 20);
    assert_eq!(
        refusal(&path),
        "converting this book copies or reads more than 128000000 bytes of its text and styles"
    );
}

/// One page and an NCX of an entry naming it, an entry `R` naming an id of `len` letters no
/// block has (it snaps to the page's last block), and `twins` entries each naming another
/// missing id, which snaps to the same block: each is `R`'s twin, and its contents entry a
/// copy of `R`'s key.
fn book_of_twins(path: &Path, len: usize, twins: usize) {
    let files = [("a.xhtml".to_owned(), "<h1>H</h1><p>one</p>".to_owned())];
    let mut points = vec![
        ("Head".to_owned(), "a.xhtml".to_owned()),
        ("R".to_owned(), format!("a.xhtml#{}", "z".repeat(len))),
    ];
    points.extend((0..twins).map(|n| ("E".to_owned(), format!("a.xhtml#q{n}"))));
    book_of(path, &files, &points);
}

/// The refusal of a book whose contents repeat more than `MAX_CONTENT_FILE_BYTES`.
fn contents_repeat_too_much() -> String {
    format!("the contents repeat more than {MAX_CONTENT_FILE_BYTES} bytes of titles and keys")
}

/// Contents entries on one block copy the first one's key, which kfxgen shares: as many copies
/// of a key of 100,008 bytes as are under `MAX_CONTENT_FILE_BYTES` convert (167), one more is
/// refused.
#[test]
fn entries_on_one_block_repeat_its_key_up_to_a_limit() {
    let copies = usize::try_from(MAX_CONTENT_FILE_BYTES / 100_008).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("under.epub");
    book_of_twins(&path, 100_000, copies);
    convert(&path, &ConvertOptions::default()).unwrap();
    let path = dir.path().join("over.epub");
    book_of_twins(&path, 100_000, copies + 1);
    assert_eq!(refusal(&path), contents_repeat_too_much());
}

/// `files` pages, alternately horizontal and vertical, and an NCX naming the first, titled with
/// `title` letters, and the last: the first chapter spans the others and is cut at each change
/// of writing mode, each part after the first a copy of its title.
fn book_of_turns(path: &Path, title: usize, files: usize) {
    let files: Vec<(String, String)> = (0..files)
        .map(|i| {
            let body = if i % 2 == 1 {
                r#"<body style="writing-mode: vertical-rl"><p>Down.</p></body>"#
            } else {
                "<p>Across.</p>"
            };
            (format!("f{i}.xhtml"), body.to_owned())
        })
        .collect();
    let last = files.last().unwrap().0.clone();
    let points = [
        ("A".repeat(title), "f0.xhtml".to_owned()),
        ("End".to_owned(), last),
    ];
    book_of(path, &files, &points);
}

/// A chapter cut at every change of writing mode copies its title into each part, which
/// kfxgen's parts share: as many copies of a title of 1,000,000 bytes as are under
/// `MAX_CONTENT_FILE_BYTES` convert (16, in 18 pages), one more is refused.
#[test]
fn a_chapter_cut_many_times_repeats_its_title_up_to_a_limit() {
    let copies = usize::try_from(MAX_CONTENT_FILE_BYTES / 1_000_000).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("under.epub");
    book_of_turns(&path, 1_000_000, copies + 2);
    convert(&path, &ConvertOptions::default()).unwrap();
    let path = dir.path().join("over.epub");
    book_of_turns(&path, 1_000_000, copies + 3);
    assert_eq!(refusal(&path), contents_repeat_too_much());
}

/// A page with a contents listing of 5,000 ids and `entries` contents entries titled
/// "Copyright" (a page kfxgen always starts), naming the listing's first id and the page by
/// turns: each entry naming the page makes a page of no blocks that keeps the listing's keys.
fn book_of_kept_listings(path: &Path, entries: usize) {
    let ids: String = (0..5_000).map(|n| format!(r#"<a id="i{n}"/>"#)).collect();
    let files = [(
        "a.xhtml".to_owned(),
        format!(r#"<p>Text</p><div class="toc">{ids}</div>"#),
    )];
    let points: Vec<(String, String)> = (0..entries)
        .map(|n| {
            let src = if n % 2 == 0 { "a.xhtml#i0" } else { "a.xhtml" };
            ("Copyright".to_owned(), src.to_owned())
        })
        .collect();
    book_of(path, &files, &points);
}

/// Each page of no blocks that keeps a dropped listing makes its keys anew (kfxgen's share one
/// list); they are counted, each key its bytes and 48 more, and refused past
/// `MAX_CONTENT_FILE_BYTES`. A page here counts 303,890 bytes (5,000 keys of `a.xhtml#`, 56
/// bytes each, and the ids' 23,890): twice as many entries as there are such pages under the
/// limit (55) convert, two more are refused.
#[test]
fn pages_keeping_a_listing_repeat_its_keys_up_to_a_limit() {
    let pages = usize::try_from(MAX_CONTENT_FILE_BYTES / 303_890).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("under.epub");
    book_of_kept_listings(&path, 2 * pages);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let kept = (chapters_of(&got).iter())
        .filter(|c| c.get("_listing_keys").is_some())
        .count();
    assert!(kept + 10 > pages, "{kept} pages keep the listing");
    let path = dir.path().join("over.epub");
    book_of_kept_listings(&path, 2 * pages + 2);
    assert_eq!(refusal(&path), contents_repeat_too_much());
}

/// A book of `files` pages of `paragraphs` paragraphs each (`text(i)` the text of the `i`th),
/// a contents entry naming each page; `convert`'s peak memory, and its time printed.
fn convert_cost(what: &str, files: usize, paragraphs: usize, text: fn(usize) -> String) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let body: String = (0..paragraphs)
        .map(|i| format!("<p>{}</p>", text(i)))
        .collect();
    let files: Vec<(String, String)> = (0..files)
        .map(|i| (format!("f{i}.xhtml"), body.clone()))
        .collect();
    let points: Vec<(String, String)> = (0..files.len())
        .map(|i| (format!("Chapter {i}"), format!("f{i}.xhtml")))
        .collect();
    book_of(&path, &files, &points);
    drop((files, body));
    let start = std::time::Instant::now();
    let (got, peak) = peak_by(|| convert(&path, &ConvertOptions::default()).map(drop));
    eprintln!(
        "{what}: {} MB peak, {:?}",
        peak / 1_000_000,
        start.elapsed()
    );
    got.unwrap();
    peak
}

/// The model is built by moving each chapter's values, not copying them, and the book read is
/// let go first: 8 files of 18,000 paragraphs peak under 450 MB through `convert` (370 MB
/// measured; 8 files of 20,000, before the block limit was 150,000, peaked at 408 MB, and at
/// 699 MB when the chapters were copied). Release build: `cargo test --release -p
/// deckle-kfxgen --test it -- --ignored --exact
/// convert_book::a_book_of_144000_paragraphs_peaks_under_450_mb`.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_book_of_144000_paragraphs_peaks_under_450_mb() {
    let text = |i| format!("Paragraph {i} of the keeper's long night at the lamp.");
    let peak = convert_cost("8 files of 18,000 paragraphs", 8, 18_000, text);
    assert!(peak < 450_000_000, "{} MB", peak / 1_000_000);
}

/// The peak memory and time of a book just under `MAX_BOOK_BLOCKS`: one-word paragraphs in 4
/// files, 1,000 fewer than the limit, printed. Release build, as above, with
/// `convert_book::a_book_just_under_the_block_limit_cost`.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_book_just_under_the_block_limit_cost() {
    let word = |_| "w".to_owned();
    let per_file = (deckle_limits::MAX_BOOK_BLOCKS - 1_000) / 4;
    convert_cost(
        "one-word paragraphs just under the limit, in 4 files",
        4,
        per_file,
        word,
    );
}

/// A book of `paragraphs` paragraphs of 1,000 words in italics, each word a run.
fn book_of_italics(path: &Path, paragraphs: usize) {
    let paragraph = format!("<p>{}</p>", "<i>w</i> ".repeat(1_000));
    let files: Vec<(String, String)> = (0..paragraphs.div_ceil(50))
        .map(|f| {
            let n = 50.min(paragraphs - f * 50);
            (format!("f{f}.xhtml"), paragraph.repeat(n))
        })
        .collect();
    book_of(path, &files, &[]);
}

/// Runs count together across a book's files: as many words in italics as `MAX_BOOK_RUNS`
/// convert, one paragraph more is refused. Release build: `cargo test --release -p deckle-kfxgen --test it
/// -- --ignored --exact convert_book::runs_past_the_book_limit_are_refused`.
#[test]
#[ignore = "the run limit: seconds in a release build, longer in a debug one"]
fn runs_past_the_book_limit_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let paragraphs = deckle_limits::MAX_BOOK_RUNS / 1_000;
    let path = dir.path().join("at.epub");
    book_of_italics(&path, paragraphs);
    convert(&path, &ConvertOptions::default()).unwrap();
    let path = dir.path().join("over.epub");
    book_of_italics(&path, paragraphs + 1);
    assert_eq!(refusal(&path), TOO_MANY_RUNS);
}

/// A warning made from what the book names is kept on one line, without bidi controls: an NCX
/// entry naming a missing anchor of a line separator and two bidi controls.
#[test]
fn a_warning_holds_no_bidi_control_or_line_separator() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let files = [("a.xhtml".to_owned(), "<p>Text.</p>".to_owned())];
    let points = [
        ("A".to_owned(), "a.xhtml".to_owned()),
        (
            "B".to_owned(),
            "a.xhtml#m\u{202e}\u{2067}\u{2028}x".to_owned(),
        ),
    ];
    book_of(&path, &files, &points);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let anchor = (got.warnings.iter())
        .find(|w| w.contains("TOC anchor"))
        .unwrap_or_else(|| panic!("{:?}", got.warnings));
    assert!(
        !anchor.contains(['\u{202e}', '\u{2067}', '\u{2028}', '\n']),
        "{anchor:?}"
    );
}

/// The refusal of a book past `MAX_BOOK_RUNS`.
const TOO_MANY_RUNS: &str =
    "this book has more styled parts and notes than the built-in converter takes";

/// A book of `notes` note markers, 50,000 to a page, each naming a note of its own in a
/// footnote aside.
fn book_of_note_markers(path: &Path, notes: usize) {
    const OPS: &str = r#"xmlns:epub="http://www.idpf.org/2007/ops""#;
    let files: Vec<(String, String)> = (0..notes.div_ceil(50_000))
        .map(|f| {
            let n = 50_000.min(notes - f * 50_000);
            let markers: String = (0..n)
                .map(|i| format!(r##" w <a epub:type="noteref" href="#n{i}">{i}</a>"##))
                .collect();
            let notes: String = (0..n)
                .map(|i| format!(r#"<span id="n{i}">N</span>"#))
                .collect();
            let body = format!(
                r#"<p {OPS}>{markers}</p><aside {OPS} epub:type="footnote"><p>{notes}</p></aside>"#
            );
            (format!("f{f}.xhtml"), body)
        })
        .collect();
    book_of(path, &files, &[]);
}

/// Note markers count `NOTE_MARKER_RUNS` each and their notes' places `LINK_TARGET_RUNS`: as
/// many as the run limit holds convert, one more is refused. Release build, as above, with
/// `convert_book::note_markers_past_the_book_limit_are_refused`.
#[test]
#[ignore = "the run limit: seconds in a release build, longer in a debug one"]
fn note_markers_past_the_book_limit_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let notes = deckle_limits::MAX_BOOK_RUNS
        / (deckle_limits::NOTE_MARKER_RUNS + deckle_limits::LINK_TARGET_RUNS);
    let path = dir.path().join("at.epub");
    book_of_note_markers(&path, notes);
    convert(&path, &ConvertOptions::default()).unwrap();
    let path = dir.path().join("over.epub");
    book_of_note_markers(&path, notes + 1);
    assert_eq!(refusal(&path), TOO_MANY_RUNS);
}

/// One paragraph of runs each in a language of its own, so each its own style, one more than
/// `MAX_BOOK_STYLES`: refused while the paragraph is made, not after it.
#[test]
fn one_paragraph_of_too_many_styles_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let runs: String = (0..=deckle_limits::MAX_BOOK_STYLES)
        .map(|i| format!(r#"<span lang="x-a{i}">w</span>"#))
        .collect();
    book_of(
        &path,
        &[("a.xhtml".to_owned(), format!("<p>{runs}</p>"))],
        &[],
    );
    match deckle_kfxgen::epub_to_kfx(&path, &ConvertOptions::default()) {
        Err(f) => assert_eq!(
            f.refusal,
            deckle_kfxgen::Refusal::TooLarge {
                what: format!(
                    "this book has more than {} different styles of text and paragraphs",
                    deckle_limits::MAX_BOOK_STYLES
                )
            }
        ),
        Ok(_) => panic!("converted"),
    }
}
