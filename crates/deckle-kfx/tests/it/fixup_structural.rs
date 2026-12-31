// SPDX-License-Identifier: GPL-3.0-or-later
//! Structural fix-ups must reproduce kfxlib's fragments exactly (compared as Ion values).
use std::collections::BTreeSet;

use deckle_kfx::container::read_kfx;
use deckle_kfx::fixup::{Book, fix_structural};
use deckle_kfx::ion::{Sym, Value};
use deckle_kfx::kpf::read_kpf;

fn golden() -> deckle_kfx::container::KfxDoc {
    read_kfx(
        &std::fs::read(deckle_kfx::fixtures::path(
            "deckle-mini-pdoc-nopages.golden.kfx",
        ))
        .unwrap(),
    )
    .unwrap()
}

fn fixed_book() -> (Book, deckle_kfx::container::KfxDoc) {
    let g = golden();
    let kpf = read_kpf(&deckle_kfx::fixtures::path("deckle-mini.kpf")).unwrap();
    let mut book = Book::from_kpf(kpf, &g.container_id);
    fix_structural(&mut book).unwrap();
    (book, g)
}

#[test]
fn structural_fixups_match_golden_for_585_164_157_538() {
    let (book, g) = fixed_book();
    for t in ["$585", "$164", "$157", "$538"] {
        let ty = Sym::new(t);
        for gf in g.fragments.all(&ty) {
            let ours = book
                .fragments
                .get(&gf.ftype, gf.fid.as_ref())
                .unwrap_or_else(|| panic!("missing {t} {:?}", gf.fid));
            assert_eq!(ours.value, gf.value, "{t} {:?}", gf.fid);
        }
    }
}

/// `$490` must match except the three keys Task 13 stamps, and key order (Task 13 sorts).
#[test]
fn structural_fixups_fill_490_metadata_defaults() {
    let (book, g) = fixed_book();
    let pairs = |v: &Value| -> Vec<(String, BTreeSet<String>)> {
        v.as_struct()
            .unwrap()
            .get("$491")
            .unwrap()
            .as_list()
            .unwrap()
            .iter()
            .map(|cat| {
                let cat = cat.as_struct().unwrap();
                let name = cat.get("$495").unwrap().as_str().unwrap().to_owned();
                let kvs = cat
                    .get("$258")
                    .unwrap()
                    .as_list()
                    .unwrap()
                    .iter()
                    .filter_map(|kv| {
                        let kv = kv.as_struct().unwrap();
                        let k = kv.get("$492").unwrap().as_str().unwrap();
                        if ["ASIN", "content_id", "cde_content_type"].contains(&k) {
                            return None;
                        }
                        Some(format!("{k}={:?}", kv.get("$307").unwrap()))
                    })
                    .collect();
                (name, kvs)
            })
            .collect()
    };
    let ours = pairs(&book.fragments.get_single(&Sym::new("$490")).unwrap().value);
    let theirs = pairs(&g.fragments.get_single(&Sym::new("$490")).unwrap().value);
    assert_eq!(ours.len(), theirs.len(), "category count");
    for (o, t) in ours.iter().zip(theirs.iter()) {
        assert_eq!(o.0, t.0);
        // the golden was built with authors=[] (kfxlib drops existing authors); we keep them
        let o_no_author: BTreeSet<_> =
            o.1.iter()
                .filter(|s| !s.starts_with("author="))
                .cloned()
                .collect();
        assert_eq!(o_no_author, t.1, "category {}", o.0);
    }
    // our fix-up keeps the KPF's author since no metadata was applied yet
    assert!(
        ours[0]
            .1
            .iter()
            .any(|s| s == "author=String(\"Jane Testwright\")"),
        "{:?}",
        ours[0].1
    );
}

#[test]
fn floats_become_decimals_with_six_significant_digits() {
    use deckle_kfx::fixup::float_to_decimal;
    use deckle_kfx::ion::Decimal;
    assert_eq!(
        float_to_decimal(1.2000000476837158),
        Decimal {
            coefficient: 12,
            exponent: -1
        }
    );
    assert_eq!(
        float_to_decimal(0.5583333373069763),
        Decimal {
            coefficient: 558333,
            exponent: -6
        }
    );
    assert_eq!(
        float_to_decimal(1.0),
        Decimal {
            coefficient: 1,
            exponent: 0
        }
    );
    assert_eq!(
        float_to_decimal(0.0),
        Decimal {
            coefficient: 0,
            exponent: 0
        }
    );
    assert_eq!(
        float_to_decimal(0.0004),
        Decimal {
            coefficient: 0,
            exponent: 0
        }
    ); // |x| < 0.001 -> 0
    assert_eq!(
        float_to_decimal(100.0),
        Decimal {
            coefficient: 100,
            exponent: 0
        }
    );
    assert_eq!(
        float_to_decimal(1234567.0),
        Decimal {
            coefficient: 123457,
            exponent: 1
        }
    );
    assert_eq!(
        float_to_decimal(-1.5),
        Decimal {
            coefficient: -15,
            exponent: -1
        }
    );
}

/// The KPF's `language` metadata set to `language`.
fn with_kpf_language(book: &mut Book, language: &str) {
    let md = book.fragments.get_single_mut(&Sym::new("$490")).unwrap();
    for cat in md
        .value
        .as_struct_mut()
        .unwrap()
        .get_mut("$491")
        .unwrap()
        .as_list_mut()
        .unwrap()
    {
        for kv in cat
            .as_struct_mut()
            .unwrap()
            .get_mut("$258")
            .unwrap()
            .as_list_mut()
            .unwrap()
        {
            let kv = kv.as_struct_mut().unwrap();
            if kv.get("$492").and_then(Value::as_str) == Some("language") {
                kv.insert("$307", Value::string(language));
            }
        }
    }
}

/// kfxlib drops the `ja-` of a `ja-zh` language once the EPUB's original language is back in.
/// The check read the KPF's language and the cut the restored one: an original language of
/// "ja" in a KPF saying "ja-zh" panicked.
#[test]
fn a_ja_zh_language_is_cut_only_when_the_restored_language_is_ja_zh() {
    use deckle_kfx::source_epub::SourceEpub;
    let language = |kpf_language: &str, original: &str| {
        let kpf = read_kpf(&deckle_kfx::fixtures::path("deckle-mini.kpf")).unwrap();
        let mut book = Book::from_kpf(kpf, "CR!TEST");
        with_kpf_language(&mut book, kpf_language);
        book.source_epub = Some(SourceEpub {
            original_language: Some(original.into()),
            ..Default::default()
        });
        fix_structural(&mut book).unwrap();
        book.title_metadata("language")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    assert_eq!(language("ja-zh=Hant", "ja").as_deref(), Some("ja"));
    assert_eq!(language("en", "ja-zh=Hant").as_deref(), Some("zh-Hant"));
    assert_eq!(
        language("ja-zh=Hant", "JA-ZH=Hans").as_deref(),
        Some("ZH-Hans")
    );
}

/// Whether the book has an illustrated layout was looked up for every struct field, a scan of
/// the fragments each time: 16,000 fragments of 50 fields took 22.6 s.
#[test]
fn the_illustrated_layout_is_looked_up_once_not_per_field() {
    use deckle_kfx::fragment::Fragment;
    use deckle_kfx::ion::Struct;
    let kpf = read_kpf(&deckle_kfx::fixtures::path("deckle-mini.kpf")).unwrap();
    let mut book = Book::from_kpf(kpf, "CR!TEST");
    // Without the content features the lookup scanned every fragment and found nothing.
    book.fragments.retain(|f| f.ftype.as_str() != "$585");
    for i in 0..6_000 {
        let mut s = Struct::new();
        for k in 0..50 {
            s.0.push((Sym::new(&format!("f{k}")), Value::Int(k)));
        }
        book.fragments.push(Fragment::new(
            "$259",
            Some(&format!("many_fields_{i}")),
            Value::Struct(s),
        ));
    }
    let start = std::time::Instant::now();
    fix_structural(&mut book).unwrap();
    // Debug build, 6,000 fragments: 0.2 s with the lookup made once, 23 s without.
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}
