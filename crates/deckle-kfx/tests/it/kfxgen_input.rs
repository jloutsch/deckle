// SPDX-License-Identifier: GPL-3.0-or-later
//! kfxgen's KFX goes through our reader and writer unchanged (native KFX design, Risks:
//! container framing), and the text reader X-Ray and Word Wise use can read it.
use deckle_kfx::container::{KfxDoc, WriteOptions, read_kfx, write_kfx, write_kfx_owned};
use deckle_kfx::convert::{CdeType, ConvertOptions, kfx_to_kfx};
use deckle_kfx::ion::{Sym, Value};
use std::collections::{HashMap, HashSet};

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
/// One book, `tcy_notes`, gets the same pages in the same elements, two at another offset there.
/// Its tate-chu-yoko element (eid 1006) holds 4,096 characters with no space as `$145` text.
/// `add_approximate_pages` reads that text, as kfxlib reads a chunk's text, and moves the page
/// back to the start of the word: the element's start. kfxgen gives that entry no text and
/// leaves the page where the count put it, 1,846 (and 1,449) characters in.
#[test]
fn kfx_to_kfx_pages_match_kfxgen_on_every_model() {
    const OFFSETS_DIFFER: [&str; 1] = ["tcy_notes"];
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

/// Each text element's characters by offset in the element, `None` where an inline item (a
/// picture, a tate-chu-yoko) takes an offset: from `$145` text, or from the strings of a `$146`
/// list that holds text and inline items.
fn element_texts(doc: &KfxDoc) -> HashMap<i64, Vec<Option<char>>> {
    let mut contents: HashMap<String, Vec<String>> = HashMap::new();
    for f in doc.fragments.all(&Sym::new("$145")) {
        let list = f.value.as_struct().and_then(|s| s.get("$146"));
        if let (Some(fid), Some(list)) = (&f.fid, list.and_then(Value::as_list)) {
            let strings = list.iter().filter_map(|v| Some(v.as_str()?.to_owned()));
            contents.insert(fid.as_str().to_owned(), strings.collect());
        }
    }
    fn walk(
        v: &Value,
        contents: &HashMap<String, Vec<String>>,
        out: &mut HashMap<i64, Vec<Option<char>>>,
    ) {
        match v.unannotated() {
            Value::List(items) => items.iter().for_each(|i| walk(i, contents, out)),
            Value::Struct(s) => {
                if let Some(eid) = s.get("$155").and_then(Value::as_int) {
                    let text = match (s.get("$145"), s.get("$146").and_then(Value::as_list)) {
                        (Some(Value::String(t)), _) => Some(t.chars().map(Some).collect()),
                        (Some(Value::Struct(r)), _) => {
                            let name = r.get("name").and_then(Value::as_sym).unwrap();
                            let i = r.get("$403").and_then(Value::as_int).unwrap() as usize;
                            Some(contents[name.as_str()][i].chars().map(Some).collect())
                        }
                        (None, Some(list)) if list.iter().any(|i| i.as_str().is_some()) => Some(
                            list.iter()
                                .flat_map(|i| match i.as_str() {
                                    Some(t) => t.chars().map(Some).collect(),
                                    None => vec![None],
                                })
                                .collect(),
                        ),
                        _ => None,
                    };
                    if let Some(t) = text {
                        out.entry(eid).or_insert(t);
                    }
                }
                for (_, fv) in s.iter() {
                    walk(fv, contents, out);
                }
            }
            _ => {}
        }
    }
    let mut out = HashMap::new();
    for f in doc.fragments.all(&Sym::new("$259")) {
        walk(&f.value, &contents, &mut out);
    }
    out
}

/// Every character of every text element the position map names is in a run, and each run's
/// character at `pid + k` is the one the position map puts there: the entry at or before that
/// position names the element and (with `$143`) the offset in it.
fn check_runs_against_position_map(name: &str, bytes: &[u8]) {
    let doc = read_kfx(bytes).unwrap();
    let texts = element_texts(&doc);
    let entries: Vec<(i64, i64, i64)> = doc
        .fragments
        .get_single(&Sym::new("$265"))
        .unwrap()
        .value
        .as_list()
        .unwrap()
        .iter()
        .map(|e| {
            let s = e.as_struct().unwrap();
            let int = |k| s.get(k).and_then(Value::as_int).unwrap_or(0);
            (int("$184"), int("$185"), int("$143"))
        })
        .collect();
    let (runs, _) = deckle_kfx::text::content_runs(bytes).unwrap();
    let mut found = 0;
    for run in &runs {
        for (k, ch) in run.text.chars().enumerate() {
            let p = run.pid + k as i64;
            let (pid, eid, at) = entries[entries.partition_point(|e| e.0 <= p) - 1];
            let want = texts
                .get(&eid)
                .and_then(|t| t.get((at + p - pid) as usize))
                .copied()
                .flatten();
            assert_eq!(want, Some(ch), "{name}: position {p}");
            found += 1;
        }
    }
    let named: HashSet<i64> = entries.iter().map(|e| e.1).collect();
    let held: usize = (texts.iter())
        .filter(|(eid, _)| named.contains(eid))
        .map(|(_, t)| t.iter().flatten().count())
        .sum();
    assert_eq!(found, held, "{name}: characters in runs");
}

/// kfxgen writes a paragraph holding inline pictures or tate-chu-yoko as a `$146` list of its
/// strings and those items, with no `$145`: its text is read too, at the positions the
/// position map gives it.
#[test]
fn content_runs_read_every_text_where_the_position_map_puts_it() {
    let mut inline = 0;
    for (name, bytes) in model_outputs().into_iter().chain(goldens()) {
        check_runs_against_position_map(&name, &bytes);
        let has_inline = has_inline_text(&read_kfx(&bytes).unwrap());
        inline += usize::from(has_inline);
    }
    assert!(inline >= 15, "{inline} books with text in a $146 list");
    // Previewer's KFX holds no text this way, and reads as before.
    for f in [
        "deckle-mini-pdoc.golden.kfx",
        "deckle-mini-pdoc-nopages.golden.kfx",
        "deckle-mini-ebok.golden.kfx",
    ] {
        let bytes = std::fs::read(deckle_kfx::fixtures::path(f)).unwrap();
        check_runs_against_position_map(f, &bytes);
        assert!(!has_inline_text(&read_kfx(&bytes).unwrap()), "{f}");
    }
}

/// Whether a storyline element holds text as strings of a `$146` list, with no `$145`.
fn has_inline_text(doc: &KfxDoc) -> bool {
    fn any_inline(v: &Value) -> bool {
        match v.unannotated() {
            Value::List(items) => items.iter().any(any_inline),
            Value::Struct(s) => {
                (s.get("$145").is_none()
                    && s.get("$146")
                        .and_then(Value::as_list)
                        .is_some_and(|l| l.iter().any(|i| i.as_str().is_some())))
                    || s.iter().any(|(_, v)| any_inline(v))
            }
            _ => false,
        }
    }
    doc.fragments
        .all(&Sym::new("$259"))
        .any(|f| any_inline(&f.value))
}

/// A KFX that reads but lacks a fragment no book works without is refused, so the caller ships
/// its fallback: kfxgen writes each of these in every book.
#[test]
fn kfx_to_kfx_refuses_a_kfx_missing_a_fragment_a_book_needs() {
    let (_, bytes) = goldens()
        .into_iter()
        .find(|(n, _)| n == "with_cover.kfx")
        .unwrap();
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    // The error names the missing part in words, never by its fragment id: it reaches a row.
    for (ftype, what) in [
        ("$538", "document data"),
        ("$260", "sections"),
        ("$259", "storylines"),
        ("$264", "position map"),
        ("$265", "position id map"),
        ("$550", "location map"),
        ("$389", "navigation"),
    ] {
        let mut doc = read_kfx(&bytes).unwrap();
        doc.fragments.retain(|f| f.ftype.as_str() != ftype);
        let damaged = write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap();
        let err = kfx_to_kfx(&damaged, &opts).expect_err(ftype).to_string();
        assert!(
            err.ends_with(&format!("the KFX has no {what}")),
            "{ftype}: {err}"
        );
        assert!(!err.contains('$'), "{ftype}: {err}");
    }
}

/// The storyline element `pick` chooses, found anywhere in the `$259` fragments.
fn element_mut<'a>(
    doc: &'a mut KfxDoc,
    pick: &dyn Fn(&deckle_kfx::ion::Struct) -> bool,
) -> Option<&'a mut deckle_kfx::ion::Struct> {
    fn find<'a>(
        v: &'a mut Value,
        pick: &dyn Fn(&deckle_kfx::ion::Struct) -> bool,
    ) -> Option<&'a mut deckle_kfx::ion::Struct> {
        match v {
            Value::Annotated { value, .. } => find(value, pick),
            Value::List(items) => items.iter_mut().find_map(|i| find(i, pick)),
            Value::Struct(s) => {
                if pick(s) {
                    return Some(s);
                }
                s.0.iter_mut().find_map(|(_, v)| find(v, pick))
            }
            _ => None,
        }
    }
    doc.fragments
        .iter_mut()
        .filter(|f| f.ftype.as_str() == "$259")
        .find_map(|f| find(&mut f.value, pick))
}

/// The golden with every text its storylines take from `$145` written into the element's
/// `$146` list instead, and no `$145` left: the built-in converter writes a book this way when no
/// paragraph holds plain text (one whose paragraphs all hold an inline picture).
fn without_text_fragments(bytes: &[u8]) -> Vec<u8> {
    let mut doc = read_kfx(bytes).unwrap();
    let mut contents: HashMap<String, Vec<String>> = HashMap::new();
    for f in doc.fragments.all(&Sym::new("$145")) {
        let list = f
            .value
            .as_struct()
            .unwrap()
            .get("$146")
            .unwrap()
            .as_list()
            .unwrap();
        let strings = list.iter().map(|v| v.as_str().unwrap().to_owned());
        contents.insert(
            f.fid.clone().unwrap().as_str().to_owned(),
            strings.collect(),
        );
    }
    let has_text = |s: &deckle_kfx::ion::Struct| s.contains("$155") && s.contains("$145");
    while let Some(el) = element_mut(&mut doc, &has_text) {
        let r = el.remove("$145").unwrap();
        let r = r.as_struct().unwrap();
        let name = r.get("name").unwrap().as_sym().unwrap().as_str().to_owned();
        let text = &contents[&name][r.get("$403").unwrap().as_int().unwrap() as usize];
        el.insert("$146", Value::List(vec![Value::String(text.clone())]));
    }
    doc.fragments.retain(|f| f.ftype.as_str() != "$145");
    write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap()
}

/// A book with no `$145` finishes, its text read from the `$146` lists at the same positions.
#[test]
fn kfx_to_kfx_finishes_a_book_without_text_fragments() {
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    for (name, bytes) in goldens() {
        let crafted = without_text_fragments(&without_page_list(&bytes));
        let out = kfx_to_kfx(&crafted, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (runs, end) = deckle_kfx::text::content_runs(&out.bytes).unwrap();
        let (want, want_end) = deckle_kfx::text::content_runs(&bytes).unwrap();
        assert_eq!(runs, want, "{name}");
        assert_eq!(end, want_end, "{name}");
        let (_, pages) = page_list(&read_kfx(&out.bytes).unwrap()).unwrap();
        let (_, kfxgen) = page_list(&read_kfx(&bytes).unwrap()).unwrap();
        assert_eq!(pages, kfxgen, "{name}");
    }
}

/// `minimal.kfx` with its first text paragraph made `n` times "word " and an inline picture, as
/// the built-in converter writes a paragraph that holds pictures: a `$146` list, a position-map
/// entry for each string and picture.
fn paragraph_of_inline_pictures(n: i64) -> Vec<u8> {
    let bytes = std::fs::read(deckle_kfx::fixtures::kfxgen("golden/minimal.kfx")).unwrap();
    let mut doc = read_kfx(&without_page_list(&bytes)).unwrap();
    const FIRST_PICTURE: i64 = 1_000_000;
    let el = element_mut(&mut doc, &|s| s.contains("$155") && s.contains("$145")).unwrap();
    let eid = el.get("$155").unwrap().as_int().unwrap();
    el.remove("$145");
    let mut items = Vec::new();
    for k in 0..n {
        items.push(Value::string("word "));
        let mut pic = deckle_kfx::ion::Struct::new();
        pic.insert("$155", Value::Int(FIRST_PICTURE + k));
        pic.insert("$159", Value::sym("$271"));
        items.push(Value::Struct(pic));
    }
    el.insert("$146", Value::List(items));
    let entry = |pid: i64, eid: i64, at: i64| {
        let mut s = deckle_kfx::ion::Struct::new();
        s.insert("$184", Value::Int(pid));
        s.insert("$185", Value::Int(eid));
        if at != 0 {
            s.insert("$143", Value::Int(at));
        }
        Value::Struct(s)
    };
    let map = doc.fragments.get_single_mut(&Sym::new("$265")).unwrap();
    let entries = map.value.as_list_mut().unwrap();
    let i = entries
        .iter()
        .position(|e| e.as_struct().unwrap().get("$185").unwrap().as_int() == Some(eid))
        .unwrap();
    let pid = |e: &Value| {
        e.as_struct()
            .unwrap()
            .get("$184")
            .unwrap()
            .as_int()
            .unwrap()
    };
    let start = pid(&entries[i]);
    let shift = 6 * n - (pid(&entries[i + 1]) - start);
    for e in &mut entries[i + 1..] {
        let p = pid(e);
        e.as_struct_mut()
            .unwrap()
            .insert("$184", Value::Int(p + shift));
    }
    let mut made = Vec::new();
    for k in 0..n {
        let p = start + 6 * k;
        made.push(entry(p, eid, 6 * k));
        made.push(entry(p + 5, eid, 6 * k + 5));
        made.push(entry(p + 5, FIRST_PICTURE + k, 0));
    }
    entries.splice(i..=i, made);
    let sections = doc.fragments.get_single_mut(&Sym::new("$264")).unwrap();
    for section in sections.value.as_list_mut().unwrap() {
        let eids = section.as_struct_mut().unwrap().get_mut("$181").unwrap();
        let eids = eids.as_list_mut().unwrap();
        if let Some(at) = eids.iter().position(|e| e.as_int() == Some(eid)) {
            let pictures = (0..n).map(|k| Value::Int(FIRST_PICTURE + k));
            eids.splice(at + 1..at + 1, pictures);
        }
    }
    write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap()
}

/// Every "word " of a paragraph of 2,000 inline pictures is a run where the position map puts it,
/// and the book finishes with its pages.
#[test]
fn a_paragraph_of_inline_pictures_is_read_and_finished() {
    let bytes = paragraph_of_inline_pictures(2_000);
    check_runs_against_position_map("2,000 pictures", &bytes);
    let (runs, _) = deckle_kfx::text::content_runs(&bytes).unwrap();
    assert!(runs.iter().filter(|r| r.text == "word ").count() == 2_000);
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let out = kfx_to_kfx(&bytes, &opts).unwrap();
    assert!(out.pages.is_some_and(|p| p > 3), "{:?}", out.pages);
    check_runs_against_position_map("2,000 pictures, finished", &out.bytes);
}

/// Reading a paragraph takes time in proportion to its pictures, not their square: 128,000
/// took 27 s to finish when each position-map entry looked through the paragraph's strings.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_paragraph_of_128000_inline_pictures_is_read_in_linear_time() {
    let bytes = paragraph_of_inline_pictures(128_000);
    let limit = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    let (runs, _) = deckle_kfx::text::content_runs(&bytes).unwrap();
    let read = start.elapsed();
    assert_eq!(runs.iter().filter(|r| r.text == "word ").count(), 128_000);
    let opts = ConvertOptions {
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let start = std::time::Instant::now();
    kfx_to_kfx(&bytes, &opts).unwrap();
    let finished = start.elapsed();
    eprintln!("128,000 inline pictures: content_runs {read:?}, kfx_to_kfx {finished:?}");
    assert!(read < limit && finished < limit, "{read:?}, {finished:?}");
}
