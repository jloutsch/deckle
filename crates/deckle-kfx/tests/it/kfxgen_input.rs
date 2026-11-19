// SPDX-License-Identifier: GPL-3.0-or-later
//! kfxgen's KFX goes through our reader and writer unchanged (native KFX design, Risks:
//! container framing), and the text reader X-Ray and Word Wise use can read it.
use deckle_kfx::container::{KfxDoc, WriteOptions, read_kfx, write_kfx, write_kfx_owned};
use deckle_kfx::convert::{CdeType, ConvertOptions, kfx_to_kfx};
use deckle_kfx::ion::{Sym, Value};

#[test]
fn kfxgen_goldens_round_trip_byte_exact() {
    for name in [
        "golden/minimal.kfx",
        "golden/with_cover.kfx",
        "golden/body_images.kfx",
        "golden/table_cells.kfx",
    ] {
        let bytes = std::fs::read(deckle_kfx::fixtures::kfxgen(name)).unwrap();
        let doc = read_kfx(&bytes).unwrap();
        let out = write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap();
        assert_eq!(out.len(), bytes.len(), "{name}: length");
        assert!(out == bytes, "{name}: bytes differ");
    }
}

/// The writer that is handed the document writes the same bytes, pictures and all.
#[test]
fn kfxgen_goldens_round_trip_byte_exact_when_handed_over() {
    for name in [
        "golden/minimal.kfx",
        "golden/with_cover.kfx",
        "golden/body_images.kfx",
        "golden/table_cells.kfx",
    ] {
        let bytes = std::fs::read(deckle_kfx::fixtures::kfxgen(name)).unwrap();
        let doc = read_kfx(&bytes).unwrap();
        let opts = WriteOptions::from_doc(&doc);
        let out = write_kfx_owned(doc, &opts).unwrap();
        assert!(out == bytes, "{name}: bytes differ");
    }
}

#[test]
fn kfxgen_golden_has_content_runs() {
    let bytes = std::fs::read(deckle_kfx::fixtures::kfxgen("golden/minimal.kfx")).unwrap();
    let (runs, end) = deckle_kfx::text::content_runs(&bytes).unwrap();
    assert!(!runs.is_empty());
    assert!(end > 0);
}

// ---- `kfx_to_kfx`: the built-in converter's KFX finished the way a KPF is ----

fn goldens() -> Vec<(String, Vec<u8>)> {
    let mut paths: Vec<_> = std::fs::read_dir(deckle_kfx::fixtures::kfxgen("golden"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "kfx"))
        .collect();
    paths.sort();
    assert!(paths.len() >= 4);
    paths
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(p).unwrap())
        })
        .collect()
}

/// kfxgen's output for every model fixture: made with approximate pages on, like the goldens.
fn model_outputs() -> Vec<(String, Vec<u8>)> {
    let mut dirs: Vec<_> = std::fs::read_dir(deckle_kfx::fixtures::kfxgen("models"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("expected.kfx").is_file())
        .collect();
    dirs.sort();
    assert!(dirs.len() > 100);
    dirs.into_iter()
        .map(|d| {
            let name = d.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(d.join("expected.kfx")).unwrap())
        })
        .collect()
}

/// Every value `key` has in `kindle_title_metadata`.
fn title_md(doc: &KfxDoc, key: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let md = doc.fragments.get_single(&Sym::new("$490")).unwrap();
    for cat in md
        .value
        .as_struct()
        .unwrap()
        .get("$491")
        .unwrap()
        .as_list()
        .unwrap()
    {
        let c = cat.as_struct().unwrap();
        if c.get("$495").and_then(Value::as_str) != Some("kindle_title_metadata") {
            continue;
        }
        for kv in c.get("$258").and_then(Value::as_list).into_iter().flatten() {
            let s = kv.as_struct().unwrap();
            if s.get("$492").and_then(Value::as_str) == Some(key) {
                out.push(s.get("$307").unwrap().clone());
            }
        }
    }
    out
}

fn title_md_str(doc: &KfxDoc, key: &str) -> Vec<String> {
    title_md(doc, key)
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

/// A page: its label, element id and offset.
type Page = (String, i64, i64);

/// The book's page list: its name and pages, `None` when it has none.
fn page_list(doc: &KfxDoc) -> Option<(String, Vec<Page>)> {
    let nav = doc.fragments.get_single(&Sym::new("$389"))?;
    for book_nav in nav.value.as_list()? {
        for c in book_nav.as_struct()?.get("$392")?.as_list()? {
            let c = c.unannotated().as_struct()?;
            if c.get("$235").and_then(Value::as_sym).map(Sym::as_str) != Some("$237") {
                continue;
            }
            let name = c.get("$239")?.as_sym()?.as_str().to_owned();
            let pages = c
                .get("$247")?
                .as_list()?
                .iter()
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
            return Some((name, pages));
        }
    }
    None
}

/// The KFX with its page list taken out: what the built-in converter writes for a book without
/// one of its own (it generates with approximate pages off).
fn without_page_list(bytes: &[u8]) -> Vec<u8> {
    let mut doc = read_kfx(bytes).unwrap();
    let nav = doc.fragments.get_single_mut(&Sym::new("$389")).unwrap();
    for book_nav in nav.value.as_list_mut().unwrap() {
        let containers = book_nav
            .as_struct_mut()
            .unwrap()
            .get_mut("$392")
            .unwrap()
            .as_list_mut()
            .unwrap();
        containers.retain(|c| {
            c.unannotated()
                .as_struct()
                .and_then(|s| s.get("$235"))
                .and_then(Value::as_sym)
                .map(Sym::as_str)
                != Some("$237")
        });
    }
    let out = write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap();
    assert!(page_list(&read_kfx(&out).unwrap()).is_none());
    out
}

#[test]
fn kfx_to_kfx_output_reads_back_with_the_same_text() {
    for (name, bytes) in goldens() {
        let out = kfx_to_kfx(&bytes, &ConvertOptions::default()).unwrap();
        let doc = read_kfx(&out.bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (want_runs, want_end) = deckle_kfx::text::content_runs(&bytes).unwrap();
        let (runs, end) = deckle_kfx::text::content_runs(&out.bytes).unwrap();
        assert_eq!(end, want_end, "{name}: length");
        assert_eq!(runs.len(), want_runs.len(), "{name}: runs");
        for (a, b) in runs.iter().zip(&want_runs) {
            assert_eq!((a.pid, &a.text), (b.pid, &b.text), "{name}");
        }
        let firsts = deckle_kfx::text::section_first_runs(&out.bytes).unwrap();
        let want: Vec<_> = deckle_kfx::text::section_first_runs(&bytes)
            .unwrap()
            .into_iter()
            .map(|r| (r.pid, r.text))
            .collect();
        let got: Vec<_> = firsts.into_iter().map(|r| (r.pid, r.text)).collect();
        assert_eq!(got, want, "{name}: section first runs");
        // The identifiers are this conversion's: the container id, and the asset id, which
        // Word Wise names as `acr`.
        assert_ne!(
            doc.container_id,
            read_kfx(&bytes).unwrap().container_id,
            "{name}"
        );
        assert_eq!(out.asset_id, doc.container_id, "{name}");
        assert_eq!(
            title_md_str(&doc, "asset_id"),
            [doc.container_id.as_str()],
            "{name}"
        );
        assert_eq!(
            doc.creator,
            deckle_kfx::convert::default_creator(),
            "{name}"
        );
        assert_eq!(out.pages, None, "{name}");
    }
}

#[test]
fn kfx_to_kfx_sets_the_metadata_it_is_asked_for() {
    let asin = deckle_kfx::metadata::generate_asin(b"urn:test:kfxgen");
    let opts = ConvertOptions {
        cde_type: CdeType::Ebok,
        asin: Some(asin.clone()),
        title: Some("Ein Titel".into()),
        authors: Some(vec!["Ann Writer".into(), "Bo Second".into()]),
        language: Some("de".into()),
        container_id: Some("CR!TESTTESTTESTTESTTESTTESTTEST".into()),
        ..ConvertOptions::default()
    };
    for (name, bytes) in goldens() {
        let out = kfx_to_kfx(&bytes, &opts).unwrap();
        let doc = read_kfx(&out.bytes).unwrap();
        assert_eq!(title_md_str(&doc, "title"), ["Ein Titel"], "{name}");
        assert_eq!(
            title_md_str(&doc, "author"),
            ["Writer, Ann", "Second, Bo"],
            "{name}"
        );
        assert_eq!(title_md_str(&doc, "language"), ["de"], "{name}");
        assert_eq!(title_md_str(&doc, "cde_content_type"), ["EBOK"], "{name}");
        assert_eq!(title_md_str(&doc, "ASIN"), [asin.as_str()], "{name}");
        assert_eq!(title_md_str(&doc, "content_id"), [asin.as_str()], "{name}");
        assert_eq!(
            doc.container_id, "CR!TESTTESTTESTTESTTESTTESTTEST",
            "{name}"
        );
        assert_eq!(out.asset_id, doc.container_id, "{name}");
    }
}

/// A book without a page list gains one where kfxgen itself puts its approximate pages, and a
/// book with a page list keeps it.
#[test]
fn kfx_to_kfx_adds_pages_where_kfxgen_puts_them() {
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    for (name, bytes) in goldens() {
        let (list, want) = page_list(&read_kfx(&bytes).unwrap()).unwrap();
        assert_eq!(list, "APPROXIMATE_PAGE_LIST", "{name}");
        // Its own page list is kept as it is.
        let kept = kfx_to_kfx(&bytes, &opts).unwrap();
        assert_eq!(kept.pages, Some(want.len() as u32), "{name}");
        let (_, got) = page_list(&read_kfx(&kept.bytes).unwrap()).unwrap();
        assert_eq!(got, want, "{name}: kept");
        // Without one, the pages made are kfxgen's.
        let out = kfx_to_kfx(&without_page_list(&bytes), &opts).unwrap();
        assert_eq!(out.pages, Some(want.len() as u32), "{name}");
        let (list, got) = page_list(&read_kfx(&out.bytes).unwrap()).unwrap();
        assert_eq!(list, "APPROXIMATE_PAGE_LIST", "{name}");
        assert_eq!(got, want, "{name}: made");
    }
}

/// The same check on kfxgen's output for every model fixture, books of up to 40 pages. The ones
/// with the EPUB's own page list keep it.
///
/// Three books get the same pages in the same elements, but some at another offset there.
/// `add_approximate_pages` moves a page back to the start of its word by reading the element's
/// text from its start, where kfxgen reads it from the start of the position-map entry: an
/// element that pictures or tate-chu-yoko split into several entries (`inline_pictures`,
/// `vertical_page`: one to three characters apart) or whose entry kfxgen gives no text
/// (`tcy_notes`, a tate-chu-yoko of 4,096 characters without a space: the element's start,
/// against kfxgen's 1,846 characters in).
#[test]
fn kfx_to_kfx_pages_match_kfxgen_on_every_model() {
    const OFFSETS_DIFFER: [&str; 3] = ["inline_pictures", "tcy_notes", "vertical_page"];
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let (mut made, mut own) = (0, 0);
    for (name, bytes) in model_outputs() {
        let Some((list, want)) = page_list(&read_kfx(&bytes).unwrap()) else {
            continue;
        };
        if list == "APPROXIMATE_PAGE_LIST" {
            let out = kfx_to_kfx(&without_page_list(&bytes), &opts).unwrap();
            let (_, got) = page_list(&read_kfx(&out.bytes).unwrap()).unwrap();
            assert_eq!(out.pages, Some(want.len() as u32), "{name}");
            if OFFSETS_DIFFER.contains(&name.as_str()) {
                assert_ne!(got, want, "{name} now matches: take it off the list");
                let elements =
                    |p: &[Page]| p.iter().map(|p| (p.0.clone(), p.1)).collect::<Vec<_>>();
                assert_eq!(elements(&got), elements(&want), "{name}");
            } else {
                assert_eq!(got, want, "{name}");
            }
            made += 1;
        } else {
            let out = kfx_to_kfx(&bytes, &opts).unwrap();
            let (got_list, got) = page_list(&read_kfx(&out.bytes).unwrap()).unwrap();
            assert_eq!((got_list, got), (list, want), "{name}: own page list");
            own += 1;
        }
    }
    assert!(made > 100 && own >= 3, "{made} made, {own} own");
}

/// Finishing a finished book again changes nothing but its identifiers.
#[test]
fn kfx_to_kfx_twice_changes_only_the_container_id() {
    let opts = ConvertOptions {
        cde_type: CdeType::Ebok,
        asin: Some(deckle_kfx::metadata::generate_asin(b"urn:test:twice")),
        title: Some("Twice".into()),
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    for (name, bytes) in goldens() {
        let first = kfx_to_kfx(&without_page_list(&bytes), &opts).unwrap();
        let id = read_kfx(&first.bytes).unwrap().container_id;
        let again = kfx_to_kfx(&first.bytes, &opts).unwrap();
        let other = read_kfx(&again.bytes).unwrap().container_id;
        assert_ne!(other, id, "{name}: a new container id");
        assert_eq!(again.asset_id, other, "{name}");
        assert_eq!(again.pages, first.pages, "{name}");
        // Given the first id back, the bytes are the first conversion's.
        let same_id = ConvertOptions {
            container_id: Some(id.clone()),
            ..opts.clone()
        };
        let back = kfx_to_kfx(&again.bytes, &same_id).unwrap();
        assert!(back.bytes == first.bytes, "{name}: bytes differ");
        let back = kfx_to_kfx(&first.bytes, &same_id).unwrap();
        assert!(back.bytes == first.bytes, "{name}: bytes differ");
    }
}

/// A damaged file gives an error, never a panic: the queue keeps the KFX on disk between
/// preparing a book and sending it.
#[test]
fn kfx_to_kfx_refuses_a_damaged_file() {
    let (_, bytes) = goldens().into_iter().max_by_key(|(_, b)| b.len()).unwrap();
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    for i in 0..20 {
        let cut = bytes.len() * i / 20;
        assert!(kfx_to_kfx(&bytes[..cut], &opts).is_err(), "cut at {cut}");
    }
    assert!(kfx_to_kfx(b"", &opts).is_err());
    assert!(kfx_to_kfx(b"PK\x03\x04 not a kfx", &opts).is_err());
    // Flipped bytes may convert or not; either way, no panic.
    for at in [
        7,
        12,
        20,
        64,
        200,
        bytes.len() / 3,
        bytes.len() / 2,
        bytes.len() - 9,
    ] {
        let mut bad = bytes.clone();
        bad[at] ^= 0x5a;
        let _ = kfx_to_kfx(&bad, &opts);
    }
}
