// SPDX-License-Identifier: GPL-3.0-only
//! `read_book` (phase 2 plan Task 11): the whole of phase 2 behind one call, against every
//! cascade fixture's dump at four levels (book view, element tree, declared styles, computed
//! values).

use deckle_kfx::fixtures;
use deckle_kfxgen::book::{Error, manifest_bytes, read_book};
use deckle_kfxgen::css::DEFAULT_PROFILE;
use deckle_limits::MAX_BOOK_CASCADE_DECLS;

use crate::support::{BOOKS, Dump, Tally, allowed, check_book, check_tools};

fn source(name: &str) -> std::path::PathBuf {
    fixtures::kfxgen(&format!("sources/{name}.epub"))
}

#[test]
fn read_book_matches_every_dump() {
    check_tools(&fixtures::kfxgen("cascade")).unwrap();
    let mut tally = Tally::default();
    let mut most_units = 0;
    for name in BOOKS {
        let book = read_book(&source(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        most_units = most_units.max(book.style_units);
        check_book(&book, &Dump::fixture(name), &mut tally);
    }
    tally.assert_clean(&allowed());
    assert_eq!(tally.books.len(), 26);
    assert_eq!(
        (tally.files, tally.rules, tally.font_faces),
        (100, 712, 3),
        "files, book rules, @font-face rules"
    );
    assert!(tally.marks >= 3, "{} marks", tally.marks);
    assert!(tally.elements > 1_000, "{} elements", tally.elements);
    assert!(tally.values > 30_000, "{} values", tally.values);
    // The book-wide limit stays far above what the fixture books use.
    eprintln!("the most units a fixture book used: {most_units}");
    assert!(most_units * 10 <= MAX_BOOK_CASCADE_DECLS, "{most_units}");
}

#[test]
fn read_book_twice_is_identical() {
    for name in BOOKS {
        let first = format!("{:?}", read_book(&source(name)).unwrap());
        let second = format!("{:?}", read_book(&source(name)).unwrap());
        assert!(first == second, "{name}: two reads differ");
    }
}

#[test]
fn dump_from_another_calibre_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let tools = std::fs::read_to_string(fixtures::kfxgen("cascade/TOOLS")).unwrap();
    std::fs::write(dir.path().join("TOOLS"), &tools).unwrap();
    check_tools(dir.path()).unwrap();

    let other = tools.replace("(calibre 9.21.0)", "(calibre 9.20.0)");
    assert_ne!(other, tools);
    std::fs::write(dir.path().join("TOOLS"), other).unwrap();
    let err = check_tools(dir.path()).unwrap_err();
    assert!(err.contains("9.21.0"), "{err}");

    let local_time = tools.replace("TZ: UTC\n", "");
    assert_ne!(local_time, tools);
    std::fs::write(dir.path().join("TOOLS"), local_time).unwrap();
    assert!(check_tools(dir.path()).unwrap_err().contains("UTC"));

    std::fs::remove_file(dir.path().join("TOOLS")).unwrap();
    assert!(check_tools(dir.path()).is_err());
}

#[test]
fn styles_of_a_file_answer_as_calibre() {
    let book = read_book(&source("css_quirks")).unwrap();
    let f = book
        .files
        .iter()
        .find(|f| f.href == "OEBPS/values.xhtml")
        .unwrap();
    let styles = f.styles(&DEFAULT_PROFILE);
    let body = crate::support::find(&f.dom, &[1]).unwrap();
    // `stylize_spine` gives <body> kfxgen's 5pt side margins.
    assert_eq!(styles.get(body, "margin-left"), Some("5pt"));
    // A property Calibre has no default for is the book error kfxgen's KeyError becomes.
    let err: Error = styles
        .inherited(body, "no-such-property")
        .unwrap_err()
        .into();
    assert!(
        matches!(&err, Error::NoDefault { prop } if prop == "no-such-property"),
        "{err:?}"
    );
}

#[test]
fn font_faces_are_every_files_in_spine_order() {
    let book = read_book(&source("css_quirks")).unwrap();
    let families: Vec<&str> = book
        .font_face
        .iter()
        .map(|f| {
            f.iter()
                .find(|(k, _)| k == "font-family")
                .map(|(_, d)| d.value.as_str())
                .unwrap()
        })
        .collect();
    assert_eq!(families, ["\"Two\"", "\"Quirk\""]);
}

#[test]
fn manifest_bytes_reads_a_file_of_the_book() {
    let path = source("css_quirks");
    let png = manifest_bytes(&path, "OEBPS/pic.png").unwrap();
    assert_eq!(&png[..4], b"\x89PNG");
    assert!(matches!(
        manifest_bytes(&path, "OEBPS/none.png"),
        Err(Error::Zip(_))
    ));
}

#[test]
fn a_file_that_is_not_an_epub_is_an_error() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), b"not a zip").unwrap();
    assert!(matches!(read_book(file.path()), Err(Error::Zip(_))));
    assert!(matches!(
        read_book(std::path::Path::new("/no/such/book.epub")),
        Err(Error::Io(_))
    ));
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// The stored zip of an EPUB with `opf` at `content.opf` and `files`.
pub(crate) fn zip_of(opf: &[u8], files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
        ("content.opf", opf, opf.len() as u64),
    ];
    entries.extend(files.iter().map(|&(n, d)| (n, d, d.len() as u64)));
    fixtures::stored_zip(&entries)
}

/// [`zip_of`] written to a temp file.
fn epub_of(opf: &[u8], files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), zip_of(opf, files)).unwrap();
    file
}

/// An OPF whose spine is `c.xhtml`, with `items` in its manifest too.
fn opf_with(items: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>{items}</manifest><spine><itemref idref="c"/></spine></package>"#
    )
}

/// A page whose `<head>` holds `head`.
fn page_with(head: &str) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{head}</head><body><p>Hi.</p></body></html>"#
    )
}

/// The selectors of the book's own first-pass rules in its first file.
fn book_selectors(book: &deckle_kfxgen::book::Book) -> Vec<String> {
    book.files[0]
        .first_pass_rules
        .iter()
        .filter(|r| r.origin == deckle_kfxgen::css::Origin::Book)
        .map(|r| r.selector.clone())
        .collect()
}

#[test]
fn an_opf_that_is_not_utf8_names_the_file() {
    let opf = "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" \
               version=\"2.0\"><metadata><dc:title xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
               Caf\u{e9}</dc:title></metadata><manifest/><spine/></package>";
    // Latin-1: é as one byte, which is not UTF-8.
    let latin1: Vec<u8> = opf.chars().map(|c| c as u8).collect();
    let file = epub_of(&latin1, &[]);
    match read_book(file.path()) {
        Err(Error::Encoding { file }) => assert_eq!(file, "content.opf"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// An OPF whose bytes fail the zip's checksum is a read error, not "not UTF-8".
#[test]
fn a_corrupt_opf_is_not_called_an_encoding_error() {
    let opf = opf_with("");
    let mut zip = zip_of(opf.as_bytes(), &[("c.xhtml", page_with("").as_bytes())]);
    // Stored, so the OPF's bytes are in the zip as written: change one, keeping it UTF-8.
    let at = zip
        .windows(opf.len())
        .position(|w| w == opf.as_bytes())
        .unwrap()
        + opf.find("<dc:title>T").unwrap()
        + "<dc:title>".len();
    zip[at] = b'U';
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), zip).unwrap();
    match read_book(file.path()) {
        Err(Error::Io(_)) => {}
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// Calibre's manifest lower-cases a media type and guesses an empty one from the extension
/// (`reader.py` `_manifest_from_opf`, as `epub::oeb_view` ports it); a file's links reach every
/// item it then holds as a stylesheet (`base.py` `OEB_STYLES`).
#[test]
fn stylesheets_are_the_items_calibres_manifest_holds_as_css() {
    let opf = opf_with(
        r#"<item id="a" href="a.css" media-type="TEXT/CSS"/><item id="b" href="b.css" media-type=""/><item id="o" href="o.css" media-type="text/x-oeb1-css"/><item id="x" href="x.css" media-type="text/plain"/>"#,
    );
    let page = page_with(
        r#"<link rel="stylesheet" href="a.css"/><link rel="stylesheet" href="b.css"/><link rel="stylesheet" href="o.css"/><link rel="stylesheet" href="x.css"/>"#,
    );
    let file = epub_of(
        opf.as_bytes(),
        &[
            ("c.xhtml", page.as_bytes()),
            ("a.css", b"p.a { color: red }"),
            ("b.css", b"p.b { color: green }"),
            ("o.css", b"p.o { color: blue }"),
            ("x.css", b"p.x { color: gray }"),
        ],
    );
    let book = read_book(file.path()).unwrap();
    assert_eq!(book_selectors(&book), ["p.a", "p.b", "p.o"]);
}

/// `stylizer.py` `Stylizer.__init__`: a `<style>`'s `type` is one of `OEB_STYLES` as written,
/// a `<link>`'s lower-cased.
#[test]
fn style_and_link_types_are_calibres() {
    let opf = opf_with(
        r#"<item id="a" href="a.css" media-type="text/css"/><item id="b" href="b.css" media-type="text/css"/>"#,
    );
    let page = page_with(
        r#"<style type="text/x-oeb1-css">p.s1 { color: red }</style><style type="TEXT/CSS">p.s2 { color: red }</style><style type="text/plain">p.s3 { color: red }</style><link rel="stylesheet" type="TEXT/X-OEB-CSS" href="a.css"/><link rel="stylesheet" type="text/plain" href="b.css"/>"#,
    );
    let file = epub_of(
        opf.as_bytes(),
        &[
            ("c.xhtml", page.as_bytes()),
            ("a.css", b"p.l1 { color: red }"),
            ("b.css", b"p.l2 { color: red }"),
        ],
    );
    let book = read_book(file.path()).unwrap();
    assert_eq!(book_selectors(&book), ["p.s1", "p.l1"]);
}

/// A stylesheet that is not UTF-8 is decoded as Calibre decodes it (`OEBBook.decode`), not
/// skipped.
#[test]
fn a_latin1_stylesheet_is_read() {
    let opf = opf_with(r#"<item id="a" href="a.css" media-type="text/css"/>"#);
    let page = page_with(r#"<link rel="stylesheet" href="a.css"/>"#);
    let css: Vec<u8> = "p.caf\u{e9} { color: red }"
        .chars()
        .map(|c| c as u8)
        .collect();
    assert!(std::str::from_utf8(&css).is_err());
    let file = epub_of(
        opf.as_bytes(),
        &[("c.xhtml", page.as_bytes()), ("a.css", &css)],
    );
    let book = read_book(file.path()).unwrap();
    assert_eq!(book_selectors(&book), ["p.caf\u{e9}"]);
}

/// The limits on a file's CSS hold for all of its stylesheets together: one large sheet
/// linked many times is refused once the file's links pass them, before the rest is read.
#[test]
fn many_links_to_a_large_sheet_are_too_large() {
    // One rule that matches nothing, 100,000 declarations: under MAX_STYLE_DECLS alone, past
    // it twice.
    let mut css = String::from("x-none {");
    for i in 0..100_000 {
        css.push_str(&format!("a{i}: 1;"));
    }
    css.push('}');
    let opf = opf_with(r#"<item id="a" href="a.css" media-type="text/css"/>"#);
    let page = page_with(&r#"<link rel="stylesheet" href="a.css"/>"#.repeat(30));
    let file = epub_of(
        opf.as_bytes(),
        &[("c.xhtml", page.as_bytes()), ("a.css", css.as_bytes())],
    );
    let start = std::time::Instant::now();
    let got = read_book(file.path());
    let took = start.elapsed();
    match got {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("c.xhtml: "), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(took < crate::support::COST_LIMIT, "took {took:?}");
}

/// A spine file past a limit stops the book with the file named, never a panic.
#[test]
fn a_file_past_a_limit_is_too_large_and_named() {
    let opf = opf_with("");
    // Not well-formed, so read as HTML, and nested past `MAX_DEPTH`.
    let page = format!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title></head><body>{}</body></html>",
        "<div>".repeat(deckle_limits::MAX_DEPTH * 2)
    );
    let file = epub_of(opf.as_bytes(), &[("c.xhtml", page.as_bytes())]);
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("c.xhtml: "), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// A page of `n` empty elements.
fn elements_page(n: usize) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{}</body></html>"#,
        "<a/>".repeat(n)
    )
}

/// A file of more nodes than `MAX_DOM_NODES` is refused while it is parsed, the file named.
#[test]
fn a_file_of_too_many_elements_is_too_large() {
    let page = elements_page(deckle_limits::MAX_DOM_NODES + 1);
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let start = std::time::Instant::now();
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("c.xhtml: "), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
}

/// Files each under `MAX_DOM_NODES` that together pass `MAX_BOOK_DOM_NODES` are refused.
#[test]
fn a_book_of_too_many_elements_is_too_large() {
    let per_file = deckle_limits::MAX_DOM_NODES * 9 / 10;
    let files = deckle_limits::MAX_BOOK_DOM_NODES / per_file + 1;
    let opf = opf_of_files(files, "");
    let page = elements_page(per_file);
    let names: Vec<String> = (0..files).map(|i| format!("f{i}.xhtml")).collect();
    let small = page_with("");
    let mut entries: Vec<(&str, &[u8])> = vec![("c.xhtml", small.as_bytes())];
    entries.extend(names.iter().map(|n| (n.as_str(), page.as_bytes())));
    let file = epub_of(opf.as_bytes(), &entries);
    let start = std::time::Instant::now();
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => assert!(what.contains("book"), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
}

/// An OPF whose spine is `c.xhtml` then `f0.xhtml` … `f{n-1}.xhtml`, with `items` too.
fn opf_of_files(n: usize, items: &str) -> String {
    let files: String = (0..n)
        .map(|i| {
            format!(r#"<item id="f{i}" href="f{i}.xhtml" media-type="application/xhtml+xml"/>"#)
        })
        .collect();
    let spine: String = (0..n)
        .map(|i| format!(r#"<itemref idref="f{i}"/>"#))
        .collect();
    opf_with(&format!("{files}{items}")).replace(
        r#"<itemref idref="c"/>"#,
        &format!(r#"<itemref idref="c"/>{spine}"#),
    )
}

/// Every file's first-pass rules are kept until the book is done: they count against the
/// book's limit, so files each linking a large sheet that matches nothing are refused.
#[test]
fn first_pass_rules_count_against_the_book_limit() {
    // One rule of 120,000 declarations: under the file's limits, a 25th of the book's.
    let mut css = String::from("x-none {");
    for i in 0..120_000 {
        css.push_str(&format!("a{i}:1;"));
    }
    css.push('}');
    let files = MAX_BOOK_CASCADE_DECLS / 120_000 + 1;
    let opf = opf_of_files(
        files,
        r#"<item id="a" href="a.css" media-type="text/css"/>"#,
    );
    let page = page_with(r#"<link rel="stylesheet" href="a.css"/>"#);
    let names: Vec<String> = (0..files).map(|i| format!("f{i}.xhtml")).collect();
    let mut entries: Vec<(&str, &[u8])> =
        vec![("c.xhtml", page.as_bytes()), ("a.css", css.as_bytes())];
    entries.extend(names.iter().map(|n| (n.as_str(), page.as_bytes())));
    let file = epub_of(opf.as_bytes(), &entries);
    let start = std::time::Instant::now();
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => {
            assert!(what.starts_with("the CSS of this book "), "{what}")
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
}

/// A class's name is written into the `class` attribute of every element that has it: each
/// copy counts against the file's limit, so one long name on many elements is refused.
#[test]
fn a_long_class_name_on_many_elements_is_too_large() {
    let name = "k".repeat(100 * 1024);
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p class="{name}">x</p>{}</body></html>"#,
        "<p>x</p>".repeat(2_000)
    );
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let start = std::time::Instant::now();
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("c.xhtml: "), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
}

/// Read as HTML, each repeated `<html>` start tag adds its attributes to the root: the
/// attributes already there that each is compared with count against the file's budget, so
/// many such tags stop instead of taking time that grows with their square.
#[test]
fn many_html_start_tags_stop() {
    let tags: String = (0..30_000).map(|i| format!("<html a{i}=1>")).collect();
    // Not XML: the paragraph is not closed.
    let page = format!("<html><head><title>t</title></head><body><p>unclosed{tags}");
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let start = std::time::Instant::now();
    match read_book(file.path()) {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("c.xhtml: "), "{what}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
}

/// Calibre keeps hrefs in their quoted form (`My%20Book/c.xhtml`) and finds a stylesheet a
/// link or a `<style>`'s `@import` names relative to it (`stylizer.py` `Stylizer.__init__`,
/// `Manifest.Item.abshref`); so does the port, in a folder whose name needs quoting.
#[test]
fn stylesheets_are_found_in_a_folder_that_needs_quoting() {
    let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="My Book/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf = opf_with(
        r#"<item id="a" href="a.css" media-type="text/css"/><item id="b" href="b.css" media-type="text/css"/>"#,
    );
    let page = page_with(r#"<link rel="stylesheet" href="a.css"/><style>@import "b.css";</style>"#);
    let entries: Vec<(&str, &[u8])> = vec![
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", container),
        ("My Book/content.opf", opf.as_bytes()),
        ("My Book/c.xhtml", page.as_bytes()),
        ("My Book/a.css", b"p.a { color: red }"),
        ("My Book/b.css", b"p.b { color: red }"),
    ];
    let entries: Vec<(&str, &[u8], u64)> = entries
        .into_iter()
        .map(|(n, d)| (n, d, d.len() as u64))
        .collect();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), fixtures::stored_zip(&entries)).unwrap();
    let book = read_book(file.path()).unwrap();
    assert_eq!(book.files[0].href, "My%20Book/c.xhtml");
    assert_eq!(book_selectors(&book), ["p.a", "p.b"]);
}

/// Each link and import is looked up among the manifest's stylesheets in constant time: many
/// stylesheet items and many links to sheets not listed finish in time.
#[test]
fn many_stylesheet_items_and_links_finish() {
    const N: usize = 100_000;
    let pre = "a-long-shared-prefix-for-every-stylesheet-name-";
    let items: String = (0..N)
        .map(|i| format!(r#"<item id="s{i}" href="{pre}{i}.css" media-type="text/css"/>"#))
        .collect();
    let links: String = (0..N)
        .map(|i| format!(r#"<link rel="stylesheet" href="{pre}x{i}.css"/>"#))
        .collect();
    let opf = opf_with(&items);
    let page = page_with(&links);
    let file = epub_of(opf.as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let start = std::time::Instant::now();
    let book = read_book(file.path()).unwrap();
    let took = start.elapsed();
    assert!(book_selectors(&book).is_empty());
    assert!(took < crate::support::COST_LIMIT, "{took:?}");
}

/// `stylizer.py` `Stylizer.__init__` reads `{xhtml}style`, `{svg}style` and `{xhtml}link`
/// only: XML names are case-sensitive, and a `style` in another namespace is not CSS.
#[test]
fn style_elements_are_calibres() {
    let opf = opf_with(r#"<item id="a" href="a.css" media-type="text/css"/>"#);
    let page = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><STYLE>p.upper { color: red }</STYLE><LINK rel="stylesheet" href="a.css"/><x:style xmlns:x="urn:x">p.other { color: red }</x:style></head><body><svg xmlns="http://www.w3.org/2000/svg"><style>p.svg { color: red }</style></svg><p>Hi.</p></body></html>"#;
    let file = epub_of(
        opf.as_bytes(),
        &[
            ("c.xhtml", page.as_bytes()),
            ("a.css", b"p.link { color: red }"),
        ],
    );
    let book = read_book(file.path()).unwrap();
    assert_eq!(book_selectors(&book), ["p.svg"]);
}

/// What the [`Error::TooLarge`] that reading `file` gives says, after less than `COST_LIMIT`.
fn too_large(file: &tempfile::NamedTempFile) -> String {
    let start = std::time::Instant::now();
    let got = read_book(file.path());
    let took = start.elapsed();
    let Err(Error::TooLarge { what }) = got else {
        panic!("{:?} after {took:?}", got.map(|_| ()));
    };
    assert!(took < crate::support::COST_LIMIT, "took {took:?}");
    what
}

/// An OPF whose spine is `c.xhtml` then each of `xml`, items of type `application/xml`.
fn opf_with_xml(xml: &[&str]) -> String {
    let items: String = xml
        .iter()
        .enumerate()
        .map(|(i, h)| format!(r#"<item id="x{i}" href="{h}" media-type="application/xml"/>"#))
        .collect();
    let spine: String = (0..xml.len())
        .map(|i| format!(r#"<itemref idref="x{i}"/>"#))
        .collect();
    opf_with(&items).replace(
        r#"<itemref idref="c"/>"#,
        &format!(r#"<itemref idref="c"/>{spine}"#),
    )
}

/// An XML item of more nodes than `MAX_DOM_NODES` is refused while it is parsed, named.
#[test]
fn an_xml_item_of_too_many_nodes_is_too_large() {
    let xml = format!("<r>{}</r>", "<a/>".repeat(deckle_limits::MAX_DOM_NODES + 1));
    let page = page_with("");
    let file = epub_of(
        opf_with_xml(&["x.xml"]).as_bytes(),
        &[("c.xhtml", page.as_bytes()), ("x.xml", xml.as_bytes())],
    );
    let what = too_large(&file);
    assert!(what.starts_with("x.xml: "), "{what}");
}

/// The same for the NCX.
#[test]
fn an_ncx_of_too_many_nodes_is_too_large() {
    let ncx = format!(
        r#"<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head>{}</head><docTitle><text>t</text></docTitle><navMap/></ncx>"#,
        "<a/>".repeat(deckle_limits::MAX_DOM_NODES + 1)
    );
    let opf = opf_with(r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#)
        .replace("<spine>", r#"<spine toc="ncx">"#);
    let page = page_with("");
    let file = epub_of(
        opf.as_bytes(),
        &[("c.xhtml", page.as_bytes()), ("toc.ncx", ncx.as_bytes())],
    );
    let what = too_large(&file);
    assert!(what.starts_with("toc.ncx: "), "{what}");
}

/// XML items each under `MAX_DOM_NODES` that together pass `MAX_BOOK_DOM_NODES` are refused.
#[test]
fn xml_items_count_against_the_book_node_limit() {
    let per_file = deckle_limits::MAX_DOM_NODES * 9 / 10;
    let n = deckle_limits::MAX_BOOK_DOM_NODES / per_file + 1;
    let xml = format!("<r>{}</r>", "<a/>".repeat(per_file));
    let names: Vec<String> = (0..n).map(|i| format!("x{i}.xml")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let page = page_with("");
    let mut entries: Vec<(&str, &[u8])> = vec![("c.xhtml", page.as_bytes())];
    entries.extend(refs.iter().map(|n| (*n, xml.as_bytes())));
    let file = epub_of(opf_with_xml(&refs).as_bytes(), &entries);
    let what = too_large(&file);
    assert!(what.starts_with("this book's files "), "{what}");
}

/// Each kept rule's selector counts against the book's limit, 64 bytes a unit: files linking
/// one sheet whose single selector is long are refused.
#[test]
fn long_selectors_count_against_the_book_limit() {
    const SELECTOR: usize = 4 * 1024 * 1024;
    let css = format!(".{} {{ color: red }}", "k".repeat(SELECTOR));
    let files = MAX_BOOK_CASCADE_DECLS / (SELECTOR / 64) + 1;
    let opf = opf_of_files(
        files,
        r#"<item id="a" href="a.css" media-type="text/css"/>"#,
    );
    let page = page_with(r#"<link rel="stylesheet" href="a.css"/>"#);
    let names: Vec<String> = (0..files).map(|i| format!("f{i}.xhtml")).collect();
    let mut entries: Vec<(&str, &[u8])> =
        vec![("c.xhtml", page.as_bytes()), ("a.css", css.as_bytes())];
    entries.extend(names.iter().map(|n| (n.as_str(), page.as_bytes())));
    let file = epub_of(opf.as_bytes(), &entries);
    let what = too_large(&file);
    assert!(what.starts_with("the CSS of this book "), "{what}");
}

/// A spine document past `MAX_CONTENT_FILE_BYTES` is refused before it is parsed, named.
#[test]
fn a_document_past_the_size_limit_is_too_large() {
    let size = usize::try_from(deckle_limits::MAX_CONTENT_FILE_BYTES).unwrap();
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>{}</p></body></html>"#,
        "w".repeat(size)
    );
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let what = too_large(&file);
    assert!(what.starts_with("c.xhtml: "), "{what}");
}

/// The same for an XML item.
#[test]
fn an_xml_item_past_the_size_limit_is_too_large() {
    let size = usize::try_from(deckle_limits::MAX_CONTENT_FILE_BYTES).unwrap();
    let xml = format!("<r>{}</r>", "w".repeat(size));
    let page = page_with("");
    let file = epub_of(
        opf_with_xml(&["x.xml"]).as_bytes(),
        &[("c.xhtml", page.as_bytes()), ("x.xml", xml.as_bytes())],
    );
    let what = too_large(&file);
    assert!(what.starts_with("x.xml: "), "{what}");
}

/// Read as HTML, a file stops at `MAX_DOM_NODES` nodes even when its length allows more.
#[test]
fn an_html_file_of_too_many_elements_is_too_large() {
    // Not XML from its first tag: an unquoted attribute.
    let page = format!(
        "<html><head><title>T</title></head><body><p a=1>{}",
        "<br>".repeat(deckle_limits::MAX_DOM_NODES + 1)
    );
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    let what = too_large(&file);
    assert!(what.starts_with("c.xhtml: "), "{what}");
}

/// Attributes count against `MAX_BOOK_DOM_NODES` with the elements: files of few elements and
/// many attributes, each under the file's limits, are refused together.
#[test]
fn attributes_count_against_the_book_node_limit() {
    let per_file = deckle_limits::MAX_BOOK_DOM_NODES * 4 / 10;
    let tag: String = (0..100).map(|i| format!(r#" b{i}="""#)).collect();
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{}</body></html>"#,
        format!("<a{tag}/>").repeat(per_file / 100)
    );
    let opf = opf_of_files(3, "");
    let small = page_with("");
    let mut entries: Vec<(&str, &[u8])> = vec![("c.xhtml", small.as_bytes())];
    entries.extend(["f0.xhtml", "f1.xhtml", "f2.xhtml"].map(|n| (n, page.as_bytes())));
    let file = epub_of(opf.as_bytes(), &entries);
    let what = too_large(&file);
    assert!(what.starts_with("this book's files "), "{what}");
}
/// A start tag of `n` attributes.
fn tag_of(n: usize) -> String {
    let attrs: String = (0..n).map(|i| format!(r#" a{i}="""#)).collect();
    format!("<p{attrs}>x</p>")
}

/// A start tag of more than `MAX_TAG_ATTRIBUTES` attributes is refused before it is parsed, in
/// a document read as XML, one read as HTML, and an XML item; one of exactly that many is read.
#[test]
fn a_tag_of_too_many_attributes_is_too_large() {
    let max = deckle_limits::MAX_TAG_ATTRIBUTES;
    let body = |tag: &str| {
        format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{tag}</body></html>"#
        )
    };
    let small = page_with("");
    for page in [
        body(&tag_of(max + 1)),
        // Not XML: the paragraph is not closed.
        format!(
            "<html><head><title>T</title></head><body><p>unclosed{}",
            tag_of(max + 1)
        ),
    ] {
        let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
        let what = too_large(&file);
        assert!(what.starts_with("c.xhtml: "), "{what}");
    }
    let xml = format!("<r>{}</r>", tag_of(max + 1));
    let file = epub_of(
        opf_with_xml(&["x.xml"]).as_bytes(),
        &[("c.xhtml", small.as_bytes()), ("x.xml", xml.as_bytes())],
    );
    let what = too_large(&file);
    assert!(what.starts_with("x.xml: "), "{what}");

    let page = body(&tag_of(max));
    let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
    read_book(file.path()).unwrap();
}

/// A tag only `html5ever` reads, which the XML scan does not count, is counted before it is
/// read (#95): one after `<script><x y="</script>` (the scan reads `y="…"` as one quoted value,
/// `html5ever` ends the script there and reads the `<p>`), and one of attributes with no value
/// in a file that is not XML. Past `MAX_TAG_ATTRIBUTES` it is refused, 100,000 at once (12 s
/// read, release build); one of exactly that many is read.
#[test]
fn a_tag_only_html_reads_is_held_to_the_attribute_limit() {
    let max = deckle_limits::MAX_TAG_ATTRIBUTES;
    let hidden = |n: usize| {
        let attrs: String = (0..n).map(|i| format!(" a{i}=1")).collect();
        format!(
            r#"<html><head><title>T</title></head><body><script><x y="</script><p{attrs}>"</script></body></html>"#
        )
    };
    let bare = |n: usize| {
        let attrs: String = (0..n).map(|i| format!(" a{i}")).collect();
        format!("<html><head><title>T</title></head><body><p{attrs}>x</p></body></html>")
    };
    for page in [
        hidden(max + 1),
        bare(max + 1),
        hidden(100_000),
        bare(100_000),
    ] {
        let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
        let what = too_large(&file);
        assert_eq!(
            what,
            format!("c.xhtml: this file has a start tag of more than {max} attributes")
        );
    }
    for page in [hidden(max), bare(max)] {
        let file = epub_of(opf_with("").as_bytes(), &[("c.xhtml", page.as_bytes())]);
        read_book(file.path()).unwrap();
    }
}

/// The documents and XML files a book reads count against `MAX_BOOK_CONTENT_BYTES` together:
/// XML items each under `MAX_CONTENT_FILE_BYTES` are refused once they pass it.
#[test]
fn content_files_count_against_the_book_size_limit() {
    let per_file = usize::try_from(deckle_limits::MAX_CONTENT_FILE_BYTES).unwrap() - 1024;
    let n = usize::try_from(deckle_limits::MAX_BOOK_CONTENT_BYTES).unwrap() / per_file + 1;
    let xml = format!("<r>{}</r>", "w".repeat(per_file));
    let names: Vec<String> = (0..n).map(|i| format!("x{i}.xml")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let page = page_with("");
    let mut entries: Vec<(&str, &[u8])> = vec![("c.xhtml", page.as_bytes())];
    entries.extend(refs.iter().map(|n| (*n, xml.as_bytes())));
    let file = epub_of(opf_with_xml(&refs).as_bytes(), &entries);
    let what = too_large(&file);
    assert!(what.starts_with("this book's files "), "{what}");
}

/// A sheet one file reads within the CSS limits is refused in a later file whose own
/// `<style>` leaves it too little room, with the message reading it again gave (commit
/// dc5fffbf): past `MAX_STYLE_RULES`, and past `MAX_STYLE_DECLS`.
#[test]
fn a_sheet_over_one_files_budget_is_still_refused_in_that_file() {
    use deckle_kfxgen::css;
    use deckle_limits::{MAX_STYLE_DECLS, MAX_STYLE_RULES};
    // 30,000 rules and 25,000 more; one rule of 100,000 declarations and one of 60,000.
    let rules =
        |name: &str, n: usize| -> String { (0..n).map(|_| format!("{name}{{a:1}}")).collect() };
    let decls = |n: usize| -> String {
        let body: String = (0..n).map(|i| format!("a{i}:1;")).collect();
        format!("x-none{{{body}}}")
    };
    let cases = [
        (rules("x-a", 30_000), rules("x-b", 25_000), MAX_STYLE_RULES),
        (decls(100_000), decls(60_000), MAX_STYLE_DECLS),
    ];
    for (sheet, style, limit) in cases {
        let opf = opf_of_files(1, r#"<item id="a" href="a.css" media-type="text/css"/>"#);
        let link = r#"<link rel="stylesheet" href="a.css"/>"#;
        let first = page_with(link);
        let later = page_with(&format!("<style>{style}</style>{link}"));
        let file = epub_of(
            opf.as_bytes(),
            &[
                ("c.xhtml", first.as_bytes()),
                ("f0.xhtml", later.as_bytes()),
                ("a.css", sheet.as_bytes()),
            ],
        );
        let want = format!("f0.xhtml: {}", css::Error::TooLarge(limit));
        assert_eq!(too_large(&file), want);
    }
}

/// The time of reading a book of 2,000 files each linking one 9 MB stylesheet that is a single
/// comment (phase 2 outcome, open item 3: 22.5 s when each link read the sheet again). Only the
/// time is asserted; its peak memory is checked by hand (`/usr/bin/time -l`). Release build: `cargo test --release -p deckle-kfxgen --test it --
/// --ignored --test-threads=1 --exact book::two_thousand_files_linking_a_9_mb_sheet_cost
/// --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn two_thousand_files_linking_a_9_mb_sheet_cost() {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};
    const FILES: usize = 2_000;
    let sheet = format!("/*{}*/", "x".repeat(9_000_000));
    // `c.xhtml` and 1,999 more.
    let opf = opf_of_files(
        FILES - 1,
        r#"<item id="a" href="a.css" media-type="text/css"/>"#,
    );
    let page = page_with(r#"<link rel="stylesheet" href="a.css"/>"#);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let names: Vec<String> = (0..FILES - 1).map(|i| format!("f{i}.xhtml")).collect();
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("META-INF/container.xml", container.as_bytes()),
        ("content.opf", opf.as_bytes()),
        ("c.xhtml", page.as_bytes()),
        ("a.css", sheet.as_bytes()),
    ];
    entries.extend(names.iter().map(|n| (n.as_str(), page.as_bytes())));
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    for (name, data) in entries {
        zip.start_file(name, deflated).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    let start = std::time::Instant::now();
    let book = read_book(&path).unwrap();
    let took = start.elapsed();
    assert_eq!(book.files.len(), FILES);
    eprintln!(
        "{} files linking a 9 MB sheet ({} byte EPUB): {took:?}",
        book.files.len(),
        std::fs::metadata(&path).unwrap().len()
    );
    assert!(took < std::time::Duration::from_secs(3), "{took:?}");
}

/// A book of `files` spine files, `c.xhtml` then `f0.xhtml` …, each linking a sheet of its own of
/// `rules` rules that match nothing, `.c{i}-{j} {a: 1}`.
fn book_of_distinct_sheets(path: &std::path::Path, files: usize, rules: usize) {
    let names: Vec<(String, String)> = (0..files)
        .map(|i| {
            let page = if i == 0 {
                "c".to_owned()
            } else {
                format!("f{}", i - 1)
            };
            (format!("{page}.xhtml"), format!("s{i}.css"))
        })
        .collect();
    let sheets: String = (0..files)
        .map(|i| format!(r#"<item id="s{i}" href="s{i}.css" media-type="text/css"/>"#))
        .collect();
    let opf = opf_of_files(files - 1, &sheets);
    let pages: Vec<String> = (names.iter())
        .map(|(_, sheet)| page_with(&format!(r#"<link rel="stylesheet" href="{sheet}"/>"#)))
        .collect();
    let css: Vec<String> = (0..files)
        .map(|i| (0..rules).map(|j| format!(".c{i}-{j}{{a:1}}\n")).collect())
        .collect();
    let mut entries: Vec<(&str, &[u8])> = Vec::new();
    for (i, (page, sheet)) in names.iter().enumerate() {
        entries.push((page.as_str(), pages[i].as_bytes()));
        entries.push((sheet.as_str(), css[i].as_bytes()));
    }
    std::fs::write(path, zip_of(opf.as_bytes(), &entries)).unwrap();
}

/// The worst book for the linked sheets `read_book` keeps: 30 files each linking a sheet of its
/// own of 49,000 rules, just under `MAX_STYLE_RULES` in each file and `MAX_BOOK_CASCADE_DECLS`
/// for the book (2,954,010 units; 31 files are refused). No sheet is read twice, and each
/// parsed takes about 18 MB from 0.7 MB of text, so only the first three are kept.
/// Maximum resident set size (`/usr/bin/time -l`, release build, 3 runs each): 685-690 MB at
/// commit dc5fffbf, 740-742 MB with the sheets kept, 1,220 MB when the cap counted the sheets'
/// text (64 MiB of it held all 30). Release build: `cargo test --release -p deckle-kfxgen --test
/// it -- --ignored --test-threads=1 --exact
/// book::many_files_each_linking_a_large_sheet_of_its_own_cost --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn many_files_each_linking_a_large_sheet_of_its_own_cost() {
    const FILES: usize = 30;
    const RULES: usize = 49_000;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_of_distinct_sheets(&path, FILES, RULES);
    let start = std::time::Instant::now();
    let book = read_book(&path).unwrap();
    eprintln!(
        "{FILES} files of {RULES} rules: {:?}, {} units",
        start.elapsed(),
        book.style_units
    );
    assert!(book.style_units > MAX_BOOK_CASCADE_DECLS / 100 * 98);
}
