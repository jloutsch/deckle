// SPDX-License-Identifier: GPL-3.0-only
//! The chapters (plan Task 21): kfxgen's per-file loop and chapter assembly
//! (`extract_chapters_from_oeb`, `_assemble_chapters_by_coordinate`) against the assembly dump
//! (`convert/<name>/assembly.json.gz`, A): one record per pass, the files right before
//! assembly and the chapters right before the title-page step. Plan Task 22: the contents
//! page and the title page, which make the model's `chapters` of those.

use deckle_kfx::fixtures;
use deckle_kfxgen::book::{Book, read_book};
use deckle_kfxgen::convert::{
    CalibreOpf, Chapter, ConvertOptions, Error, Serials, SpineItem, TocEntry, assemble,
    listing_without_contents, replace_title_page, spine_items, split_by_writing_mode,
};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::convert_args::sources;
use crate::convert_support::{dump, model_diff};
use crate::convert_toc::book_of;

fn s(v: &str) -> PyValue {
    PyValue::Str(v.to_owned())
}

/// A's records, one per pass.
fn records(name: &str) -> Vec<PyValue> {
    match dump(name, "assembly.json.gz") {
        PyValue::List(r) => r,
        other => panic!("{name}: no list of passes: {other:?}"),
    }
}

/// The contents entries kfxgen assembled with (T's, after respelling).
fn entries_of(name: &str) -> Vec<TocEntry> {
    dump(name, "toc.json.gz")
        .get("toc_entries")
        .and_then(PyValue::as_list)
        .unwrap()
        .iter()
        .map(|e| TocEntry {
            title: e.get("title").and_then(PyValue::as_str).unwrap().to_owned(),
            href: e.get("href").and_then(PyValue::as_str).unwrap().to_owned(),
            level: e.get("level").and_then(PyValue::as_int).unwrap() as usize,
        })
        .collect()
}

fn entries_py(entries: &[TocEntry]) -> PyValue {
    PyValue::List(
        entries
            .iter()
            .map(|e| {
                PyValue::Dict(vec![
                    (s("title"), s(&e.title)),
                    (s("href"), s(&e.href)),
                    (s("level"), PyValue::Int(e.level as i64)),
                ])
            })
            .collect(),
    )
}

fn items_py(items: &[SpineItem]) -> PyValue {
    PyValue::List(items.iter().map(SpineItem::to_py).collect())
}

fn chapters_py(chapters: &[Chapter]) -> PyValue {
    PyValue::List(chapters.iter().map(Chapter::to_py).collect())
}

/// A record's files as kfxgen handed them to assembly.
fn items_of(record: &PyValue) -> Vec<SpineItem> {
    record
        .get("spine_items_ordered")
        .and_then(PyValue::as_list)
        .unwrap()
        .iter()
        .map(|i| SpineItem::from_py(i).unwrap_or_else(|| panic!("not a spine item: {i:?}")))
        .collect()
}

/// For every source and each of its passes, assembly of the files kfxgen assembled gives the
/// chapters kfxgen had right before its title-page step.
#[test]
fn assembly_matches_the_dump() {
    let names = sources();
    assert_eq!(names.len(), 71, "the source fixtures");
    let mut failures = Vec::new();
    let mut chapters = 0;
    for name in &names {
        let entries = entries_of(name);
        for (p, record) in records(name).iter().enumerate() {
            let cover = record.get("cover_href").and_then(PyValue::as_str);
            let got = assemble(items_of(record), &entries, cover, &mut Vec::new()).unwrap();
            chapters += got.len();
            for d in model_diff(&chapters_py(&got), record.get("chapters").unwrap()) {
                failures.push(format!("{name} pass {p} chapters{d}"));
            }
        }
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    assert!(failures.is_empty(), "{} differences", failures.len());
    assert!(chapters > 150, "{chapters} chapters compared");
}

/// For every source, the per-file loop over the book gives the files kfxgen handed assembly,
/// on each pass recorded (the second with `keep_nav_listings`), and the contents entries it
/// assembled with. The serials run on across the passes, as kfxgen's counters do.
#[test]
fn the_per_file_loop_feeds_assembly_what_python_fed_it() {
    let mut failures = Vec::new();
    let mut second_passes = 0;
    for name in &sources() {
        let mut book = read_book(&fixtures::kfxgen(&format!("sources/{name}.epub")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        second_passes += compare_per_file_loop(name, &mut book, &mut failures);
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    assert!(failures.is_empty(), "{} differences", failures.len());
    assert_eq!(
        second_passes, 3,
        "listing_rerun, refused_selector and wide_inline_blocks"
    );
}

/// The per-file loop over `book`, source `name`, on each pass recorded, against the files and
/// contents entries kfxgen handed assembly; how many second passes it compared.
pub(crate) fn compare_per_file_loop(
    name: &str,
    book: &mut Book,
    failures: &mut Vec<String>,
) -> usize {
    let opf = CalibreOpf::new(book).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut serials = Serials::default();
    let want_entries = entries_py(&entries_of(name));
    let mut second_passes = 0;
    for (p, record) in records(name).iter().enumerate() {
        second_passes += p;
        let got = spine_items(
            book,
            &opf,
            &ConvertOptions::default(),
            &mut serials,
            p == 1,
            &mut Vec::new(),
        );
        let (items, entries) = match got {
            Ok(got) => got,
            Err(e) => {
                failures.push(format!("{name} pass {p}: {e}"));
                continue;
            }
        };
        let want = record.get("spine_items_ordered").unwrap();
        for d in model_diff(&items_py(&items), want) {
            failures.push(format!("{name} pass {p} spine_items_ordered{d}"));
        }
        for d in model_diff(&entries_py(&entries), &want_entries) {
            failures.push(format!("{name} pass {p} toc_entries{d}"));
        }
    }
    second_passes
}

const XHTML: &str = "application/xhtml+xml";

/// An EPUB 2 book of the pages `files` (name, body content or a whole `<body>`), in that spine
/// order, each linking the stylesheet `css`, and no contents.
fn book_of_pages(files: &[(&str, &str)], css: &str) -> (Book, CalibreOpf) {
    let mut items = String::from(r#"<item id="css" href="s.css" media-type="text/css"/>"#);
    let mut spine = String::new();
    for (i, (name, _)) in files.iter().enumerate() {
        items += &format!(r#"<item id="f{i}" href="{name}" media-type="{XHTML}"/>"#);
        spine += &format!(r#"<itemref idref="f{i}"/>"#);
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
    );
    let pages: Vec<String> = files
        .iter()
        .map(|(_, body)| {
            let body = if body.starts_with("<body") {
                body.to_string()
            } else {
                format!("<body>{body}</body>")
            };
            format!(
                r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><link rel="stylesheet" type="text/css" href="s.css"/></head>{body}</html>"#
            )
        })
        .collect();
    let mut zipped: Vec<(&str, &[u8])> = vec![("s.css", css.as_bytes())];
    for ((name, _), page) in files.iter().zip(&pages) {
        zipped.push((name, page.as_bytes()));
    }
    book_of(&opf, &zipped)
}

fn run(book: &mut Book, opf: &CalibreOpf) -> Result<(Vec<SpineItem>, Vec<TocEntry>), Error> {
    spine_items(
        book,
        opf,
        &ConvertOptions::default(),
        &mut Serials::default(),
        false,
        &mut Vec::new(),
    )
}

/// A book none of whose files shows a word is refused as showing nothing, as kfxgen raises
/// `ValueError` there; so is one whose only shown file kfxgen raises on.
#[test]
fn a_book_that_shows_nothing_is_an_error() {
    let (mut book, opf) =
        book_of_pages(&[("a.xhtml", r#"<div id="e"></div>"#), ("b.xhtml", "")], "");
    assert!(matches!(run(&mut book, &opf), Err(Error::NoContent)));
    let (mut book, opf) = book_of_pages(
        &[
            ("a.xhtml", "<p> </p>"),
            ("b.xhtml", r#"<p class="a">x</p>"#),
        ],
        ".a { text-align: 5px }",
    );
    assert!(matches!(run(&mut book, &opf), Err(Error::NoContent)));
}

/// What stops a file goes where kfxgen's `try` round each file sends it: what kfxgen raises
/// on leaves that file out and keeps the rest; a refusal by name stops the book.
#[test]
fn a_file_kfxgen_raises_on_is_left_out_and_a_refusal_stops_the_book() {
    let (mut book, opf) = book_of_pages(
        &[
            ("a.xhtml", "<p>One.</p>"),
            ("b.xhtml", r#"<p class="a">x</p>"#),
            ("c.xhtml", "<p>Three.</p>"),
        ],
        ".a { text-align: 5px }",
    );
    let (items, _) = run(&mut book, &opf).unwrap();
    let hrefs: Vec<&str> = items.iter().map(|i| i.href.as_str()).collect();
    assert_eq!(hrefs, ["a.xhtml", "c.xhtml"]);

    let math = r#"<p>x</p><math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#;
    let (mut book, opf) = book_of_pages(&[("a.xhtml", "<p>One.</p>"), ("b.xhtml", math)], "");
    match run(&mut book, &opf) {
        Err(Error::Unsupported { file, .. }) => assert_eq!(file, "b.xhtml"),
        other => panic!("{:?}", other.map(|(i, _)| i.len())),
    }
}

/// What a file kfxgen raises on and leaves out wrote as text does not count in the warnings.
#[test]
fn a_file_left_out_does_not_count_its_text_in_the_warnings() {
    let m = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" alttext="x"><mi>x</mi></math>"#;
    let img = r#"<img src="data:image/png;base64,AAAA" alt="map"/>"#;
    let (mut book, opf) = book_of_pages(
        &[
            ("a.xhtml", "<p>One.</p>"),
            ("b.xhtml", &format!(r#"<p class="a">{m}{img}</p>"#)),
        ],
        ".a { text-align: 5px }",
    );
    let opts = ConvertOptions {
        unsupported_as_text: true,
        ..ConvertOptions::default()
    };
    let mut warnings = Vec::new();
    let (items, _) = spine_items(
        &mut book,
        &opf,
        &opts,
        &mut Serials::default(),
        false,
        &mut warnings,
    )
    .unwrap();
    assert_eq!(items.len(), 1);
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("math written") || w.contains("alt text")),
        "{warnings:?}"
    );
}

/// A block-level `data:` `<img>` written as its alt text is a text paragraph with no picture
/// fields; with no alt it is no block at all. Both count in the warning.
#[test]
fn a_block_level_data_picture_is_a_text_paragraph_or_nothing() {
    let (mut book, opf) = book_of_pages(
        &[(
            "a.xhtml",
            r#"<p>One.</p><img src="data:image/png;base64,AAAA" alt=" a   map "/><img src="data:image/png;base64,AAAA"/><p>Two.</p>"#,
        )],
        "",
    );
    let opts = ConvertOptions {
        unsupported_as_text: true,
        ..ConvertOptions::default()
    };
    let mut warnings = Vec::new();
    let (items, _) = spine_items(
        &mut book,
        &opf,
        &opts,
        &mut Serials::default(),
        false,
        &mut warnings,
    )
    .unwrap();
    let blocks: Vec<PyValue> = items[0].blocks.iter().map(|b| b.to_py()).collect();
    let texts: Vec<&str> = blocks
        .iter()
        .map(|b| b.get("text").and_then(PyValue::as_str).unwrap())
        .collect();
    assert_eq!(texts, ["One.", "a map", "Two."]);
    for key in ["picture_align", "picture_block"] {
        assert!(blocks[1].get(key).is_none(), "{key}");
    }
    assert!(
        warnings.contains(
            &"pictures with data: addresses written as their alt text in 2 places".to_owned()
        ),
        "{warnings:?}"
    );
}

fn strings(v: Option<&PyValue>) -> Vec<String> {
    v.and_then(PyValue::as_list)
        .unwrap_or(&[])
        .iter()
        .map(|i| i.as_str().unwrap().to_owned())
        .collect()
}

/// The keys of a file that shows nothing (its own and its ids') and of the ids ending a file go
/// first on the next shown file's first block, offset 0, and leave the file they end; with no
/// shown file after them, on the book's last block, at the end of its text. Calibre's own
/// contents page is left out.
#[test]
fn keys_of_what_shows_nothing_go_to_the_next_shown_block() {
    let (mut book, opf) = book_of_pages(
        &[
            ("a.xhtml", r#"<p>One.</p><p><a id="t"></a></p>"#),
            ("b.xhtml", r#"<div id="e"><a name="n"></a></div>"#),
            ("c.xhtml", "<p>Three.</p>"),
            ("d.xhtml", r#"<div id="z"></div>"#),
        ],
        "",
    );
    let (items, _) = run(&mut book, &opf).unwrap();
    let hrefs: Vec<&str> = items.iter().map(|i| i.href.as_str()).collect();
    assert_eq!(hrefs, ["a.xhtml", "c.xhtml"]);
    let a = items[0].blocks[0].to_py();
    assert_eq!(strings(a.get("anchor_keys")), ["a.xhtml"]);
    assert!(items[0].trailing_ids.contains("t"));
    let c = items[1].blocks[0].to_py();
    assert_eq!(
        strings(c.get("anchor_keys")),
        [
            "a.xhtml#t",
            "b.xhtml",
            "b.xhtml#e",
            "b.xhtml#n",
            "c.xhtml",
            "d.xhtml",
            "d.xhtml#z"
        ]
    );
    let offsets = c.get("anchor_offsets").unwrap();
    assert_eq!(offsets.get("b.xhtml#n"), Some(&PyValue::Int(0)));
    // "Three." is six characters long.
    assert_eq!(offsets.get("d.xhtml#z"), Some(&PyValue::Int(6)));

    let (mut book, opf) = book_of_pages(
        &[
            (
                "toc.xhtml",
                r#"<body id="calibre_generated_inline_toc"><p>Listed.</p></body>"#,
            ),
            ("a.xhtml", "<p>One.</p>"),
        ],
        "",
    );
    let (items, _) = run(&mut book, &opf).unwrap();
    let hrefs: Vec<&str> = items.iter().map(|i| i.href.as_str()).collect();
    assert_eq!(hrefs, ["a.xhtml"]);
}

/// A file whose conversion spends its budget is refused, named, with a message that says what
/// the budget counts (not only CSS): a table whose `<col span>`s add up to two million column
/// widths, each charged before it is made.
#[test]
fn a_file_past_its_budget_is_refused_by_name() {
    let body = format!(
        "<table>{}<tr><td>x</td></tr></table>",
        r#"<col span="1000"/>"#.repeat(2_000)
    );
    let (mut book, opf) = book_of_pages(&[("a.xhtml", "<p>One.</p>"), ("b.xhtml", &body)], "");
    let start = std::time::Instant::now();
    let r = run(&mut book, &opf);
    match r {
        Err(Error::TooLarge { what }) => assert!(
            what.starts_with("b.xhtml: converting this file copies or reads more than"),
            "{what}"
        ),
        other => panic!("{:?}", other.map(|(i, _)| i.len())),
    }
    assert!(start.elapsed() < crate::support::COST_LIMIT);
}

/// A block of `text`.
fn block(text: &str) -> PyValue {
    PyValue::Dict(vec![
        (s("text"), s(text)),
        (s("spans"), PyValue::List(Vec::new())),
        (s("anchor_ids"), PyValue::List(Vec::new())),
    ])
}

fn item(href: &str, blocks: Vec<PyValue>) -> SpineItem {
    let text: Vec<&str> = blocks
        .iter()
        .filter_map(|b| b.get("text").and_then(PyValue::as_str))
        .collect();
    SpineItem::from_py(&PyValue::Dict(vec![
        (s("href"), s(href)),
        (s("text"), s(&text.join("\n\n"))),
        (s("blocks"), PyValue::List(blocks)),
        (s("nav_listing_at"), PyValue::List(Vec::new())),
        (s("note_ids"), PyValue::Set(Vec::new())),
        (s("trailing_ids"), PyValue::Set(Vec::new())),
        (s("breaks_known"), PyValue::Bool(true)),
    ]))
    .unwrap()
}

fn titles_and_texts(chapters: &[Chapter]) -> Vec<(String, String)> {
    chapters
        .iter()
        .map(|c| {
            let py = c.to_py();
            let get = |k| py.get(k).and_then(PyValue::as_str).unwrap_or("").to_owned();
            (get("title"), get("text"))
        })
        .collect()
}

/// With no contents entry, each file that shows something is a chapter of its own: titled
/// by its opening heading, else "Section N" (N its place among the files), its title never
/// printed; a page of the cover alone is left out.
#[test]
fn files_are_chapters_when_no_entry_lands() {
    let cover = "\u{0}IMG\u{1}images/Cover.JPG\u{1}\u{0}";
    let mut heading = block("Chapter  One");
    if let PyValue::Dict(pairs) = &mut heading {
        pairs.push((s("heading"), PyValue::Bool(true)));
    }
    let items = vec![
        item("cover.xhtml", vec![block(cover)]),
        item("a.xhtml", vec![heading, block("Text.")]),
        item("b.xhtml", vec![block("More.")]),
    ];
    let entries = [TocEntry {
        title: "Gone".into(),
        href: "missing.xhtml".into(),
        level: 0,
    }];
    let got = assemble(items, &entries, Some("cover.jpg"), &mut Vec::new()).unwrap();
    assert_eq!(
        titles_and_texts(&got),
        [
            ("Chapter One".into(), "Chapter  One\n\nText.".into()),
            ("Section 3".into(), "More.".into()),
        ]
    );
    let first = got[0].to_py();
    let keys: Vec<&str> = match &first {
        PyValue::Dict(pairs) => pairs.iter().filter_map(|(k, _)| k.as_str()).collect(),
        _ => panic!(),
    };
    assert_eq!(
        keys,
        [
            "title",
            "text",
            "_from_spine",
            "_omit_title_heading",
            "blocks"
        ]
    );
}

/// kfxgen's `_spine_item`: a file of `(text, anchor ids)` blocks, the first a heading when
/// `heading` says so (by its place), and the ids that are notes.
fn notes_item(
    href: &str,
    blocks: &[(&str, &[&str])],
    heading: Option<usize>,
    notes: &[&str],
) -> SpineItem {
    let blocks: Vec<PyValue> = blocks
        .iter()
        .enumerate()
        .map(|(i, (text, ids))| {
            PyValue::Dict(vec![
                (s("text"), s(text)),
                (s("spans"), PyValue::List(Vec::new())),
                (s("block_style"), PyValue::None),
                (
                    s("anchor_ids"),
                    PyValue::List(ids.iter().map(|id| s(id)).collect()),
                ),
                (s("heading"), PyValue::Bool(heading == Some(i))),
            ])
        })
        .collect();
    let text: Vec<&str> = blocks
        .iter()
        .filter_map(|b| b.get("text").and_then(PyValue::as_str))
        .collect();
    SpineItem::from_py(&PyValue::Dict(vec![
        (s("href"), s(href)),
        (s("text"), s(&text.join("\n\n"))),
        (s("blocks"), PyValue::List(blocks)),
        (s("nav_listing_at"), PyValue::List(Vec::new())),
        (
            s("note_ids"),
            PyValue::Set(notes.iter().map(|n| s(n)).collect()),
        ),
        (s("trailing_ids"), PyValue::Set(Vec::new())),
        (s("breaks_known"), PyValue::Bool(true)),
    ]))
    .unwrap()
}

fn entry(title: &str, href: &str, level: usize) -> TocEntry {
    TocEntry {
        title: title.into(),
        href: href.into(),
        level,
    }
}

/// The last chapter's title and its `_omit_from_toc`, `_omit_title_heading` and `_from_spine`
/// (None when not set).
fn last_chapter(chapters: &[Chapter]) -> (String, [Option<bool>; 3]) {
    let py = chapters.last().unwrap().to_py();
    let flag = |k| match py.get(k) {
        Some(PyValue::Bool(b)) => Some(*b),
        _ => None,
    };
    (
        py.get("title")
            .and_then(PyValue::as_str)
            .unwrap_or("")
            .to_owned(),
        [
            flag("_omit_from_toc"),
            flag("_omit_title_heading"),
            flag("_from_spine"),
        ],
    )
}

/// kfxgen f76bcee's `TestATailFileListedOnlyByItsNotesIsListed._book`: a chapter, then a notes
/// file opening with `first` (a heading when it is "Notes"), which an entry names at note n1.
fn tail_notes_book(first: &str, note_ids: &[&str]) -> Vec<Chapter> {
    let heading = (first == "Notes").then_some(0);
    let items = vec![
        notes_item(
            "ch.xhtml",
            &[("Chapter", &["c"]), ("Claim 1.", &[])],
            None,
            &[],
        ),
        notes_item(
            "notes.xhtml",
            &[(first, &[]), ("1. Note 1 text.", &["n1"])],
            heading,
            note_ids,
        ),
    ];
    let entries = [
        entry("Chapter", "ch.xhtml#c", 0),
        entry("1", "notes.xhtml#n1", 0),
    ];
    assemble(items, &entries, None, &mut Vec::new()).unwrap()
}

/// kfxgen f76bcee's `_own_toc`: the notes file, headed "Notes", past a chapter, under the
/// book's own contents, `entries` (label, note id, level) after the chapter's.
fn own_toc(entries: &[(&str, &str, usize)]) -> (String, [Option<bool>; 3]) {
    let items = vec![
        notes_item("ch.xhtml", &[("Chapter", &["c"])], None, &[]),
        notes_item(
            "notes.xhtml",
            &[("Notes", &[]), ("1. N.", &["n1"]), ("2. N.", &["n2"])],
            Some(0),
            &["n1", "n2"],
        ),
    ];
    let mut toc = vec![entry("Chapter", "ch.xhtml#c", 0)];
    toc.extend(
        entries
            .iter()
            .map(|(t, n, lv)| entry(t, &format!("notes.xhtml#{n}"), *lv)),
    );
    last_chapter(&assemble(items, &toc, None, &mut Vec::new()).unwrap())
}

/// A notes file past the last entry kept, named by an entry at one of its notes (kfxgen
/// f76bcee, #860), is listed under its heading, which prints once, from its block.
#[test]
fn a_tail_notes_file_is_named_by_its_heading_and_listed() {
    let got = last_chapter(&tail_notes_book("Notes", &["n1"]));
    assert_eq!(got, ("Notes".into(), [None, Some(true), Some(true)]));
}

/// Under the book's own contents, an entry with one nested under it gives the file its label
/// ("Endnotes" over "Note 2"); the page's own heading prints.
#[test]
fn in_the_books_own_contents_a_parent_entry_gives_its_label() {
    let got = own_toc(&[("Endnotes", "n1", 0), ("Note 2", "n2", 1)]);
    assert_eq!(got, ("Endnotes".into(), [None, Some(true), None]));
}

/// Any other entry gives the heading: one entry per note, a lone child entry, a single flat
/// "Endnotes" entry, a child entry first (the entry after it is shallower).
#[test]
fn in_the_books_own_contents_any_other_entry_gives_the_heading() {
    let cases: [&[(&str, &str, usize)]; 4] = [
        &[("Note 1", "n1", 0), ("Note 2", "n2", 0)],
        &[("1", "n1", 1)],
        &[("Endnotes", "n1", 0)],
        &[("Note 1", "n1", 1), ("Note 2", "n2", 0)],
    ];
    for entries in cases {
        let got = own_toc(entries);
        assert_eq!(
            got,
            ("Notes".into(), [None, Some(true), Some(true)]),
            "{entries:?}"
        );
    }
}

/// A notes file that opens with no heading stays out of the contents.
#[test]
fn a_tail_notes_file_with_no_heading_stays_unlisted() {
    let got = last_chapter(&tail_notes_book("A note on the text.", &["n1"]));
    assert_eq!(got.1[0], Some(true));
    assert_eq!(got.0, "notes");
}

/// Only a heading opening the file names it: one after a line of text does not.
#[test]
fn a_tail_notes_file_with_its_heading_after_a_line_of_text_stays_unlisted() {
    let items = vec![
        notes_item("ch.xhtml", &[("Chapter", &["c"])], None, &[]),
        notes_item(
            "notes.xhtml",
            &[
                ("A note on the text.", &[]),
                ("Notes", &[]),
                ("1. N.", &["n1"]),
            ],
            Some(1),
            &["n1"],
        ),
    ];
    let entries = [
        entry("Chapter", "ch.xhtml#c", 0),
        entry("1", "notes.xhtml#n1", 0),
    ];
    let got = last_chapter(&assemble(items, &entries, None, &mut Vec::new()).unwrap());
    assert_eq!(got.1[0], Some(true));
}

/// A file no entry names stays out of the contents.
#[test]
fn a_tail_file_no_entry_names_stays_unlisted() {
    let items = vec![
        notes_item("ch.xhtml", &[("Chapter", &["c"])], None, &[]),
        notes_item(
            "notes.xhtml",
            &[("Notes", &[]), ("1. Note.", &[])],
            Some(0),
            &[],
        ),
    ];
    let entries = [entry("Chapter", "ch.xhtml#c", 0)];
    let got = last_chapter(&assemble(items, &entries, None, &mut Vec::new()).unwrap());
    assert_eq!(got, ("notes".into(), [Some(true), Some(true), None]));
}

/// An entry at an id that is no note lands in the file, which is then no tail file: the
/// chapters are the entries'.
#[test]
fn an_entry_not_naming_a_note_leaves_the_file_to_its_entry() {
    let chapters = tail_notes_book("Notes", &[]);
    let titles: Vec<String> = chapters
        .iter()
        .map(|c| {
            c.to_py()
                .get("title")
                .and_then(PyValue::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect();
    assert_eq!(titles, ["Chapter", "1"]);
}

/// Assembly of crafted books gives the chapters kfxgen's own functions gave them
/// (`tests/it/data/assembly_probe.json`, which says how they were run): a listing kept as a
/// page of no blocks, a listing's chapter, entries merged into one section and split again
/// round a listing, entries on one block, a head before the first entry with and without an
/// entry's id, files named by a file name, chapters cut by writing mode, and entries naming
/// ids their file lacks after an entry there (each on the block after the last one placed).
#[test]
fn assembly_of_crafted_books_matches_kfxgen() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/data/assembly_probe.json");
    let probe: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let cases = probe["cases"].as_object().unwrap();
    assert_eq!(cases.len(), 7);
    let mut failures = Vec::new();
    for (name, case) in cases {
        let py = |key: &str| PyValue::from_json(&case[key], &path, name).unwrap();
        let items = py("items")
            .as_list()
            .unwrap()
            .iter()
            .map(|i| SpineItem::from_py(i).unwrap())
            .collect();
        let entries: Vec<TocEntry> = case["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| TocEntry {
                title: e["title"].as_str().unwrap().to_owned(),
                href: e["href"].as_str().unwrap().to_owned(),
                level: e["level"].as_u64().unwrap() as usize,
            })
            .collect();
        let mut got = assemble(items, &entries, case["cover"].as_str(), &mut Vec::new()).unwrap();
        if case["split"].as_bool() == Some(true) {
            got = split_by_writing_mode(got).unwrap();
        }
        for d in model_diff(&chapters_py(&got), &py("chapters")) {
            failures.push(format!("{name}{d}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A block of `text` carrying the id `id`, keyed in `file`.
fn block_with_id(file: &str, text: &str, id: &str) -> PyValue {
    PyValue::Dict(vec![
        (s("text"), s(text)),
        (s("anchor_ids"), PyValue::List(vec![s(id)])),
        (
            s("anchor_keys"),
            PyValue::List(vec![s(&format!("{file}#{id}"))]),
        ),
    ])
}

/// What kfxgen does in time quadratic in blocks, entries or listings, done here once each:
/// an entry for each of 50,000 blocks, each followed by one out of document order (kfxgen
/// scans the blocks back to it for a page break), a listing after every other block (tested
/// against every section), and 200,000 entries naming ids a one-block file lacks (each key
/// tested against the block's keys and written to its offsets, and a chain of entries on one
/// block followed link by link).
#[test]
fn assembly_of_many_blocks_and_entries_costs_little() {
    const BLOCKS: usize = 50_000;
    const MISSING: usize = 200_000;
    let f: Vec<PyValue> = (0..BLOCKS)
        .map(|i| block_with_id("f.xhtml", &format!("b{i}"), &format!("i{i}")))
        .collect();
    let mut f = item("f.xhtml", f);
    f.nav_listing_at = (0..BLOCKS)
        .step_by(2)
        .map(|i| (i, vec![format!("l{i}")]))
        .collect();
    let g = item("g.xhtml", vec![block("g")]);
    let entry = |href: String| TocEntry {
        title: href.clone(),
        href,
        level: 0,
    };
    let mut entries = Vec::new();
    for i in 0..BLOCKS {
        entries.push(entry(format!("f.xhtml#i{i}")));
        if i > 0 {
            entries.push(entry("f.xhtml#i0".into()));
        }
    }
    entries.extend((0..MISSING).map(|j| entry(format!("g.xhtml#gone{j}"))));
    let start = std::time::Instant::now();
    let got = assemble(vec![f, g], &entries, None, &mut Vec::new()).unwrap();
    let took = start.elapsed();
    eprintln!(
        "{BLOCKS} blocks, {} entries: {} chapters in {took:?}",
        entries.len(),
        got.len()
    );
    assert_eq!(got.len(), BLOCKS + 1);
    let last = got[BLOCKS].to_py();
    let subs = last.get("sub_entries").and_then(PyValue::as_list).unwrap();
    assert_eq!(subs.len(), MISSING - 1);
    let keys = got[BLOCKS].blocks()[0].to_py();
    assert_eq!(strings(keys.get("anchor_keys")).len(), MISSING);
    assert!(took < crate::support::COST_LIMIT, "{took:?}");
}

/// The per-file loop and assembly of `book`, timed, with the bytes they allocated.
fn measure(what: &str, book: &mut Book, opf: &CalibreOpf) {
    let start = std::time::Instant::now();
    let ((items, entries), bytes) = crate::support::allocated_by(|| run(book, opf).unwrap());
    let walked = start.elapsed();
    let blocks: usize = items.iter().map(|i| i.blocks.len()).sum();
    let (chapters, more) =
        crate::support::allocated_by(|| assemble(items, &entries, None, &mut Vec::new()).unwrap());
    eprintln!(
        "{what}: {} files, {blocks} blocks, {} entries: loop {walked:?} ({} MB allocated), \
         assembly {:?} ({} MB), {} chapters",
        book.files.len(),
        entries.len(),
        bytes >> 20,
        start.elapsed() - walked,
        more >> 20,
        chapters.len()
    );
}

/// Release-build timings of the loop and assembly: a chapter of 20,000 paragraphs, a book of
/// 2,000 small files with a contents entry each (Calibre's, from their headings), and the
/// largest fixture.
#[test]
#[ignore = "a measurement, for a release build"]
fn chapters_cost_in_a_release_build() {
    let paragraphs: String = (0..20_000)
        .map(|i| format!("<p>Paragraph {i} of the keeper's long night at the lamp.</p>"))
        .collect();
    let (mut book, opf) = book_of_pages(&[("a.xhtml", &paragraphs)], "");
    measure("20,000 paragraphs", &mut book, &opf);

    let names: Vec<String> = (0..2_000).map(|i| format!("f{i}.xhtml")).collect();
    let bodies: Vec<String> = (0..2_000)
        .map(|i| {
            format!(
                "<h1>Chapter {i}</h1>{}",
                "<p>A short page of text.</p>".repeat(5)
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .zip(&bodies)
        .map(|(n, b)| (n.as_str(), b.as_str()))
        .collect();
    let (mut book, opf) = book_of_pages(&files, "");
    measure("2,000 small files", &mut book, &opf);

    let mut book = read_book(&fixtures::kfxgen("sources/page_list.epub")).unwrap();
    let opf = CalibreOpf::new(&book).unwrap();
    measure("page_list", &mut book, &opf);
}

/// The key of an id ending a file whose last block is a native table leaves the table, its
/// rows, cells and cell paragraphs too, and goes on to the next shown file.
#[test]
fn keys_of_ids_ending_a_file_leave_its_table() {
    let (mut book, opf) = book_of_pages(
        &[
            (
                "a.xhtml",
                r#"<p>One.</p><table><tr><td><p>x</p></td></tr></table><p><a id="t"></a></p>"#,
            ),
            ("b.xhtml", "<p>Two.</p>"),
        ],
        "",
    );
    let (items, _) = run(&mut book, &opf).unwrap();
    let a = PyValue::List(items[0].blocks.iter().map(|b| b.to_py()).collect());
    assert!(!format!("{a:?}").contains("a.xhtml#t"), "{a:?}");
    assert!(format!("{a:?}").contains("\"t\""), "the id stays: {a:?}");
    let b = items[1].blocks[0].to_py();
    assert_eq!(strings(b.get("anchor_keys")), ["a.xhtml#t", "b.xhtml"]);
}

/// The keys of a file of 200,000 ids that shows nothing go onto the next shown block, each
/// written to its offsets once: the work is linear in the keys. The ids sit in a part not
/// shown, which the walk passes over, so the time is the keys'.
#[test]
fn many_keys_of_a_file_that_shows_nothing_cost_little() {
    const IDS: usize = 200_000;
    let ids: String = (0..IDS).map(|i| format!(r#"<a id="i{i}"></a>"#)).collect();
    let ids = format!(r#"<div class="h">{ids}</div>"#);
    let (mut book, opf) = book_of_pages(
        &[("a.xhtml", &ids), ("b.xhtml", "<p>x</p>")],
        ".h { display: none }",
    );
    let start = std::time::Instant::now();
    let (items, _) = run(&mut book, &opf).unwrap();
    let took = start.elapsed();
    eprintln!("{IDS} keys of a file showing nothing: {took:?}");
    let b = items[0].blocks[0].to_py();
    let keys = strings(b.get("anchor_keys"));
    assert_eq!(keys.len(), IDS + 2);
    assert_eq!(keys[..2], ["a.xhtml", "a.xhtml#i0"]);
    let offsets = b.get("anchor_offsets").unwrap();
    assert_eq!(offsets.get("a.xhtml#i199999"), Some(&PyValue::Int(0)));
    assert!(took < crate::support::COST_LIMIT, "{took:?}");
}

/// Files of one base name in different folders share one set of contents targets (kfxgen
/// keys them by base name); reading it for each file does not copy it: 400 files and 40,000
/// entries allocate little.
#[test]
fn files_sharing_a_base_name_do_not_each_copy_the_contents_targets() {
    const FILES: usize = 400;
    const PER_FILE: usize = 100;
    let mut items = String::new();
    let mut spine = String::new();
    let mut points = String::new();
    let page = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>x</p></body></html>"#;
    let names: Vec<String> = (0..FILES).map(|i| format!("d{i}/p.xhtml")).collect();
    for (i, name) in names.iter().enumerate() {
        items += &format!(r#"<item id="f{i}" href="{name}" media-type="{XHTML}"/>"#);
        spine += &format!(r#"<itemref idref="f{i}"/>"#);
        for j in 0..PER_FILE {
            points += &format!(
                r#"<navPoint><navLabel><text>E</text></navLabel><content src="{name}#e{i}_{j}"/></navPoint>"#
            );
        }
    }
    let ncx = format!(
        r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>T</text></docTitle><navMap>{points}</navMap></ncx>"#
    );
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx">{spine}</spine></package>"#
    );
    let mut zipped: Vec<(&str, &[u8])> = vec![("toc.ncx", ncx.as_bytes())];
    for name in &names {
        zipped.push((name, page.as_bytes()));
    }
    let (mut book, opf) = book_of(&opf, &zipped);
    let ((items, entries), bytes) = crate::support::allocated_by(|| run(&mut book, &opf).unwrap());
    eprintln!(
        "{FILES} files, {} entries: {} MB allocated",
        entries.len(),
        bytes >> 20
    );
    assert_eq!((items.len(), entries.len()), (FILES, FILES * PER_FILE));
    assert!(bytes < 200 << 20, "{} MB allocated", bytes >> 20);
}

/// Each pass charges a fresh budget for each file, so a file that fits once is not refused on
/// the second pass: a page holding a contents listing left out on the first pass (no entry
/// and no contents page name it, so kfxgen prints it on a second), and a table of 500
/// `<col span="1000"/>`, which charges a little over half a budget each pass.
#[test]
fn the_second_pass_charges_a_fresh_budget() {
    let listing = r#"<p>An opening paragraph that runs on past sixty characters of text.</p><div class="toc"><p><a href="b.xhtml">B</a></p></div>"#;
    let table = format!(
        "<table>{}<tr><td>x</td></tr></table>",
        r#"<col span="1000"/>"#.repeat(500)
    );
    let (mut book, opf) = book_of_pages(&[("t.xhtml", listing), ("b.xhtml", &table)], "");
    let mut serials = Serials::default();
    for keep_nav_listings in [false, true] {
        let got = spine_items(
            &mut book,
            &opf,
            &ConvertOptions::default(),
            &mut serials,
            keep_nav_listings,
            &mut Vec::new(),
        );
        assert!(
            got.is_ok(),
            "pass {}: {:?}",
            keep_nav_listings as u8,
            got.err()
        );
    }
}

/// A note kfxgen finds by its links alone (here a link marked as a note reference), in a book
/// whose contents Calibre makes, is one of its file's note ids, though nothing in the file
/// marks it.
#[test]
fn a_note_found_by_its_links_is_a_note_of_its_file() {
    let (mut book, opf) = book_of_pages(
        &[
            (
                "a.xhtml",
                r#"<p>See this<a role="doc-noteref" href="b.xhtml#n1">1</a> here.</p>"#,
            ),
            ("b.xhtml", r#"<p id="n1">The note.</p>"#),
        ],
        "",
    );
    assert!(book.oeb.auto_generated_toc);
    let (items, _) = run(&mut book, &opf).unwrap();
    assert!(items[0].note_ids.is_empty(), "{:?}", items[0].note_ids);
    assert_eq!(items[1].note_ids, ["n1".to_owned()].into());
}

/// The keys of a file that shows nothing go first on a native table opening the next file,
/// on the table's own keys too (its first row takes them).
#[test]
fn keys_of_what_shows_nothing_go_on_a_native_table_too() {
    let (mut book, opf) = book_of_pages(
        &[
            ("a.xhtml", r#"<div id="e"></div>"#),
            ("b.xhtml", "<table><tr><td>x</td><td>y</td></tr></table>"),
        ],
        "",
    );
    let (items, _) = run(&mut book, &opf).unwrap();
    let b = items[0].blocks[0].to_py();
    let table = b.get("table").unwrap();
    let keys = strings(table.get("anchor_keys"));
    assert_eq!(keys[..2], ["a.xhtml", "a.xhtml#e"], "{keys:?}");
}

/// The source fixtures the plan names first for the final chapters.
const FINAL_FIRST: [&str; 5] = [
    "directions",
    "navigation",
    "page_list",
    "vertical_contents",
    "package_more",
];

/// For every source (the five the plan names first), A's chapters of each pass through
/// kfxgen's last chapter steps give the model's `chapters`: on a pass whose dropped listing
/// leaves the book with no contents page, `listing_without_contents` asks for the next pass
/// (the one recorded after it); on the last pass, the title-page step and the split by writing
/// mode give the chapters `generate_full_book` was called with.
#[test]
fn final_chapters_match_every_model() {
    let mut names = sources();
    assert_eq!(names.len(), 71, "the source fixtures");
    names.sort_by_key(|n| !FINAL_FIRST.contains(&n.as_str()));
    let (mut failures, mut chapters, mut reruns) = (Vec::new(), 0, 0);
    for name in &names {
        let entries = entries_of(name);
        let model = load_model(&fixtures::kfxgen(&format!("models/{name}")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let title = model.args.get("title").and_then(PyValue::as_str).unwrap();
        let passes = records(name);
        for (p, record) in passes.iter().enumerate() {
            let cover = record.get("cover_href").and_then(PyValue::as_str);
            let mut got = assemble(items_of(record), &entries, cover, &mut Vec::new()).unwrap();
            let kept = p == 1;
            let rerun = listing_without_contents(&got, kept);
            if rerun != (p + 1 < passes.len()) {
                failures.push(format!("{name} pass {p}: listing_without_contents {rerun}"));
            }
            if rerun {
                reruns += 1;
                continue;
            }
            replace_title_page(&mut got, title, kept).unwrap();
            let got = split_by_writing_mode(got).unwrap();
            chapters += got.len();
            let want = model.args.get("chapters").unwrap();
            for d in model_diff(&chapters_py(&got), want) {
                failures.push(format!("{name} pass {p} chapters{d}"));
            }
        }
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    assert!(failures.is_empty(), "{} differences", failures.len());
    assert_eq!(
        reruns, 3,
        "listing_rerun, refused_selector and wide_inline_blocks"
    );
    assert!(chapters > 150, "{chapters} chapters compared");
}

/// kfxgen's own title-page step on crafted chapters (`tests/it/data/contents_page_probe.json`,
/// which says how they were run), for what no fixture reaches: a listing's page rebuilt as the
/// contents (the text above its listing split off, after which the listing's place can be past
/// the page's blocks, or the front matter below it; a page of no blocks whose keys come off
/// every block), a "Contents" page whose other files and front matter are split off and whose
/// headings are merged, placed and repeated as Previewer prints them, entries of the same
/// words, two equal "Contents" pages (only the first rebuilt) and a first block's equal twin
/// (printed), the second pass, the rerun, a book with no title, and the split by writing mode;
/// and a "Contents" page of its heading alone kept over entries holding links (in a table's
/// cells, a cell of no paragraphs, a box in a cell, a box, a plain block; on the second pass),
/// or rebuilt when it dropped a listing, holds more, has nothing under it, an entry under it
/// dropped a listing, or none holds a link; and the README's text patterns in such a page's
/// title and in a second block.
#[test]
fn contents_pages_of_crafted_books_match_kfxgen() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/data/contents_page_probe.json");
    let probe: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let cases = probe["cases"].as_object().unwrap();
    assert_eq!(cases.len(), 46);
    let mut failures = Vec::new();
    for (name, case) in cases {
        let py = |key: &str| PyValue::from_json(&case[key], &path, name).unwrap();
        let mut next = 0;
        let mut chapters: Vec<Chapter> = py("chapters")
            .as_list()
            .unwrap()
            .iter()
            .map(|c| Chapter::from_py(c, &mut next).unwrap())
            .collect();
        let kept = case["kept"].as_bool().unwrap();
        let rerun = listing_without_contents(&chapters, kept);
        if rerun != case["rerun"].as_bool().unwrap() {
            failures.push(format!("{name}: listing_without_contents {rerun}"));
        }
        if rerun {
            continue;
        }
        replace_title_page(&mut chapters, case["title"].as_str().unwrap(), kept).unwrap();
        let got = split_by_writing_mode(chapters).unwrap();
        for d in model_diff(&chapters_py(&got), &py("out")) {
            failures.push(format!("{name}{d}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A "Contents" page of `headings` headings "A", each a link, and a chapter titled
/// `"!" * (title - 1) + "A"`, which each heading names once the title's edge punctuation is
/// stripped (`title` is the title's length in bytes); with a `key` of more than 0 bytes, a
/// chapter titled "x" whose place titled "A" has a key of `key` bytes.
fn page_repeating(title: usize, key: usize, headings: usize) -> Vec<Chapter> {
    let block = |text: &str, linked: bool, level: i64| {
        let mut b = vec![(s("text"), s(text))];
        if linked {
            let flag = PyValue::Tuple(vec![s("link"), s("a.xhtml")]);
            let span = PyValue::Tuple(vec![
                PyValue::Int(0),
                PyValue::Int(1),
                PyValue::Set(vec![flag]),
            ]);
            b.push((s("spans"), PyValue::List(vec![span])));
        }
        b.push((s("heading"), PyValue::Bool(true)));
        b.push((s("heading_level"), PyValue::Int(level)));
        PyValue::Dict(b)
    };
    let mut blocks = vec![block("Contents", false, 1)];
    blocks.extend((0..headings).map(|_| block("A", true, 2)));
    let chapter = |title: String, blocks: Vec<PyValue>| {
        PyValue::Dict(vec![
            (s("title"), s(&title)),
            (s("text"), s("")),
            (s("blocks"), PyValue::List(blocks)),
            (s("toc_level"), PyValue::Int(0)),
        ])
    };
    let x = PyValue::Dict(vec![(s("text"), s("x"))]);
    let mut named = chapter(format!("{}A", "!".repeat(title - 1)), vec![x.clone()]);
    if key > 0 {
        named = chapter("x".into(), vec![x]);
        let place = PyValue::Dict(vec![
            (s("title"), s("A")),
            (s("key"), s(&"k".repeat(key))),
            (s("level"), PyValue::Int(0)),
        ]);
        if let PyValue::Dict(pairs) = &mut named {
            pairs.push((s("sub_entries"), PyValue::List(vec![place])));
        }
    }
    let mut next = 0;
    [chapter("Contents".into(), blocks), named]
        .iter()
        .map(|c| Chapter::from_py(c, &mut next).unwrap())
        .collect()
}

/// The lines a contents page repeats copy their entry's line (kfxgen's `{**toc_links[at],
/// …}`), its title and a place's key: a long title a heading names once its edge punctuation
/// is stripped, or a short one with a long key. Past `MAX_CONTENT_FILE_BYTES` of copies the
/// book is refused (DIVERGENCES, "Headings a contents page repeats"), before any copy is made;
/// just under it, it converts.
#[test]
fn a_contents_page_repeating_long_titles_or_keys_is_refused_before_it_copies_them() {
    // 8 copies are under the limit, 9 over.
    const LONG: usize = 2_000_001;
    // (title bytes, key bytes, the page's lines with 8 repeats)
    for (title, key, lines) in [(LONG, 0, 9), (1, LONG, 10)] {
        let mut over = page_repeating(title, key, 9);
        let (got, bytes) =
            crate::support::allocated_by(|| replace_title_page(&mut over, "T", false));
        match got {
            Err(Error::TooLarge { what }) => assert_eq!(
                what,
                format!(
                    "the contents page repeats more than {} bytes of contents entry titles \
                     and keys",
                    deckle_limits::MAX_CONTENT_FILE_BYTES
                )
            ),
            other => panic!("{title}, {key}: {other:?}"),
        }
        // 9 copies would be 18 MB; the page's own lines, its text and the title's words are
        // about three titles.
        assert!(
            bytes < 10 << 20,
            "{title}, {key}: {} MB allocated",
            bytes >> 20
        );

        let mut under = page_repeating(title, key, 8);
        replace_title_page(&mut under, "T", false).unwrap();
        let page = under[0].to_py();
        let links = page.get("toc_links").and_then(PyValue::as_list).unwrap();
        assert_eq!(
            links.len(),
            lines,
            "{title}, {key}: the entries and 8 repeats"
        );
    }
}

/// What kfxgen's contents page did in time quadratic in entries or page lines before
/// `fc578fd`, done here once each: 100,000 chapters of one title, each with two places of one
/// title (300,000 entries of two words), and a page of 200,000 lines alternating a link and a
/// heading of those words (kfxgen scanned every entry for each line, every later line for each
/// heading, and inserted each heading into the list), and 200,000 keys of a dropped listing
/// taken off every block. Large enough that finding an entry by scanning its words' entries
/// from the first, rather than by a binary search, passes the cost limit.
#[test]
fn a_contents_page_of_many_entries_and_lines_costs_little() {
    const CHAPTERS: usize = 100_000;
    const LINES: usize = 200_000;
    let block = |text: &str, linked: bool, heading: bool, keys: Vec<PyValue>| {
        let mut b = vec![(s("text"), s(text))];
        if linked {
            let flag = PyValue::Tuple(vec![s("link"), s("a.xhtml")]);
            let span = PyValue::Tuple(vec![
                PyValue::Int(0),
                PyValue::Int(1),
                PyValue::Set(vec![flag]),
            ]);
            b.push((s("spans"), PyValue::List(vec![span])));
        }
        if heading {
            b.push((s("heading_level"), PyValue::Int(2)));
        }
        b.push((s("anchor_keys"), PyValue::List(keys)));
        PyValue::Dict(b)
    };
    let sub = |t: &str| {
        PyValue::Dict(vec![
            (s("title"), s(t)),
            (s("key"), PyValue::None),
            (s("level"), PyValue::Int(1)),
        ])
    };
    let mut blocks = vec![block("Contents", false, true, vec![])];
    blocks.extend((0..LINES).map(|i| block("Introduction", i % 2 == 0, i % 2 == 1, vec![])));
    let key = |i: usize| s(&format!("n.xhtml#k{i}"));
    let mut chapters = vec![PyValue::Dict(vec![
        (s("title"), s("Contents")),
        (s("text"), s("")),
        (s("blocks"), PyValue::List(blocks)),
        (
            s("_listing_keys"),
            PyValue::List((0..LINES).map(key).collect()),
        ),
    ])];
    chapters.extend((0..CHAPTERS).map(|i| {
        PyValue::Dict(vec![
            (s("title"), s("Introduction")),
            (s("text"), s("x")),
            (
                s("blocks"),
                PyValue::List(vec![block("x", false, false, vec![key(i), key(i + 1)])]),
            ),
            (s("toc_level"), PyValue::Int(0)),
            (
                s("sub_entries"),
                PyValue::List(vec![sub("Introduction"), sub("Part")]),
            ),
        ])
    }));
    let mut next = 0;
    let mut chapters: Vec<Chapter> = chapters
        .iter()
        .map(|c| Chapter::from_py(c, &mut next).unwrap())
        .collect();
    let start = std::time::Instant::now();
    replace_title_page(&mut chapters, "T", false).unwrap();
    let took = start.elapsed();
    let page = chapters[0].to_py();
    let links = page.get("toc_links").and_then(PyValue::as_list).unwrap();
    eprintln!(
        "{CHAPTERS} chapters, {LINES} lines: {} contents lines in {took:?}",
        links.len()
    );
    // Every entry, and a line for each heading but the last, which names an entry no link
    // names and so is that entry's line (kfxgen gives 199 for 50 chapters and 100 lines).
    assert_eq!(links.len(), 3 * CHAPTERS + LINES / 2 - 1);
    assert!(
        chapters[1].blocks()[0]
            .get("anchor_keys")
            .unwrap()
            .as_list()
            .unwrap()
            .is_empty()
    );
    assert!(took < crate::support::COST_LIMIT, "{took:?}");
}
