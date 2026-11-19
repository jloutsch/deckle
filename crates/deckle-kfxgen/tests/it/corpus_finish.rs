// SPDX-License-Identifier: GPL-3.0-only
//! The built-in converter's KFX of each corpus book, finished by `deckle_kfx::convert::kfx_to_kfx`
//! as the app finishes it (phase 4 plan, Task 6): it reads back with the same text, the metadata
//! asked for and kfxgen's approximate pages, and finishing it again changes nothing.
//!
//! ```text
//! DECKLE_KFXGEN_CORPUS=gutenberg/models DECKLE_KFXGEN_CORPUS_EPUBS=gutenberg \
//!   cargo test --release -p deckle-kfxgen --test it corpus_finish -- --ignored --nocapture
//! ```
use deckle_kfx::container::{KfxDoc, read_kfx};
use deckle_kfx::convert::{CdeType, ConvertOptions, kfx_to_kfx};
use deckle_kfx::ion::{Sym, Value};

use crate::corpus_convert::from_root;

/// Every value `key` has in `kindle_title_metadata`, as text.
fn title_md(doc: &KfxDoc, key: &str) -> Vec<String> {
    let md = doc.fragments.get_single(&Sym::new("$490")).unwrap();
    let cats = md.value.as_struct().unwrap().get("$491").unwrap();
    (cats.as_list().unwrap().iter())
        .filter_map(Value::as_struct)
        .filter(|c| c.get("$495").and_then(Value::as_str) == Some("kindle_title_metadata"))
        .flat_map(|c| c.get("$258").and_then(Value::as_list).into_iter().flatten())
        .filter_map(Value::as_struct)
        .filter(|kv| kv.get("$492").and_then(Value::as_str) == Some(key))
        .filter_map(|kv| kv.get("$307")?.as_str().map(str::to_owned))
        .collect()
}

/// A page: its label, element id and offset.
type Page = (String, i64, i64);

/// The page list's name and pages.
fn page_list(doc: &KfxDoc) -> Option<(String, Vec<Page>)> {
    let nav = doc.fragments.get_single(&Sym::new("$389"))?;
    for book_nav in nav.value.as_list()? {
        for c in book_nav.as_struct()?.get("$392")?.as_list()? {
            let c = c.unannotated().as_struct()?;
            if c.get("$235").and_then(Value::as_sym).map(Sym::as_str) != Some("$237") {
                continue;
            }
            let pages = (c.get("$247")?.as_list()?.iter())
                .map(|p| {
                    let p = p.unannotated().as_struct().unwrap();
                    let label = p.get("$241").unwrap().as_struct().unwrap();
                    let pos = p.get("$246").unwrap().as_struct().unwrap();
                    (
                        label.get("$244").unwrap().as_str().unwrap().to_owned(),
                        pos.get("$155").unwrap().as_int().unwrap(),
                        pos.get("$143").and_then(Value::as_int).unwrap_or(0),
                    )
                })
                .collect();
            return Some((c.get("$239")?.as_sym()?.as_str().to_owned(), pages));
        }
    }
    None
}

#[test]
#[ignore = "needs DECKLE_KFXGEN_CORPUS, the folder of corpus models"]
fn corpus_finishes_like_kfxgen() {
    let corpus =
        from_root(std::env::var_os("DECKLE_KFXGEN_CORPUS").expect("set DECKLE_KFXGEN_CORPUS"));
    let epubs = std::env::var_os("DECKLE_KFXGEN_CORPUS_EPUBS")
        .map(from_root)
        .unwrap_or_else(|| corpus.join(".."));
    let books: Vec<String> = std::fs::read_to_string(corpus.join("BOOKS"))
        .expect("the corpus has no BOOKS: its last dump failed")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(books.len(), 9, "the corpus books");
    let asin = deckle_kfx::metadata::generate_asin(b"urn:test:corpus");
    let opts = ConvertOptions {
        cde_type: CdeType::Ebok,
        asin: Some(asin.clone()),
        title: Some("A Title".into()),
        authors: Some(vec!["Ann Writer".into()]),
        language: Some("en".into()),
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let mut failures = Vec::new();
    for name in &books {
        let native = deckle_kfxgen::epub_to_kfx(
            &epubs.join(format!("{name}.epub")),
            &deckle_kfxgen::convert::ConvertOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: {}", e.refusal));
        let out = kfx_to_kfx(&native.bytes, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        let doc = read_kfx(&out.bytes).unwrap();
        let (want_runs, want_end) = deckle_kfx::text::content_runs(&native.bytes).unwrap();
        let (runs, end) = deckle_kfx::text::content_runs(&out.bytes).unwrap();
        let same_runs = runs.len() == want_runs.len()
            && (runs.iter().zip(&want_runs)).all(|(a, b)| a.pid == b.pid && a.text == b.text);
        if !same_runs || end != want_end {
            failures.push(format!("{name}: text runs differ"));
        }
        for (key, want) in [
            ("title", "A Title"),
            ("author", "Writer, Ann"),
            ("language", "en"),
            ("cde_content_type", "EBOK"),
            ("ASIN", asin.as_str()),
            ("asset_id", doc.container_id.as_str()),
        ] {
            if title_md(&doc, key) != [want] {
                failures.push(format!("{name}: {key} is {:?}", title_md(&doc, key)));
            }
        }
        // kfxgen's own KFX of the book has its approximate pages, or the EPUB's own page list.
        let kfxgen =
            read_kfx(&std::fs::read(corpus.join(name).join("expected.kfx")).unwrap()).unwrap();
        let want = page_list(&kfxgen);
        let got = page_list(&doc);
        let moved = match (&got, &want) {
            (Some((gl, g)), Some((wl, w))) if gl == wl && g.len() == w.len() => {
                (g.iter().zip(w)).filter(|(a, b)| a != b).count()
            }
            _ => {
                failures.push(format!(
                    "{name}: pages {:?} against kfxgen's {:?}",
                    got.as_ref().map(|(l, p)| (l, p.len())),
                    want.as_ref().map(|(l, p)| (l, p.len()))
                ));
                0
            }
        };
        if moved > 0 {
            failures.push(format!(
                "{name}: {moved} pages at another position than kfxgen's"
            ));
        }
        let again = ConvertOptions {
            container_id: Some(doc.container_id.clone()),
            ..opts.clone()
        };
        if kfx_to_kfx(&out.bytes, &again).unwrap().bytes != out.bytes {
            failures.push(format!("{name}: finishing again changes the bytes"));
        }
        eprintln!(
            "{name}: {} bytes in, {} out, {:?} pages ({:?}), {} warnings",
            native.bytes.len(),
            out.bytes.len(),
            out.pages,
            got.map(|(l, _)| l),
            out.warnings.len()
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
