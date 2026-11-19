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
/// 2 MiB of stack, in a debug build too, which needs far more: the work runs on a thread of
/// its own.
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

/// A book the generator refuses (`block_edges`' preformatted text, not ported yet) is
/// `Unsupported`, named, with no file; the converter's warnings are kept.
#[test]
fn what_the_generator_refuses_is_unsupported_by_name() {
    let path = fixtures::kfxgen("sources/block_edges.epub");
    let opts = ConvertOptions {
        disable_approximate_pages: true,
        ..ConvertOptions::default()
    };
    let said = convert(&path, &opts).unwrap().warnings;
    let got = epub_to_kfx(&path, &opts).map(drop).unwrap_err();
    assert_eq!(
        got.refusal,
        Refusal::Unsupported {
            feature: "preformatted text".to_owned(),
            file: String::new()
        }
    );
    assert_eq!(
        got.refusal.to_string(),
        "preformatted text cannot be converted"
    );
    assert_eq!(got.warnings, said);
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
