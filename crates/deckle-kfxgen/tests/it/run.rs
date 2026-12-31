// SPDX-License-Identifier: GPL-3.0-only
//! `epub_to_kfx`, the one call the app makes: the conversion on its own thread, every failure
//! a [`Refusal`] with the warnings said before it.

use std::path::Path;
use std::time::{Duration, Instant};

use deckle_kfx::fixtures;
use deckle_kfxgen::convert::{ConvertOptions, convert, convert_into};
use deckle_kfxgen::generate::generate;
use deckle_kfxgen::{Refusal, epub_to_kfx};

use crate::convert_book::book_of_pages;
use crate::corpus_convert::from_root;
use crate::deep_nesting::{nested_book, on_big_stack};

/// What `convert` and `generate` give for `path`, with no page numbers made up, as
/// `epub_to_kfx` converts.
fn converted_and_generated(path: &Path) -> (Vec<u8>, Vec<String>) {
    let opts = ConvertOptions {
        disable_approximate_pages: true,
        ..ConvertOptions::default()
    };
    let got = convert(path, &opts).unwrap();
    let out = generate(&got.model).unwrap();
    let mut warnings = got.warnings;
    warnings.extend(out.warnings);
    (out.bytes, warnings)
}

/// A fixture converts to the bytes `generate(convert(..))` gives with no approximate pages,
/// whatever the caller asks of those.
#[test]
fn a_book_converts_to_the_bytes_convert_and_generate_give() {
    let path = fixtures::kfxgen("sources/links.epub");
    let (bytes, warnings) = converted_and_generated(&path);
    // Asked for, the fixture has approximate pages, which `epub_to_kfx` leaves out.
    let asked = convert(&path, &ConvertOptions::default()).unwrap();
    assert!(generate(&asked.model).unwrap().bytes != bytes);
    for approximate in [false, true] {
        let opts = ConvertOptions {
            disable_approximate_pages: approximate,
            ..ConvertOptions::default()
        };
        let got = epub_to_kfx(&path, &opts).unwrap_or_else(|f| panic!("{}", f.refusal));
        assert!(got.bytes == bytes, "approximate pages off: {approximate}");
        assert_eq!(got.warnings, warnings);
    }
}

/// Four conversions at once, as two sends during a digest run make: each gives the bytes one
/// alone gives. Nothing is shared between them.
#[test]
fn four_at_once_give_the_bytes_of_one() {
    let path = fixtures::kfxgen("sources/typography.epub");
    let (bytes, _) = converted_and_generated(&path);
    let got: Vec<Vec<u8>> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..4)
            .map(|_| s.spawn(|| epub_to_kfx(&path, &ConvertOptions::default())))
            .collect();
        (runs.into_iter())
            .map(|r| {
                r.join()
                    .unwrap()
                    .unwrap_or_else(|f| panic!("{}", f.refusal))
            })
            .map(|n| n.bytes)
            .collect()
    });
    assert_eq!(got.len(), 4);
    assert!(got.iter().all(|b| *b == bytes));
}

/// The deepest file the reader reads (257 levels) converts when called from a test thread's
/// 2 MiB of stack. It is read as HTML, which takes little stack; the file read as XML that
/// needs more is the next test's.
#[test]
fn a_file_at_the_readers_limit_converts_from_a_2_mib_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = nested_book(dir.path(), 257);
    let got = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || epub_to_kfx(&path, &ConvertOptions::default()).map(|n| n.warnings))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        got.map_err(|f| f.refusal),
        Ok(vec![
            "  a.xhtml: nested 256 levels deep; 155 plain wrappers past 100 levels unwrapped, \
             their own styles lost"
                .to_owned()
        ])
    );
}

/// A file nested 256 levels deep, the most read as XML, converts when called from a 2 MiB
/// thread (#116): `roxmltree` recurses about 15 KiB a level in a debug build, 3.9 MiB in all
/// here. Nested spans, and the nested `<mrow>`s of math written as its text.
#[test]
fn a_file_at_the_xml_limit_converts_from_a_2_mib_thread() {
    let spans = format!("<p>{}w{}</p>", "<span>".repeat(253), "</span>".repeat(253));
    let math = format!(
        r#"<p><math xmlns="http://www.w3.org/1998/Math/MathML"><mfrac><mn>1</mn>{}<mi>x</mi>{}</mfrac></math></p>"#,
        "<mrow>".repeat(250),
        "</mrow>".repeat(250)
    );
    for body in [spans, math] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        book_of_pages(&path, &[("a.xhtml", &body)], &[("A", "a.xhtml")]);
        let opts = ConvertOptions {
            unsupported_as_text: true,
            ..ConvertOptions::default()
        };
        let got = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || epub_to_kfx(&path, &opts).map(drop).map_err(|f| f.refusal))
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(got, Ok(()));
    }
}

/// The 300-level file is past the reader's limit.
#[test]
fn a_file_past_the_readers_limit_is_too_large() {
    let got = epub_to_kfx(
        &fixtures::kfxgen("sources/deep_nesting.epub"),
        &ConvertOptions::default(),
    );
    assert_eq!(
        got.map(drop).map_err(|f| f.refusal),
        Err(Refusal::TooLarge {
            what: "OEBPS/d300.xhtml: this file is nested more than 256 levels deep".to_owned()
        })
    );
}

/// Math written as its text says so once for the book, counting every place.
#[test]
fn math_as_text_says_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let m = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" alttext="x"><mi>x</mi></math>"#;
    let a = format!("<p>a {m}</p>");
    let b = format!("<p>b {m}</p>");
    book_of_pages(&path, &[("a.xhtml", &a), ("b.xhtml", &b)], &[]);
    let opts = ConvertOptions {
        unsupported_as_text: true,
        ..ConvertOptions::default()
    };
    let got = convert(&path, &opts).unwrap();
    let said: Vec<&String> = got.warnings.iter().filter(|w| w.contains("math")).collect();
    assert_eq!(
        said,
        ["math written as its text in 2 places: the built-in converter can't draw math yet"]
    );
}

/// One place is "1 place", for math and for `data:` pictures.
#[test]
fn one_place_written_as_text_is_singular() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let a = r#"<p>a <math xmlns="http://www.w3.org/1998/Math/MathML" alttext="x"><mi>x</mi></math> <img src="data:image/png;base64,AAAA" alt="a map"/></p>"#;
    book_of_pages(&path, &[("a.xhtml", a)], &[]);
    let opts = ConvertOptions {
        unsupported_as_text: true,
        ..ConvertOptions::default()
    };
    let got = convert(&path, &opts).unwrap();
    let said: Vec<&String> = (got.warnings.iter())
        .filter(|w| w.contains("written as"))
        .collect();
    assert_eq!(
        said,
        [
            "math written as its text in 1 place: the built-in converter can't draw math yet",
            "pictures with data: addresses written as their alt text in 1 place",
        ]
    );
}

/// `data:` pictures written as their alt text say so once for the book, counting every place,
/// whether inline or a block of their own.
#[test]
fn data_pictures_as_text_say_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let img = r#"<img src="data:image/png;base64,AAAA" alt="a map"/>"#;
    let none = r#"<img src="data:image/png;base64,AAAA"/>"#;
    let a = format!("<p>a {img}</p>{img}{none}");
    let b = format!("<p>b {none}</p>");
    book_of_pages(&path, &[("a.xhtml", &a), ("b.xhtml", &b)], &[]);
    let opts = ConvertOptions {
        unsupported_as_text: true,
        ..ConvertOptions::default()
    };
    let got = convert(&path, &opts).unwrap();
    let said: Vec<&String> = got
        .warnings
        .iter()
        .filter(|w| w.contains("data:"))
        .collect();
    assert_eq!(
        said,
        ["pictures with data: addresses written as their alt text in 4 places"]
    );
}

/// Math is refused, naming the file; the warning said for the file before it is kept.
#[test]
fn math_is_unsupported_and_the_warnings_before_it_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let deep = format!("{}<p>x</p>{}", "<div>".repeat(210), "</div>".repeat(210));
    let math = r#"<p>x</p><math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#;
    book_of_pages(&path, &[("a.xhtml", &deep), ("b.xhtml", math)], &[]);
    let said = {
        let path = path.clone();
        on_big_stack(move || {
            let mut warnings = Vec::new();
            assert!(convert_into(&path, &ConvertOptions::default(), &mut warnings).is_err());
            warnings
        })
    };
    assert_eq!(said.len(), 1, "{said:?}");

    let got = epub_to_kfx(&path, &ConvertOptions::default())
        .map(drop)
        .unwrap_err();
    assert_eq!(
        got.refusal,
        Refusal::Unsupported {
            feature: "math".to_owned(),
            file: "b.xhtml".to_owned()
        }
    );
    assert_eq!(got.refusal.to_string(), "b.xhtml: math cannot be converted");
    assert_eq!(got.warnings, said);
}

/// A book of one list item holding a picture among words, with `extra` in its manifest and
/// spine too.
fn picture_in_a_list_item(path: &Path, extra: &[(&str, &str, &[u8])]) {
    let mut items = String::from(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="p" href="p.png" media-type="image/png"/>"#,
    );
    let mut spine = vec!["c"];
    for (id, kind, _) in extra {
        items += &format!(r#"<item id="{id}" href="{id}" media-type="{kind}"/>"#);
        spine.push(id);
    }
    let page = page_of(r#"<ul><li>a <img src="p.png" alt=""/> b</li></ul>"#);
    let png = crate::convert_book::png(20, 20);
    let mut files: Vec<(&str, &[u8])> = vec![("c.xhtml", page.as_bytes()), ("p.png", &png)];
    files.extend(extra.iter().map(|(id, _, bytes)| (*id, *bytes)));
    epub_named(path, "content.opf", &opf_of(&items, &spine), &files);
}

/// A book the generator refuses (a picture in a list item, not ported yet) is `Unsupported`,
/// named, with no file.
#[test]
fn what_the_generator_refuses_is_unsupported_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    picture_in_a_list_item(&path, &[]);
    let got = epub_to_kfx(&path, &ConvertOptions::default())
        .map(drop)
        .unwrap_err();
    assert_eq!(
        got.refusal,
        Refusal::Unsupported {
            feature: "a picture in a list item".to_owned(),
            file: String::new()
        }
    );
    assert_eq!(
        got.refusal.to_string(),
        "a picture in a list item cannot be converted"
    );
}

/// A book whose files show nothing.
#[test]
fn a_book_that_shows_nothing_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_of_pages(&path, &[("a.xhtml", "")], &[]);
    let got = epub_to_kfx(&path, &ConvertOptions::default()).map(drop);
    assert_eq!(got.map_err(|f| f.refusal), Err(Refusal::NoContent));
}

/// A book named by 300 characters of four bytes each, in each refusal that names a file:
/// what is said is cut, and no message passes 1 KB. Its start and its reason are kept.
#[test]
fn a_long_file_name_is_cut_in_every_refusal() {
    let name = format!("{}.xhtml", "𝔸".repeat(294));
    assert_eq!(name.chars().count(), 300);
    let dir = tempfile::tempdir().unwrap();
    let opts = ConvertOptions::default();
    let refusal = |file: &str, path: &Path| {
        let got = epub_to_kfx(path, &opts).map(drop).unwrap_err();
        let said = got.refusal.to_string();
        eprintln!("{file}: {} bytes: {said}", said.len());
        assert!(said.len() <= 1024, "{} bytes", said.len());
        assert!(said.starts_with(&"𝔸".repeat(50)), "{said}");
        (got.refusal, said)
    };

    let math = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#;
    let path = dir.path().join("math.epub");
    book_of_pages(&path, &[(&name, math)], &[]);
    let (got, said) = refusal("math", &path);
    assert!(said.ends_with("…: math cannot be converted"), "{said}");
    match got {
        Refusal::Unsupported { feature, file } => {
            assert_eq!(feature, "math");
            assert!(file.chars().count() <= 201, "{file}");
        }
        other => panic!("{other:?}"),
    }

    let path = dir.path().join("deep.epub");
    let deep = format!("{}<p>x</p>{}", "<div>".repeat(300), "</div>".repeat(300));
    book_of_pages(&path, &[(&name, &deep)], &[]);
    let (got, said) = refusal("deep", &path);
    assert!(matches!(got, Refusal::TooLarge { .. }), "{got:?}");
    assert!(said.ends_with(".xhtml: this file is nested more than 256 levels deep"));
    assert!(said.contains('…'), "{said}");

    // An OPF of that name that is not XML.
    let path = dir.path().join("opf.epub");
    let opf = name.replace(".xhtml", ".opf");
    let container = format!(
        r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{opf}" media-type="application/oebps-package+xml"/></rootfiles></container>"#
    );
    let entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        (
            "META-INF/container.xml",
            container.as_bytes(),
            container.len() as u64,
        ),
        (&opf, b"<package", 8),
    ];
    std::fs::write(&path, fixtures::stored_zip(&entries)).unwrap();
    let (got, said) = refusal("opf", &path);
    assert!(matches!(got, Refusal::Invalid(_)), "{got:?}");
    assert!(said.contains('…'), "{said}");
}

/// The nine corpus books (`corpus_convert.rs`) through `epub_to_kfx`: the bytes `convert` and
/// `generate` give them with no approximate pages, and the time the nine take.
#[test]
#[ignore = "needs DECKLE_KFXGEN_CORPUS, the folder of corpus models; a release build"]
fn the_corpus_converts_through_epub_to_kfx() {
    let corpus =
        from_root(std::env::var_os("DECKLE_KFXGEN_CORPUS").expect("set DECKLE_KFXGEN_CORPUS"));
    let epubs = std::env::var_os("DECKLE_KFXGEN_CORPUS_EPUBS")
        .map(from_root)
        .unwrap_or_else(|| corpus.join(".."));
    let books = std::fs::read_to_string(corpus.join("BOOKS")).unwrap();
    let books: Vec<&str> = books.lines().collect();
    assert_eq!(books.len(), 9, "the corpus books");
    let mut total = Duration::ZERO;
    for name in books {
        let path = epubs.join(format!("{name}.epub"));
        let start = Instant::now();
        let got = epub_to_kfx(&path, &ConvertOptions::default())
            .unwrap_or_else(|f| panic!("{name}: {}", f.refusal));
        let took = start.elapsed();
        total += took;
        eprintln!("{name}: {took:?}, {} bytes", got.bytes.len());
        let (bytes, warnings) = converted_and_generated(&path);
        assert!(got.bytes == bytes, "{name}");
        assert_eq!(got.warnings, warnings, "{name}");
    }
    eprintln!("all nine through epub_to_kfx: {total:?}");
}

/// An EPUB at `path` whose `container.xml` names `opf_name` (as XML text), holding `opf` there
/// and `files`.
fn epub_named(path: &Path, opf_name: &str, opf: &str, files: &[(&str, &[u8])]) {
    let container = format!(
        r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{opf_name}" media-type="application/oebps-package+xml"/></rootfiles></container>"#
    );
    let opf_file = opf_name.replace("&#10;", "\n");
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        (
            "META-INF/container.xml",
            container.as_bytes(),
            container.len() as u64,
        ),
        (&opf_file, opf.as_bytes(), opf.len() as u64),
    ];
    for (name, data) in files {
        entries.push((name, data, data.len() as u64));
    }
    std::fs::write(path, fixtures::stored_zip(&entries)).unwrap();
}

/// An OPF of `items` and the spine `spine` (idrefs).
fn opf_of(items: &str, spine: &[&str]) -> String {
    let spine: String = spine
        .iter()
        .map(|id| format!(r#"<itemref idref="{id}"/>"#))
        .collect();
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
    )
}

/// A page whose `<body>` holds `body`.
fn page_of(body: &str) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{body}</body></html>"#
    )
}

/// Whether `s` holds a character a terminal or a log reads as more than text.
fn harmful(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    })
}

/// File names holding a line break, an ESC sequence or a right-to-left override reach the
/// refusal that names them made harmless: a tag of too many attributes, and math.
#[test]
fn file_names_reach_a_refusal_without_control_characters() {
    let attrs: String = (0..300).map(|i| format!(r#" a{i}="""#)).collect();
    let too_many = page_of(&format!("<p{attrs}>x</p>"));
    let math = page_of(r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#);
    let dir = tempfile::tempdir().unwrap();
    for (name, href) in [
        (
            "a\nb. Then delete it.xhtml",
            "a%0Ab.%20Then%20delete%20it.xhtml",
        ),
        ("a\u{1b}[2J.xhtml", "a%1B%5B2J.xhtml"),
        ("a\u{202E}lmth.xhtml", "a\u{202E}lmth.xhtml"),
    ] {
        for page in [&too_many, &math] {
            let path = dir.path().join("book.epub");
            let opf = opf_of(
                &format!(r#"<item id="c" href="{href}" media-type="application/xhtml+xml"/>"#),
                &["c"],
            );
            epub_named(&path, "content.opf", &opf, &[(name, page.as_bytes())]);
            let got = epub_to_kfx(&path, &ConvertOptions::default()).map(drop);
            let refusal = got.unwrap_err().refusal;
            let said = refusal.to_string();
            assert!(
                matches!(
                    refusal,
                    Refusal::TooLarge { .. } | Refusal::Unsupported { .. }
                ),
                "{name:?}: {refusal:?}"
            );
            assert!(!harmful(&said), "{name:?}: {said:?}");
        }
    }
    // An OPF whose name holds a line break, read as nothing: an `Invalid` naming it.
    let path = dir.path().join("opf.epub");
    epub_named(&path, "a&#10;b.opf", "<package", &[]);
    let got = epub_to_kfx(&path, &ConvertOptions::default()).map(drop);
    let refusal = got.unwrap_err().refusal;
    assert!(matches!(refusal, Refusal::Invalid(_)), "{refusal:?}");
    assert!(!harmful(&refusal.to_string()), "{refusal:?}");
}

/// The warnings said before the generator refuses a book are kept: a stylesheet listed in the
/// spine, then a picture in a list item, which the generator does not write yet.
#[test]
fn the_warnings_before_a_generator_refusal_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    picture_in_a_list_item(&path, &[("s.css", "text/css", b"p {}")]);
    let got = epub_to_kfx(&path, &ConvertOptions::default())
        .map(drop)
        .unwrap_err();
    assert_eq!(
        got.refusal,
        Refusal::Unsupported {
            feature: "a picture in a list item".to_owned(),
            file: String::new()
        }
    );
    assert_eq!(
        got.warnings,
        [r#"  Spine item "s.css" is not a document: left out"#]
    );
}

/// A table cell of three short lines with no gap between them, as a front page's tile is
/// written (the phase 4 review's I-1): converted, where the generator refused the converter's
/// `tight` mark as a key it did not know.
#[test]
fn a_cell_of_short_lines_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let opf = opf_of(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="s" href="s.css" media-type="text/css"/>"#,
        &["c"],
    );
    let page = r##"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><link rel="stylesheet" type="text/css" href="s.css"/></head><body><h1 id="top">Front</h1><table><tr><td><p class="label">News</p><a href="#top">A headline</a><p class="meta">2 min</p></td><td><p>Local</p><p>Another</p><p>1 min</p></td></tr></table></body></html>"##;
    epub_named(
        &path,
        "content.opf",
        &opf,
        &[("c.xhtml", page.as_bytes()), ("s.css", b"p { margin: 0 }")],
    );
    let got = epub_to_kfx(&path, &ConvertOptions::default());
    assert!(got.is_ok(), "{:?}", got.map(drop).unwrap_err());
}

/// An OPF nested past the reader's depth is too large, not unreadable.
#[test]
fn an_opf_nested_too_deep_is_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let opf = opf_of(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        &["c"],
    )
    .replace(
        "</metadata>",
        &format!("{}{}</metadata>", "<x>".repeat(300), "</x>".repeat(300)),
    );
    let page = page_of("<p>x</p>");
    epub_named(&path, "content.opf", &opf, &[("c.xhtml", page.as_bytes())]);
    let got = epub_to_kfx(&path, &ConvertOptions::default()).map(drop);
    let refusal = got.unwrap_err().refusal;
    assert!(matches!(refusal, Refusal::TooLarge { .. }), "{refusal:?}");
}

/// A cell's padding in a table of width 1e-30% converts since kfxgen #872: the width is 0 at
/// 3 places, so none. Before, 1em came to about 3e32% of the table, which kfxgen couldn't round
/// in 28 digits, and the book failed in both.
#[test]
fn a_cells_padding_in_a_table_of_a_tiny_width_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let width = format!("0.{}1%", "0".repeat(29));
    let page = format!(
        r#"<p>a</p><table width="{width}"><tr><td style="padding-left: 1em">x</td><td>y</td></tr></table>"#
    );
    book_of_pages(&path, &[("a.xhtml", &page)], &[]);
    epub_to_kfx(&path, &ConvertOptions::default()).unwrap();
}
