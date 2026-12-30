// SPDX-License-Identifier: GPL-3.0-only
//! kfxgen's block walk, `extract_blocks_from_html` (phase 3 plan, Stage D), against the block
//! dumps (`fixtures/kfxgen/convert/<name>/blocks/NNN.json.gz`), and what it refuses.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use deckle_kfx::fixtures;
use deckle_kfxgen::book::{Book, read_book};
use deckle_kfxgen::convert::{
    BeforeSpacing, Block, CalibreOpf, ConvertOptions, Error, ExtractOptions, FileBlocks,
    HORIZONTAL_PT, ItemError, Resolver, Serials, TextBudget, VERTICAL_PT, Walk,
    blocks_before_spacing, book_args, convert, extract_blocks, flatten_deep_nesting,
    inline_blocks_as_spans, page_width, rename_by_display,
};
use deckle_kfxgen::css::DEFAULT_PROFILE;
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::pyvalue::PyValue;
use deckle_limits::MAX_BOOK_BLOCKS;

use crate::convert_book::book_of_pages;
use crate::convert_resolver::{empty_page, file_of, page};
use crate::convert_support::{dump, model_diff};
use crate::generate_tables::{spacing_keys, table_entries};
use crate::support::{COST_LIMIT, allocated_by};

/// The sources whose every spine file's blocks match the dump, on every pass recorded. A source
/// joins in the task that makes it pass and never leaves.
const FIXTURES: &[&str] = &[
    "block_edges",
    "block_picture_769",
    "block_picture_770",
    "block_span_pictures",
    "boxes",
    "cell_trailing_id",
    "chapter_starts_773",
    "chapter_starts_777",
    "colour",
    "comments_in_tree",
    "contents_under_entries",
    "css_quirks",
    "dark_boxes",
    "directions",
    "drop_caps",
    "fake_margins",
    "figures",
    "floats",
    "floats_697",
    "font_sizes",
    "fonts",
    "fonts_woff",
    "frames",
    "horizontal_blocks",
    "horizontal_blocks_749",
    "horizontal_blocks_ltr",
    "inline_blocks",
    "link_colours",
    "link_greys",
    "links",
    "listing_rerun",
    "lists",
    "lists_768",
    "lists_771",
    "lists_horizontal_items_764",
    "malformed",
    "marks",
    "navigation",
    "no_toc",
    "notes",
    "notes_toc_flat",
    "notes_toc_nested",
    "package_more",
    "package_quirks",
    "page_list",
    "pictures_more",
    "pictures_side_by_side_766",
    "refused_selector",
    "rtl",
    "ruby",
    "ruby_tcy",
    "rules_spaces",
    "spacers",
    "span_margins",
    "table_spacing",
    "tables_more",
    "text_edges",
    "transparent_pngs",
    "turned_words_765",
    "typography",
    "unreadable_values",
    "vertical",
    "vertical_contents",
    "vertical_in_horizontal_763",
    "vertical_pictures_761",
    "wide_inline_blocks",
];

/// The sources recorded on a second pass (with `keep_nav_listings`): both passes are compared.
const TWO_PASSES: &[&str] = &["listing_rerun", "refused_selector", "wide_inline_blocks"];

fn blocks_py(blocks: &[Block]) -> PyValue {
    PyValue::List(blocks.iter().map(Block::to_py).collect())
}

fn floats(v: &[f64]) -> PyValue {
    PyValue::List(v.iter().map(|f| PyValue::Float(*f)).collect())
}

/// The walk's blocks as the dump writes `_space_between`'s input: each block with its noted
/// margins and paddings (`margins.get(block)`, `paddings.get(block)`), or None.
fn before_spacing_py(got: &BeforeSpacing) -> PyValue {
    PyValue::List(
        got.blocks
            .iter()
            .map(|b| {
                PyValue::List(vec![
                    b.to_py(),
                    got.margins
                        .get(&b.id())
                        .map_or(PyValue::None, |m| floats(m)),
                    got.paddings
                        .get(&b.id())
                        .map_or(PyValue::None, |p| floats(p)),
                ])
            })
            .collect(),
    )
}

fn strs(items: &[String]) -> PyValue {
    PyValue::List(items.iter().map(|s| PyValue::Str(s.clone())).collect())
}

/// The out-lists as the dump writes them.
fn out_lists(got: &FileBlocks) -> Vec<(&'static str, PyValue)> {
    let places = |seen: &[deckle_kfxgen::convert::BlockId]| {
        PyValue::List(
            seen.iter()
                .map(|id| match got.blocks.iter().position(|b| b.id() == *id) {
                    Some(i) => PyValue::List(vec![PyValue::Int(i as i64)]),
                    None => PyValue::None,
                })
                .collect(),
        )
    };
    vec![
        (
            "nav_listing_at",
            PyValue::List(
                got.nav_listing_at
                    .iter()
                    .map(|(at, ids)| {
                        PyValue::Tuple(vec![
                            PyValue::Int(*at as i64),
                            PyValue::Set(ids.iter().map(|i| PyValue::Str(i.clone())).collect()),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("tables_seen", places(&got.tables_seen)),
        ("notes_seen", places(&got.notes_seen)),
        ("trailing_ids", strs(&got.trailing_ids)),
        ("end_ids", strs(&got.end_ids)),
    ]
}

fn string_set(v: Option<&PyValue>) -> HashSet<String> {
    v.and_then(PyValue::as_list)
        .unwrap_or(&[])
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

/// For each source in [`FIXTURES`] and each of its passes, every spine file's walk gives the
/// blocks kfxgen handed its file's `_space_between` (D2a, the last call not inside another),
/// with the margins and paddings noted beside them, and the whole extraction gives the dumped
/// blocks and out-lists, at the page width kfxgen gives the book. The serials run on across
/// the book and its passes, one
/// count for each of the two runs. Every spine file must have a dump holding a record for each
/// of the source's passes, and none other, so no file is skipped without a failure.
#[test]
fn blocks_match_the_dump() {
    let mut failures = Vec::new();
    for name in FIXTURES {
        let mut book = read_book(&fixtures::kfxgen(&format!("sources/{name}.epub")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        compare_blocks(name, &mut book, &mut failures);
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    assert!(failures.is_empty(), "{} differences", failures.len());
}

/// Each spine file of `book`, source `name`, on each pass recorded: its blocks before spacing
/// (D2a) and its blocks and out-lists (D2) against the dump, the file unwrapped first where it
/// is nested deep, as kfxgen's per-file loop does before each pass's walk.
pub(crate) fn compare_blocks(name: &str, book: &mut Book, failures: &mut Vec<String>) {
    // kfxgen extracts a vertical book's chapters with percentages measured against a
    // 480pt page, any other's against 384pt.
    let opf = CalibreOpf::new(book).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let vertical = book_args(book, &opf, &ConvertOptions::default())
        .iter()
        .any(|(k, v)| k == "writing_mode" && v.as_str() == Some("vertical-rl"));
    let _page = page_width(if vertical { VERTICAL_PT } else { HORIZONTAL_PT });
    let listed: BTreeMap<String, String> = serde_json::from_slice(
        &std::fs::read(fixtures::kfxgen(&format!("convert/{name}/files.json"))).unwrap(),
    )
    .unwrap();
    let toc = dump(name, "toc.json.gz");
    let link_targets = string_set(toc.get("link_targets"));
    let (mut walked_serials, mut serials) = (Serials::default(), Serials::default());
    let want_passes: &[i64] = if TWO_PASSES.contains(&name) {
        &[0, 1]
    } else {
        &[0]
    };
    let mut blocks = 0;
    // Files compared on each pass.
    let mut compared = vec![0usize; want_passes.len()];
    for (p, &pass) in want_passes.iter().enumerate() {
        for file in &mut book.files {
            // kfxgen unwraps a deep file before each pass's walk.
            flatten_deep_nesting(file, &TextBudget::new()).unwrap();
            let file = &*file;
            let Some(nnn) = listed.get(&file.href) else {
                failures.push(format!("{name} {}: not in files.json", file.href));
                continue;
            };
            let at = format!("blocks/{nnn}.json.gz");
            if !fixtures::kfxgen(&format!("convert/{name}/{at}")).exists() {
                failures.push(format!("{name} {nnn}: no block dump"));
                continue;
            }
            let PyValue::List(records) = dump(name, &at) else {
                panic!("{name} {nnn}: no list");
            };
            if p == 0 {
                let mut recorded: Vec<i64> = records
                    .iter()
                    .filter_map(|r| r.get("pass").and_then(PyValue::as_int))
                    .collect();
                recorded.sort_unstable();
                if recorded != want_passes {
                    failures.push(format!(
                        "{name} {nnn}: passes recorded {recorded:?}, want {want_passes:?}"
                    ));
                }
            }
            let Some(record) = records
                .iter()
                .find(|r| r.get("pass").and_then(PyValue::as_int) == Some(pass))
            else {
                failures.push(format!("{name} {nnn}: no record for pass {pass}"));
                continue;
            };
            compared[p] += 1;
            let where_ = format!("{name} {nnn} pass {pass}");
            let args = record.get("args").unwrap();
            let toc_targets = string_set(args.get("toc_targets"));
            let opts = ExtractOptions {
                native_tables: args.get("native_tables") == Some(&PyValue::Bool(true)),
                toc_targets: &toc_targets,
                note_ids: &HashSet::new(),
                link_targets: &link_targets,
                keep_nav_listings: args.get("keep_nav_listings") == Some(&PyValue::Bool(true)),
                blocks_left: MAX_BOOK_BLOCKS,
                max_blocks: MAX_BOOK_BLOCKS,
            };
            let budget = TextBudget::new();
            let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);

            // D2a: the input of the file's own `_space_between`.
            let spacing = record.get("spacing").and_then(PyValue::as_list).unwrap();
            let file_call = spacing
                .iter()
                .rfind(|c| c.get("depth").and_then(PyValue::as_int) == Some(0))
                .unwrap_or_else(|| panic!("{where_}: no spacing call"));
            let expected = file_call.get("blocks").unwrap();
            let mut walk = Walk::new(file, &resolver, &mut walked_serials);
            match blocks_before_spacing(&mut walk, &opts) {
                Ok(got) => {
                    for d in model_diff(&before_spacing_py(&got), expected) {
                        failures.push(format!("{where_} D2a{d}"));
                    }
                }
                Err(e) => failures.push(format!("{where_} D2a: {e:?}")),
            }

            // D2: the blocks returned and the out-lists.
            let budget = TextBudget::new();
            let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
            let mut walk = Walk::new(file, &resolver, &mut serials);
            match extract_blocks(&mut walk, &opts) {
                Ok(got) => {
                    let want = record.get("blocks").unwrap();
                    for d in model_diff(&blocks_py(&got.blocks), want) {
                        failures.push(format!("{where_} D2 blocks{d}"));
                    }
                    for (key, ours) in out_lists(&got) {
                        for d in model_diff(&ours, record.get(key).unwrap()) {
                            failures.push(format!("{where_} D2 {key}{d}"));
                        }
                    }
                    blocks += got.blocks.len();
                }
                Err(e) => failures.push(format!("{where_} D2: {e:?}")),
            }
        }
    }
    eprintln!(
        "{name}: {} spine files, compared on passes {want_passes:?}: {compared:?}, {blocks} blocks",
        book.files.len()
    );
    if book.files.is_empty() {
        failures.push(format!("{name}: no spine file"));
    }
    for (p, n) in compared.iter().enumerate() {
        if *n != book.files.len() {
            failures.push(format!(
                "{name}: {n} of {} files compared on pass {}",
                book.files.len(),
                want_passes[p]
            ));
        }
    }
}

/// A `<div>` nested `deep` levels in the body, a paragraph at the bottom.
fn nested_divs(deep: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..deep {
        n = dom.append_child(n, "div");
    }
    let p = dom.append_child(n, "p");
    dom.set_text(p, "x");
    file_of(dom, "div { margin: 0 }")
}

fn extract(file: &deckle_kfxgen::book::File) -> Result<FileBlocks, ItemError> {
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    extract_blocks(&mut Walk::new(file, &resolver, &mut serials), &opts)
}

/// `read_book` refuses a tree deeper than `MAX_DEPTH`, but a `File` can be built by hand: the
/// walk refuses it rather than recursing 20,000 times. It runs on a test thread's stack.
#[test]
fn a_div_nested_20000_deep_is_refused_not_overflowed() {
    let file = nested_divs(20_000);
    let start = Instant::now();
    let got = extract(&file);
    let took = start.elapsed();
    // The block walk's refusal, not the inline walk's ("levels inside a paragraph").
    match &got {
        Err(ItemError::Error(Error::TooLarge { what })) => assert!(
            what.ends_with("levels below the body"),
            "not the block walk's: {what}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(took < COST_LIMIT, "{took:?}");
}

/// As deep as `read_book` lets a tree be, the walk reaches the paragraph on a test thread's
/// stack.
#[test]
fn divs_as_deep_as_a_book_may_nest_are_walked() {
    let deep = deckle_limits::MAX_DEPTH - 2; // under <html><body>, over the <p>
    let file = nested_divs(deep);
    let got = extract(&file).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("text"), Some(&PyValue::Str("x".into())));
}

/// `levels` `<div>`s drawn inline, each in the one before, under the body, round `word` and
/// `many` empty `<span>`s.
fn nested_inline_divs(levels: usize, word: &str, many: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..levels {
        n = dom.append_child(n, "div");
        dom.set_attr(n, "class", Some("w"));
    }
    dom.set_text(n, word);
    for _ in 0..many {
        dom.append_child(n, "span");
    }
    file_of(dom, ".w { display: inline }")
}

/// The units `inline_blocks_as_spans` charges on `file`, or its error, within `COST_LIMIT`;
/// every `<div>` has its own tag back once it is done.
fn spans_charge(file: &deckle_kfxgen::book::File) -> Result<usize, ItemError> {
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(file, &resolver, &mut serials);
    let start = Instant::now();
    let got = inline_blocks_as_spans(&walk).map(drop);
    let took = start.elapsed();
    assert!(took < COST_LIMIT, "{took:?}");
    let dom = &file.dom;
    assert!(
        dom.descendants()
            .all(|n| dom.attr(n, "class") != Some("w") || dom.tag(n) == "div")
    );
    got.map(|()| budget.charged())
}

/// Nested as deep as a book may nest, the divs drawn inline are all spans, and the body's
/// words one paragraph; the search for a block below each looks through what is below it
/// without recursion.
#[test]
fn divs_drawn_inline_as_deep_as_a_book_may_nest_join() {
    let file = nested_inline_divs(deckle_limits::MAX_DEPTH - 3, "x", 10);
    let got = extract(&file).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("text"), Some(&PyValue::Str("x".into())));
    let dom = &file.dom;
    assert!(
        dom.descendants()
            .all(|n| dom.attr(n, "class") != Some("w") || dom.tag(n) == "div")
    );
}

/// While an extraction runs its blocks drawn inline are spans; once it is done they are what
/// the book has.
#[test]
fn blocks_drawn_inline_are_spans_only_while_walked() {
    let file = page(
        "<div class=\"w\">a</div><div class=\"w\">b</div><p>c</p>",
        ".w { display: inline }",
    );
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(&file, &resolver, &mut serials);
    let tags = || {
        let dom = &file.dom;
        let body = dom.descendants().find(|&n| dom.tag(n) == "body").unwrap();
        dom.children(body)
            .iter()
            .map(|&c| dom.tag(c))
            .collect::<Vec<_>>()
    };
    let spans = inline_blocks_as_spans(&walk).unwrap();
    assert_eq!(tags(), ["span", "span", "p"]);
    drop(spans);
    assert_eq!(tags(), ["div", "div", "p"]);
}

/// Each `<div>` drawn inline looks through all that is below it for a block, as kfxgen does
/// (nested ones look through the same elements once each), then for words (`_is_spacer`): the
/// port charges a unit for each element each time, before it looks. With the word "x" at the
/// start the spacer look stops at once; with no words it reads every element twice more.
#[test]
fn the_search_below_a_block_drawn_inline_is_charged() {
    let levels = deckle_limits::MAX_DEPTH - 3;
    let more = |word| spans_charge(&nested_inline_divs(levels, word, 400)).unwrap();
    let fewer = |word| spans_charge(&nested_inline_divs(levels, word, 200)).unwrap();
    assert_eq!(more("x") - fewer("x"), levels * 200);
    assert_eq!(more("") - fewer(""), levels * 600);
}

/// The spacer look reads no word: ten `<div>`s drawn inline round a 3.3 MB word charge what
/// they charge round "x", and the page converts.
#[test]
fn a_long_word_in_blocks_drawn_inline_is_not_charged() {
    let word = "w".repeat(3_300_000);
    let long = nested_inline_divs(10, &word, 0);
    assert_eq!(
        spans_charge(&long).unwrap(),
        spans_charge(&nested_inline_divs(10, "x", 0)).unwrap()
    );
    let got = extract(&long).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("text"), Some(&PyValue::Str(word)));
}

/// kfxgen's `test_nested_inline_divs_join`: the inner `<div>` is a span before the outer one is
/// looked through, so the outer one holds no block and all three join.
#[test]
fn nested_divs_drawn_inline_join() {
    let blocks = before_spacing(
        "<div class=\"w\"><div class=\"w\">a</div> b</div><div class=\"w\"> c</div>",
        ".w { display: inline }",
    );
    let texts: Vec<_> = blocks.iter().map(|b| b.get("text").cloned()).collect();
    assert_eq!(texts, [Some(PyValue::Str("a b c".into()))]);
}

/// Only a block drawn inline straight under the body walks the body's words as one run: one in
/// a `<div>` leaves the spans after it to the walk of each child.
#[test]
fn a_block_drawn_inline_below_the_body_leaves_the_body_walk() {
    let blocks = before_spacing(
        "<div><div class=\"i\">a</div></div><span>b</span><span>c</span>",
        ".i { display: inline }",
    );
    let texts: Vec<_> = blocks.iter().map(|b| b.get("text").cloned()).collect();
    let want: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|t| Some(PyValue::Str((*t).into())))
        .collect();
    assert_eq!(texts, want);
}

/// Past the file's budget the search stops the file; 20,000 levels built by hand are refused
/// the same way, without recursing. The walk is called here without the unwrapping before it,
/// which would unwrap most of these `<div>`s in a book; the input a book can hold is refused
/// through `convert` in `deep_nesting.rs`.
#[test]
fn the_search_below_blocks_drawn_inline_past_the_budget_is_refused() {
    for file in [
        nested_inline_divs(deckle_limits::MAX_DEPTH - 3, "x", 5_000),
        nested_inline_divs(20_000, "x", 0),
    ] {
        let got = spans_charge(&file);
        assert!(
            matches!(got, Err(ItemError::Error(Error::Book(_)))),
            "{got:?}"
        );
    }
}

/// A `<div>` drawn inline with a zero side margin is a span with no margin on its run; one
/// with a margin is a block with it. Expected from kfxgen 3641f3d's `extract_blocks_from_html`
/// run by name on the same markup (lxml, a resolver giving each element its display and these
/// margins): "a b c" with no runs; "d", "e" (margin_left 1em), "f".
#[test]
fn a_block_drawn_inline_with_zero_side_margins_has_no_run_margin() {
    let blocks = before_spacing(
        "<p>a <div class=\"z\">b</div> c</p><p>d <div class=\"y\">e</div> f</p>",
        ".z { display: inline; margin-left: 0; margin-right: -0em }\n\
         .y { display: inline; margin-left: 1em }",
    );
    // Each block's text, runs and left margin (None where its style has none).
    let got: Vec<String> = blocks
        .iter()
        .map(|b| {
            let margin = match b.get("block_style") {
                Some(PyValue::Dict(pairs)) => pairs
                    .iter()
                    .find(|(k, _)| k.as_str() == Some("margin_left"))
                    .map(|(_, v)| v.clone()),
                _ => None,
            };
            format!(
                "{:?} {:?} {:?}",
                b.get("text").unwrap(),
                b.get("spans").unwrap(),
                margin.unwrap_or(PyValue::None)
            )
        })
        .collect();
    let em = PyValue::Tuple(vec![PyValue::Str("1".into()), PyValue::Str("$308".into())]);
    let want: Vec<String> = [
        ("a b c", PyValue::None),
        ("d", PyValue::None),
        ("e", em),
        ("f", PyValue::None),
    ]
    .into_iter()
    .map(|(t, m)| {
        format!(
            "{:?} {:?} {m:?}",
            PyValue::Str(t.into()),
            PyValue::List(vec![])
        )
    })
    .collect();
    assert_eq!(got, want);
}

/// The bytes `extract` allocates on `make(n)` and on `make(2 * n)`, each run within
/// `COST_LIMIT`: work linear in the page allocates about twice as much on twice the page,
/// work quadratic in it four times as much.
fn allocates_linearly(what: &str, n: usize, make: impl Fn(usize) -> deckle_kfxgen::book::File) {
    let run = |n: usize| {
        let file = make(n);
        let start = Instant::now();
        let (got, bytes) = allocated_by(|| extract(&file));
        let took = start.elapsed();
        got.unwrap();
        eprintln!("{what}, {n}: {bytes} bytes allocated, {took:?}");
        assert!(took < COST_LIMIT, "{what}, {n}: {took:?}");
        bytes
    };
    let (once, twice) = (run(n), run(2 * n));
    assert!(
        twice < 3 * once,
        "{what}: {once} bytes, then {twice} on twice the page"
    );
}

/// Every paragraph of a `dir="auto"` section asks its direction of the section, whose text
/// holds no letter with one: kfxgen reads the whole section again for each paragraph. Read
/// once here.
#[test]
fn a_dir_auto_section_is_read_once() {
    let make = |n: usize| {
        let body = format!("<div dir=\"auto\">{}</div>", "<p>1 2 3</p>".repeat(n));
        page(&body, "")
    };
    allocates_linearly("paragraphs under dir=auto", 4_000, make);
    let got = extract(&make(2)).unwrap();
    let style = got.blocks[0].get("block_style").unwrap();
    assert_eq!(
        style.get("bidi").and_then(|b| b.get("direction")),
        Some(&PyValue::Str("ltr".into()))
    );
}

/// Contents listings one after another, each with an id and no block between: kfxgen adds
/// every id waiting to its set after each one. Added once here.
#[test]
fn listings_in_a_row_note_their_ids_once() {
    let make = |n: usize| {
        let mut body = String::new();
        for i in 0..n {
            body.push_str(&format!("<div role=\"doc-toc\" id=\"n{i}\"/>"));
        }
        body.push_str("<p>after</p>");
        page(&body, "")
    };
    allocates_linearly("listings", 5_000, make);
    let got = extract(&make(3)).unwrap();
    assert_eq!(got.nav_listing_at.len(), 3);
    let ids = got.blocks[0].get("anchor_ids").unwrap();
    assert_eq!(ids.as_list().map(<[PyValue]>::len), Some(3));
}

/// Empty paragraphs one after another, each with an id: kfxgen copies the ids waiting for a
/// block at each. Moved only to the block that takes them here.
#[test]
fn empty_paragraphs_in_a_row_carry_their_ids_in_linear_time() {
    let make = |n: usize| {
        let mut body = String::new();
        for i in 0..n {
            body.push_str(&format!("<p id=\"e{i}\"></p>"));
        }
        body.push_str("<p>after</p>");
        page(&body, "")
    };
    allocates_linearly("empty paragraphs", 5_000, make);
    let got = extract(&make(3)).unwrap();
    let ids = got.blocks[0].get("anchor_ids").unwrap();
    assert_eq!(ids.as_list().map(<[PyValue]>::len), Some(3));
}

/// Paragraphs with % margins inside 200 nested divs: kfxgen measures each paragraph's share of
/// the page through every div round it again (`_box_share`, a style resolved per div). Each
/// div's share is worked out once here, so the deep page costs about what a shallow one does.
#[test]
fn percent_margins_deep_in_the_tree_are_measured_once_per_div() {
    // Built node by node: `dom::parse` of 200 nested divs overflows a test thread's stack.
    let make = |deep: usize, n: usize| {
        let (mut dom, body) = empty_page();
        let mut at = body;
        for _ in 0..deep {
            at = dom.append_child(at, "div");
        }
        for _ in 0..n {
            let p = dom.append_child(at, "p");
            dom.set_text(p, "x");
        }
        file_of(dom, "p { margin: 5% 0 } div { padding: 0 1em }")
    };
    let bytes = |file: deckle_kfxgen::book::File| {
        let (got, bytes) = allocated_by(|| extract(&file));
        got.unwrap();
        bytes
    };
    let (shallow, deep) = (bytes(make(1, 1_000)), bytes(make(200, 1_000)));
    eprintln!("1,000 paragraphs: {shallow} bytes in one div, {deep} in 200");
    assert!(
        deep < 2 * shallow,
        "{shallow} bytes in one div, {deep} in 200"
    );
    allocates_linearly("% margins in 200 divs", 1_000, |n| make(200, n));
    // The share is the page's less each div's side padding, at 384pt: 2em is 2/32 of it.
    let got = extract(&make(2, 2)).unwrap();
    assert_eq!(
        got.blocks[1].get("margin_above"),
        Some(&PyValue::Float(
            5.0 * (384.0 / 1200.0) * (1.0 - 2.0 / 32.0 - 2.0 / 32.0)
        ))
    );
}

/// `n` paragraphs inside `deep` nested divs, each div with a side margin of 1px.
fn paragraphs_in_margined_divs(deep: usize, n: usize) -> deckle_kfxgen::book::File {
    // Built node by node: `dom::parse` of 250 nested divs overflows a debug test thread.
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..deep {
        at = dom.append_child(at, "div");
    }
    for _ in 0..n {
        let p = dom.append_child(at, "p");
        dom.set_text(p, "x");
    }
    file_of(dom, "div { margin-left: 1px; margin-right: 1px }")
}

/// Each margined div adds its side margins to every paragraph it holds, as kfxgen does
/// (`_carry_container_margins`, which copies the paragraph's style at each div). Added in
/// place here, so 250 divs cost about what one does.
#[test]
fn margins_carried_through_nested_divs_copy_no_style() {
    let bytes = |file: deckle_kfxgen::book::File| {
        let start = Instant::now();
        let (got, bytes) = allocated_by(|| extract(&file));
        let took = start.elapsed();
        got.unwrap();
        (bytes, took)
    };
    let (shallow, took_shallow) = bytes(paragraphs_in_margined_divs(1, 1_000));
    let (deep, took_deep) = bytes(paragraphs_in_margined_divs(250, 1_000));
    eprintln!(
        "1,000 paragraphs: {shallow} bytes, {took_shallow:?} in one div; \
         {deep} bytes, {took_deep:?} in 250"
    );
    assert!(
        deep < 2 * shallow,
        "{shallow} bytes in one div, {deep} in 250"
    );
    // Two divs of 1px: pinned kfxgen's `_add_margin` gives ('0.1172', '$314') after one and
    // ('0.2344', '$314') after both, on each side.
    let got = extract(&paragraphs_in_margined_divs(2, 1)).unwrap();
    let style = got.blocks[0].get("block_style").unwrap();
    let pair = Some(PyValue::Tuple(vec![
        PyValue::Str("0.2344".into()),
        PyValue::Str("$314".into()),
    ]));
    assert_eq!(style.get("margin_left"), pair.as_ref());
    assert_eq!(style.get("margin_right"), pair.as_ref());
}

/// Each paragraph-and-div step of carrying margins is charged to the file's budget, so a
/// file of many paragraphs in deeply nested margined divs is refused after bounded work.
#[test]
fn margins_carried_through_too_many_divs_are_refused() {
    let file = paragraphs_in_margined_divs(250, 2_100);
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    let start = Instant::now();
    let got = extract_blocks(&mut Walk::new(&file, &resolver, &mut serials), &opts);
    let took = start.elapsed();
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{got:?}"
    );
    assert!(
        budget.charged() > deckle_limits::MAX_CASCADE_DECLS,
        "{}",
        budget.charged()
    );
    assert!(took < COST_LIMIT, "{took:?}");
}

/// One long paragraph inside 250 nested divs, with or without a side margin on each.
fn long_paragraph_in_divs(margined: bool) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..250 {
        at = dom.append_child(at, "div");
    }
    let p = dom.append_child(at, "p");
    dom.set_text(p, &"word ".repeat(2 << 20));
    let css = if margined {
        "div { margin-left: 1px; margin-right: 1px }"
    } else {
        "div { }"
    };
    file_of(dom, css)
}

/// kfxgen looks for words outside picture tokens in a paragraph's whole text at each margined
/// div round it (`_has_real_text` in `_carry_container_margins`). The text does not change
/// between divs, so it is read once here: a 10 MB paragraph under 250 margined divs costs
/// about what it costs under 250 divs without margins.
#[test]
fn a_long_paragraph_in_nested_margined_divs_is_read_once() {
    let time = |margined: bool| {
        let file = long_paragraph_in_divs(margined);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        assert_eq!(got.unwrap().blocks.len(), 1);
        took
    };
    let (plain, margined) = (time(false), time(true));
    eprintln!("10 MB paragraph in 250 divs: {plain:?} without margins, {margined:?} with");
    assert!(
        margined < 2 * plain + Duration::from_millis(200),
        "{plain:?} without margins, {margined:?} with"
    );
}

/// `n` paragraphs holding only a picture inside 250 nested divs, each div with side margins
/// of a whole number `digits + 1` long (calibre keeps a whole number's digits, and rounds a
/// fraction to six places; past 308 digits kfxgen 3641f3d reads no margin).
fn pictures_in_long_margined_divs(n: usize, digits: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..250 {
        at = dom.append_child(at, "div");
    }
    for _ in 0..n {
        let p = dom.append_child(at, "p");
        let img = dom.append_child(p, "img");
        dom.set_attr(img, "src", Some("a.png"));
    }
    let number = format!("1{}", "3".repeat(digits));
    file_of(
        dom,
        &format!("div {{ margin-left: {number}px; margin-right: {number}px }}"),
    )
}

/// A paragraph holding only a picture keeps each container's side margins as written, one
/// pair per container (`picture_boxes`), as kfxgen does. Each pair copied is charged by its
/// length, so long margins under many containers are refused after bounded work.
#[test]
fn long_margins_kept_for_pictures_in_many_divs_are_refused() {
    let got = extract(&pictures_in_long_margined_divs(1, 10)).unwrap();
    match got.blocks[0].get("picture_boxes") {
        Some(PyValue::Tuple(boxes)) => assert_eq!(boxes.len(), 250),
        other => panic!("{other:?}"),
    }
    let file = pictures_in_long_margined_divs(400, 300);
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    let start = Instant::now();
    let got = extract_blocks(&mut Walk::new(&file, &resolver, &mut serials), &opts);
    let took = start.elapsed();
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{:?}",
        got.map(|b| b.blocks.len())
    );
    assert!(took < COST_LIMIT, "{took:?}");
}

/// Spacer paragraphs between paragraphs: each is a space block the spacing pass takes out
/// while it builds the file's list, in one pass.
#[test]
fn spacers_between_paragraphs_are_spaced_in_linear_time() {
    let make = |n: usize| page(&"<p>x</p><p>\u{a0}</p>".repeat(n), "");
    allocates_linearly("spacers between paragraphs", 2_000, make);
    let got = extract(&make(3)).unwrap();
    assert_eq!(got.blocks.len(), 3);
}

/// Where kfxgen raises inside the walk (it leaves the spine item out), the port gives
/// `ItemError::Raised` with Python's exception: a paragraph's `text-align` that calibre reads
/// as a length (`compute_block_style`), and the rows below.
#[test]
fn what_kfxgen_raises_on_in_the_walk_is_raised() {
    let many_digits = format!(
        "<table border=\"{}\"><tr><td>x</td></tr></table>",
        "1".repeat(4301)
    );
    let too_large = format!(
        "<table border=\"{}\"><tr><td>x</td></tr></table>",
        "1".repeat(400)
    );
    for (body, css, exception) in [
        (
            "<p class=\"a\">x</p>",
            ".a { text-align: 5px }",
            "AttributeError",
        ),
        // `_spacer_em`: `round()` of an infinite line.
        (
            "<p>x</p><p class=\"s\">\u{a0}</p>",
            ".s { line-height: 1e400 }",
            "OverflowError",
        ),
        (
            "<p>x</p><p class=\"s\">\u{a0}</p>",
            // calibre drops `1e400px` as a size; digits past a float's range are infinite.
            concat!(
                ".s { font-size: 1",
                "00000000000000000000000000000000000000000000000000000000000000000000000000000",
                "00000000000000000000000000000000000000000000000000000000000000000000000000000",
                "00000000000000000000000000000000000000000000000000000000000000000000000000000",
                "00000000000000000000000000000000000000000000000000000000000000000000000000000",
                "px; line-height: normal }"
            ),
            "OverflowError",
        ),
        // `_attr_border_px`: `int()` of more than 4300 digits.
        (many_digits.as_str(), "", "ValueError"),
        // `_table_block`: `0.45 * int` of a border too large for a float, with no CSS border.
        (too_large.as_str(), "", "OverflowError"),
        // `_cell_block_style`: a header cell's loose text, its block style only a language.
        (
            "<table><tr><th lang=\"en\" class=\"m\"><p>a</p>loose</th></tr></table>",
            ".m { text-align: match-parent }",
            "KeyError",
        ),
        // `_walk_split_row`: `int()` of a weight `isdigit` takes and `int()` does not read.
        (
            "<table><tr><td class=\"w\">a<table><tr><td>i</td></tr></table></td></tr></table>",
            ".w { font-weight: \u{b2} }",
            "ValueError",
        ),
    ] {
        match extract(&page(body, css)) {
            Err(ItemError::Raised(r)) => assert_eq!(r.exception, exception, "{css}"),
            other => panic!("{css}: {:?}", other.map(|b| b.blocks.len())),
        }
    }
}

/// What kfxgen ad38ec8 raised on in the walk and 3641f3d reads as no value (b6d1fa5): a length
/// in `in` spelt with U+0131 read by `_box_width`, `_make_box`, `_carry_container_margins` and
/// `_rule_look` (all through `parse_css_length`), and a cell width of two points
/// (`_width_pct`). The file is walked; `unreadable_values` holds the recorded cases.
#[test]
fn what_kfxgen_raised_on_before_b6d1fa5_is_walked() {
    for (body, css) in [
        ("<div class=\"w\">x</div>", ".w { width: 2\u{131}n }"),
        (
            "<div class=\"b\"><p>x</p></div>",
            ".b { border: 1px solid; margin-left: 2\u{131}n }",
        ),
        (
            "<div class=\"m\"><p>x</p></div>",
            ".m { margin-left: 2\u{131}n }",
        ),
        ("<p>x</p><hr class=\"r\"/>", ".r { width: 2\u{131}n }"),
        ("<table><tr><td width=\"1.2.3%\">x</td></tr></table>", ""),
    ] {
        let got = extract(&page(body, css)).unwrap_or_else(|e| panic!("{css}: {e:?}"));
        assert!(!got.blocks.is_empty(), "{css}");
    }
}

/// `levels` lists nested in the body, `<list><li><list><li>…`, each item holding only the
/// next list, the last a word; the list elements get `attrs`.
fn nested_lists(
    levels: usize,
    list: &str,
    attrs: &[(&str, &str)],
    css: &str,
) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..levels {
        n = dom.append_child(n, list);
        for (k, v) in attrs {
            dom.set_attr(n, k, Some(v));
        }
        n = dom.append_child(n, "li");
    }
    dom.set_text(n, "x");
    file_of(dom, css)
}

/// The text of the paragraph inside the innermost of nested boxes.
fn innermost_text(blocks: &[Block]) -> String {
    let mut b = blocks[0].to_py();
    loop {
        let PyValue::Dict(pairs) = &b else {
            panic!("not a block: {b:?}")
        };
        let get = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v)
        };
        match get("blocks") {
            Some(PyValue::List(kids)) => b = kids[0].clone(),
            _ => return get("text").and_then(PyValue::as_str).unwrap().to_owned(),
        }
    }
}

/// Native lists as deep as `read_book` lets a tree be: a box in a box at every level, spaced
/// and keyed with no recursion, on a test thread's stack.
#[test]
fn native_lists_as_deep_as_a_book_may_nest_are_walked() {
    let levels = (deckle_limits::MAX_DEPTH - 2) / 2;
    let got = extract(&nested_lists(levels, "ul", &[], "")).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("type"), Some(&PyValue::Str("box".into())));
    assert_eq!(innermost_text(&got.blocks), "x");
}

/// `levels` of a `<div>` holding a native list whose last item holds the next level; the
/// innermost list has `inner` more items of text before that one. Every item has an id, so
/// anchor keys go into the boxes' items.
fn lists_in_divs(levels: usize, inner: usize, css: &str) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    let mut id = 0;
    let mut item = |dom: &mut deckle_kfxgen::dom::Dom, list| {
        let li = dom.append_child(list, "li");
        dom.set_attr(li, "id", Some(&format!("i{id}")));
        id += 1;
        li
    };
    for level in 0..levels {
        let div = dom.append_child(n, "div");
        let list = dom.append_child(div, "ul");
        if level + 1 == levels {
            for _ in 0..inner {
                let li = item(&mut dom, list);
                dom.set_text(li, "item");
            }
        }
        n = item(&mut dom, list);
    }
    dom.set_text(n, "item");
    file_of(dom, css)
}

/// What `extract` charges to the file's budget, allocates and takes on `file`.
fn cost_of(file: &deckle_kfxgen::book::File) -> (usize, u64, Duration) {
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    let start = Instant::now();
    let (got, bytes) =
        allocated_by(|| extract_blocks(&mut Walk::new(file, &resolver, &mut serials), &opts));
    let took = start.elapsed();
    got.unwrap();
    assert!(took < COST_LIMIT, "{took:?}");
    (budget.charged(), bytes, took)
}

/// A finished list is one box: a margined container round it carries its side margins onto
/// the box, one step, not onto each item again. Each list round a nested one copies its
/// items' texts and ids into its own box, as kfxgen's model holds them, each copy charged:
/// twice the depth costs about twice as much, not four times. 84 levels of `<div><ul><li>`
/// are as deep as `read_book` lets a tree be.
#[test]
fn nested_lists_in_margined_containers_are_worked_once() {
    let levels = (deckle_limits::MAX_DEPTH - 2) / 3;
    let margined = "div { margin: 1px 2px 3px 4px }";
    let items = 1_000 - levels;
    let (plain, _, _) = cost_of(&lists_in_divs(levels, items, ""));
    let (deep, bytes, took) = cost_of(&lists_in_divs(levels, items, margined));
    eprintln!(
        "1,000 items in {levels} lists in margined divs: {deep} units ({plain} unmargined), \
         {bytes} bytes, {took:?}"
    );
    assert!(
        deep - plain <= 2 * levels,
        "{plain} units unmargined, {deep} margined"
    );
    let (half, half_bytes, _) = cost_of(&lists_in_divs(levels / 2, items, margined));
    eprintln!("in {}: {half} units, {half_bytes} bytes", levels / 2);
    assert!(
        deep < 3 * half,
        "{half} units, then {deep} on twice the depth"
    );
    assert!(bytes < 3 * half_bytes, "{half_bytes} bytes, then {bytes}");
}

/// Native lists nested one level past that: the block walk refuses them by name, on a test
/// thread's stack, before any box is spaced.
///
/// Far past it, in a `File` built by hand, each list first reads the start of its items'
/// text (`_list_settings`), down through every list below to the first word: those reads
/// are charged, and the file's budget refuses it after bounded work, before the walk is deep
/// enough for its own refusal.
#[test]
fn native_lists_nested_past_the_limit_are_refused_not_overflowed() {
    let refused = |levels: usize| {
        let file = nested_lists(levels, "ul", &[], "");
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        assert!(took < COST_LIMIT, "{levels}: {took:?}");
        got
    };
    match refused(deckle_limits::MAX_DEPTH / 2 + 1) {
        Err(ItemError::Error(Error::TooLarge { what })) => assert!(
            what.ends_with("levels below the body"),
            "not the block walk's: {what}"
        ),
        other => panic!("{:?}", other.map(|b| b.blocks.len())),
    }
    let got = refused(10_000);
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{:?}",
        got.map(|b| b.blocks.len())
    );
}

/// Typed markers wait for the first text, however many items open before it: each item's
/// marker goes in front of the innermost item's text, the outermost first.
#[test]
fn typed_markers_of_items_that_hold_no_text_wait_for_the_next() {
    let levels = (deckle_limits::MAX_DEPTH - 2) / 2;
    // A `reversed` list is never native: it keeps typed markers. One item, numbered 1.
    let got = extract(&nested_lists(levels, "ol", &[("reversed", "")], "")).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(
        got.blocks[0].get("text"),
        Some(&PyValue::Str(format!("{}x", "1. ".repeat(levels))))
    );
}

/// kfxgen copies the waiting markers before each item (`pending_markers[:]`); the port cuts
/// them back instead, so markers as long as a book's CSS makes them are not copied once per
/// level of nesting.
#[test]
fn waiting_markers_are_not_copied_for_each_item() {
    let marker = "m".repeat(10_000);
    let css = format!("ol {{ list-style-type: \"{marker}\" }}");
    let make = |levels: usize| nested_lists(levels, "ol", &[("reversed", "")], &css);
    let got = extract(&make(2)).unwrap();
    // `style[1:-1]` of the quoted string, twice, then the text.
    assert_eq!(
        got.blocks[0].get("text"),
        Some(&PyValue::Str(format!("{marker}{marker}x")))
    );
    // Each level resolves the inherited marker a few times (linear); a copy of the waiting
    // markers at each item adds the square of the depth: 2.7 times as much on twice the
    // depth, against 2.0 (allocation counts do not depend on the machine).
    let bytes = |levels: usize| {
        let file = make(levels);
        let (got, bytes) = allocated_by(|| extract(&file));
        got.unwrap();
        bytes
    };
    let (once, twice) = (bytes(63), bytes(126));
    assert!(
        twice * 10 < once * 24,
        "{once} bytes at 63 levels, then {twice} at 126"
    );
}

/// One list of many items: its ordinals, settings and box are worked out once each.
#[test]
fn a_long_list_takes_linear_time() {
    let make = |n: usize| page(&format!("<ol>{}</ol>", "<li>item</li>".repeat(n)), "");
    allocates_linearly("items of one list", 4_000, make);
    let make = |n: usize| {
        page(
            &format!("<ol reversed=\"\">{}</ol>", "<li>item</li>".repeat(n)),
            "",
        )
    };
    allocates_linearly("items of one list with typed markers", 4_000, make);
}

/// Whether a list's items type their own markers is read from the start of each item's
/// text, once for each list round the item: items that hold no text but many empty elements,
/// in lists nested deep, are read to their end each time, as kfxgen reads them. Each node
/// read is charged, so such a file is refused after bounded work.
#[test]
fn nested_lists_of_textless_items_are_refused_after_bounded_work() {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..120 {
        n = dom.append_child(n, "ol");
        n = dom.append_child(n, "li");
        for _ in 0..2_000 {
            dom.append_child(n, "span");
        }
    }
    let file = file_of(dom, "");
    let start = Instant::now();
    let got = extract(&file);
    let took = start.elapsed();
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{:?}",
        got.map(|b| b.blocks.len())
    );
    assert!(took < COST_LIMIT, "{took:?}");
}

/// A list number the model cannot hold stops the file by name; one only read (a typed
/// marker its item spells out already) does not.
#[test]
fn list_numbers_past_what_the_port_holds() {
    let refused = |body: &str| match extract(&page(body, "")) {
        Err(ItemError::Error(Error::Unsupported { feature, .. })) => {
            assert_eq!(feature, "list numbers too large", "{body}")
        }
        other => panic!("{body}: {:?}", other.map(|b| b.blocks.len())),
    };
    let big = "9".repeat(20);
    let huge = "9".repeat(40);
    // A native list writes its start and each item's value and number.
    refused(&format!("<ol start=\"{big}\"><li>x</li></ol>"));
    refused(&format!("<ul start=\"{big}\"><li>x</li></ul>"));
    refused(&format!("<ol><li value=\"-{big}\">x</li></ol>"));
    // A typed marker is written in full within an i128, and refused past one.
    let got = extract(&page(
        &format!("<ol reversed=\"\" start=\"{big}\"><li>x</li></ol>"),
        "",
    ))
    .unwrap();
    assert_eq!(
        got.blocks[0].get("text"),
        Some(&PyValue::Str(format!("{big}. x")))
    );
    refused(&format!(
        "<ol reversed=\"\" start=\"{huge}\"><li>x</li></ol>"
    ));
    // Spelt out by hand already, past an i64, in letters: no marker, nothing to write.
    let body = "<ol type=\"a\" reversed=\"\" start=\"1744349715977154962390\">\
                <li>zzzzzzzzzzzzzzz. x</li></ol>";
    let got = extract(&page(body, "")).unwrap();
    assert_eq!(
        got.blocks[0].get("text"),
        Some(&PyValue::Str("zzzzzzzzzzzzzzz. x".into()))
    );
    // A marker no text takes (a picture alone) is never written.
    let body = format!("<ol reversed=\"\" start=\"{huge}\"><li><img src=\"a.png\"/></li></ol>");
    assert_eq!(extract(&page(&body, "")).unwrap().blocks.len(), 1);
}

/// Typed markers, on lists Previewer was not probed on: what the pinned `_list_marker`,
/// `_take_marker` and `_list_settings` give, read from the Python (no dump has these).
#[test]
fn typed_markers_follow_kfxgen_s_rules() {
    let css = ".b { display: block } .n { list-style-type: decimal } \
               .q { list-style-type: \"\u{2192} \" } .none { list-style-type: none }";
    let texts = |body: &str| -> Vec<String> {
        let got = extract(&page(body, css)).unwrap();
        got.blocks
            .iter()
            .map(|b| b.get("text").and_then(PyValue::as_str).unwrap().to_owned())
            .collect()
    };
    let want = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    // `reversed` counts down from the number of items.
    assert_eq!(
        texts("<ol reversed=\"\"><li>a</li><li>b</li></ol>"),
        want(&["2. a", "1. b"])
    );
    // Roman and letters stop at 1: 0 and below are decimal.
    assert_eq!(
        texts("<ol reversed=\"\" start=\"1\" type=\"i\"><li>a</li><li>b</li><li>c</li></ol>"),
        want(&["i. a", "0. b", "-1. c"])
    );
    assert_eq!(
        texts("<ol reversed=\"\" type=\"A\"><li value=\"28\">a</li><li>b</li></ol>"),
        want(&["AB. a", "AA. b"])
    );
    // An item set to display as a block shows no marker, and makes the list typed.
    assert_eq!(
        texts("<ul><li class=\"b\">a</li><li>b</li></ul>"),
        want(&["a", "\u{2022} b"])
    );
    // An item that types its own number or bullet keeps it, and makes the list typed.
    assert_eq!(
        texts("<ol reversed=\"\"><li>1. a</li></ol>"),
        want(&["1. a"])
    );
    assert_eq!(texts("<ul><li>\u{2022} a</li></ul>"), want(&["\u{2022} a"]));
    // Mixed styles: typed, each item numbered among the list's items.
    assert_eq!(
        texts("<ul><li>a</li><li class=\"n\">b</li></ul>"),
        want(&["\u{2022} a", "2. b"])
    );
    // A quoted string is the marker.
    assert_eq!(
        texts("<ul class=\"q\"><li>a</li></ul>"),
        want(&["\u{2192} a"])
    );
    // No markers in right-to-left text: plain paragraphs, no box.
    assert_eq!(
        texts("<ul class=\"none\" dir=\"rtl\"><li>a</li></ul>"),
        want(&["a"])
    );
    // A marker no text takes is dropped at the end of its item.
    assert_eq!(
        texts("<ol reversed=\"\"><li><img src=\"a.png\"/></li><li>b</li></ol>")[1],
        "1. b"
    );
}

/// The walk's blocks of `body` styled by `css`, before spacing.
pub(crate) fn before_spacing(body: &str, css: &str) -> Vec<Block> {
    let file = page(body, css);
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    blocks_before_spacing(&mut Walk::new(&file, &resolver, &mut serials), &opts)
        .unwrap()
        .blocks
}

/// What no dump holds: an `<hr>` that draws nothing is space (its margins and height as the
/// pinned `_hidden_rule_em` gives them for the style the port resolves), a closing rule's id
/// ends the file without naming a block after it, spacers after a closing rule are its
/// trailing space (the pinned `_space_between` on the same blocks gives 1.9125), and a margin
/// of `0` is a rule's own, not calibre's 0.5em.
#[test]
fn rules_no_dump_holds_are_written_as_kfxgen_writes_them() {
    let f = |x: f64| Some(PyValue::Float(x));
    let space = |b: &Block| {
        assert_eq!(b.get("type"), Some(&PyValue::Str("space".into())));
        ["margin", "line", "height", "margin_after"].map(|k| b.get(k).cloned())
    };
    let body = "<p>a</p><hr class=\"n\"/><p>b</p>";
    let got = before_spacing(body, ".n { border: none }");
    assert_eq!(space(&got[1]), [f(0.3), f(0.0), f(0.0), f(0.0)]);
    assert_eq!(
        extract(&page(body, ".n { border: none }"))
            .unwrap()
            .blocks
            .len(),
        2
    );
    let got = before_spacing(body, ".n { border: none; height: 4px; margin: 1em 0 2em }");
    assert_eq!(space(&got[1]), [f(0.6), f(0.0), f(0.15), f(1.2)]);

    let got = extract(&page("<p>a</p><hr id=\"r\"/>", "")).unwrap();
    assert_eq!(got.trailing_ids, Vec::<String>::new());
    assert_eq!(got.end_ids, ["r"]);
    let ids = |b: &Block| b.get("anchor_ids").cloned();
    assert_eq!(
        ids(&got.blocks[0]),
        Some(PyValue::List(vec![PyValue::Str("r".into())]))
    );
    assert_eq!(ids(&got.blocks[1]), Some(PyValue::List(Vec::new())));

    let got = extract(&page("<p>a</p><hr/><p>\u{a0}</p>", "")).unwrap();
    let rule = &got.blocks[1];
    assert_eq!(rule.get("trailing_space").cloned(), f(1.9125));
    let above = |b: &Block| b.get("rule").and_then(|r| r.get("space_above")).cloned();
    assert_eq!(above(rule), f(1.0));

    let got = before_spacing("<p>a</p><hr class=\"m\"/><p>b</p>", ".m { margin: 0 }");
    let below = |b: &Block| b.get("rule").and_then(|r| r.get("space_below")).cloned();
    assert_eq!((above(&got[1]), below(&got[1])), (f(0.0), f(0.0)));
}

/// Rules one after another, each with an id, every other one drawing nothing: each is read
/// once, its ids wait for the paragraph after them all, and the space between is linear.
#[test]
fn rules_in_a_row_take_linear_time() {
    let make = |n: usize| {
        let mut body = String::new();
        for i in 0..n {
            let class = if i % 2 == 0 { "" } else { " class=\"n\"" };
            body.push_str(&format!("<hr id=\"r{i}\"{class}/>"));
        }
        body.push_str("<p>after</p>");
        page(&body, ".n { border: none }")
    };
    allocates_linearly("rules", 3_000, make);
    let got = extract(&make(4)).unwrap();
    assert_eq!(got.blocks.len(), 3);
    let ids = got.blocks[2].get("anchor_ids").unwrap();
    assert_eq!(ids.as_list().map(<[PyValue]>::len), Some(4));
}

/// The walk of `body` styled by `css`, before spacing, with the margins noted beside its
/// blocks, `toc` the ids contents entries name.
fn walked_with(body: &str, css: &str, toc: &[&str]) -> BeforeSpacing {
    let file = page(body, css);
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let toc: HashSet<String> = toc.iter().map(|t| (*t).to_owned()).collect();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &toc,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    blocks_before_spacing(&mut Walk::new(&file, &resolver, &mut serials), &opts).unwrap()
}

/// `repr` of a value the model holds, for the box values below.
fn show(v: Option<&PyValue>) -> String {
    match v {
        None => "absent".into(),
        Some(PyValue::None) => "None".into(),
        Some(PyValue::Bool(b)) => if *b { "True" } else { "False" }.into(),
        Some(PyValue::Float(f)) => format!("{f:?}"),
        Some(PyValue::Str(s)) => format!("'{s}'"),
        Some(PyValue::Tuple(items)) => {
            let inner: Vec<String> = items.iter().map(|i| show(Some(i))).collect();
            format!("({})", inner.join(", "))
        }
        Some(PyValue::Dict(pairs)) => {
            let inner: Vec<String> = pairs
                .iter()
                .map(|(k, v)| format!("{}: {}", show(Some(k)), show(Some(v))))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
        Some(other) => format!("{other:?}"),
    }
}

/// A box block's kids, as the model holds them.
fn kids(b: &Block) -> Vec<PyValue> {
    match b.to_py().get("blocks") {
        Some(PyValue::List(kids)) => kids.clone(),
        other => panic!("not a box: {other:?}"),
    }
}

/// What no dump holds, each value read from the pinned `_make_box`, `_note_box_margins`,
/// `_note_padding`, `_note_margins`, `_carry_container_margins` and `_space_between` for the
/// style the port resolves (not run: they are closures of `extract_blocks_from_html`, which
/// needs Calibre's resolver). The trailing space 1.9125 is the pinned `_space_between`'s on
/// a rule and a spacer, as in `rules_no_dump_holds_are_written_as_kfxgen_writes_them`.
#[test]
fn boxes_no_dump_holds_are_made_as_kfxgen_makes_them() {
    let bx = |b: &Block, key: &str| show(b.get("box").and_then(|d| d.get(key)));
    let keys = |b: &Block| match b.to_py() {
        PyValue::Dict(pairs) => pairs
            .iter()
            .map(|(k, _)| k.as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
        _ => unreachable!(),
    };

    // A clear set on the container's first block moves to the box, after `break_before`.
    let got = walked_with(
        "<div class=\"b\"><p class=\"c\">x</p></div>",
        ".b { border: 1px solid } .c { clear: left }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(keys(b)[..4], ["type", "break_before", "clear", "text"]);
    assert_eq!(show(b.get("clear")), "'left'");
    assert_eq!(show(kids(b)[0].get("clear")), "absent");

    // A contents entry naming a block past the first keeps the blocks flat; one naming the
    // first does not.
    let body = "<div class=\"b\"><p id=\"f\">x</p><p id=\"t\">y</p></div>";
    let css = ".b { border: 1px solid }";
    assert_eq!(walked_with(body, css, &["t"]).blocks.len(), 2);
    assert_eq!(walked_with(body, css, &["f"]).blocks.len(), 1);

    // A leaf box: the paragraph's side margins and its `set_here` go to the box.
    let got = walked_with(
        "<p class=\"b\" dir=\"rtl\">x</p>",
        ".b { border: 1px solid; margin-left: 2em }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(bx(b, "margin_left"), "6.25");
    assert_eq!(bx(b, "margin_right"), "None");
    let kid = &kids(b)[0];
    let style = kid.get("block_style");
    assert_eq!(show(style.and_then(|s| s.get("margin_left"))), "None");
    assert_eq!(show(style.and_then(|s| s.get("margin_right"))), "None");
    let bidi = style.and_then(|s| s.get("bidi"));
    assert_eq!(show(bidi.and_then(|d| d.get("direction"))), "'rtl'");
    assert_eq!(show(bidi.and_then(|d| d.get("set_here"))), "absent");
    assert_eq!(
        show(
            b.get("box")
                .and_then(|d| d.get("bidi"))
                .and_then(|d| d.get("set_here"))
        ),
        "('direction', 'unicode_bidi')"
    );

    // A padding in % stays one, and stops the margin inside from meeting the box's on that
    // side.
    let got = walked_with(
        "<div class=\"b\"><p>x</p></div>",
        ".b { border-left: 1px solid; padding: 5% 0 0 0; margin: 1em 0 }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(
        bx(b, "padding"),
        "{'top': ('%', 5.0), 'right': 0.0, 'bottom': 0.0, 'left': 0.0}"
    );
    // The paragraph's margin-bottom (calibre's 1em) met the box's; its top one did not.
    assert_eq!(got.margins.get(&b.id()), Some(&[1.0, 1.0]));
    assert_eq!(got.margins.len(), 2);
    assert!(
        got.margins.values().any(|m| *m == [1.0, 0.0]),
        "{:?}",
        got.margins
    );

    // A vertical box: the margins of the blocks inside meet its own right (`start`) and left
    // (`end`), not its top and bottom.
    let got = walked_with(
        "<div data-kfxgen-vertical=\"1\" class=\"v\"><p class=\"m\">x</p></div>",
        ".v { margin-left: 3em; margin-right: 0.5em } .m { margin: 1em 0 2em }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(
        (bx(b, "vertical"), bx(b, "start"), bx(b, "end")),
        ("True".into(), "1.0".into(), "3.0".into())
    );
    assert_eq!(
        (bx(b, "margin_left"), bx(b, "margin_right")),
        ("None".into(), "None".into())
    );
    assert_eq!(got.margins.get(&b.id()), Some(&[0.0, 0.0]));
    assert_eq!(
        got.margins.values().filter(|m| **m == [0.0, 0.0]).count(),
        got.margins.len()
    );

    // A spacer after the last block meets its margin-bottom first: it stays the block's.
    let got = walked_with(
        "<div class=\"b\"><p class=\"m\">x</p><p>\u{a0}</p></div>",
        ".b { background-color: #eee } .m { margin-bottom: 2em }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(got.margins.get(&b.id()), Some(&[1.0, 0.0]));
    assert!(
        got.margins.values().any(|m| *m == [0.0, 2.0]),
        "{:?}",
        got.margins
    );

    // A horizontal block in two padded wrappers: the second padding is added to the first.
    let got = walked_with(
        "<div class=\"o\"><div class=\"i\"><div data-kfxgen-horizontal=\"1\">x</div></div></div>",
        ".i { padding-top: 1em } .o { padding-top: 2em }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(
        (
            bx(b, "before_inner"),
            bx(b, "before_fixed"),
            bx(b, "before")
        ),
        ("0.0".into(), "3.0".into(), "0.0".into())
    );
    // And in two wrappers with margins: they meet.
    let got = walked_with(
        "<div class=\"o\"><div class=\"i\"><div data-kfxgen-horizontal=\"1\">x</div></div></div>",
        ".i { margin-top: 1em } .o { margin-top: 2em }",
        &[],
    );
    assert_eq!(bx(&got.blocks[0], "before"), "2.0");

    // A margined container round a box adds its side margins to the box's.
    let got = walked_with(
        "<div class=\"m\"><div class=\"b\">x</div></div>",
        ".m { margin-left: 2em; margin-right: 10% } .b { border: 1px solid; margin-left: 1em }",
        &[],
    );
    let b = &got.blocks[0];
    assert_eq!(
        (bx(b, "margin_left"), bx(b, "margin_right")),
        ("9.375".into(), "10.0".into())
    );

    // A bordered container of nothing but a spacer is no box.
    let got = walked_with(
        "<div class=\"b\"><p>\u{a0}</p></div>",
        ".b { border: 1px solid }",
        &[],
    );
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(show(got.blocks[0].get("type")), "'space'");

    // Spacers after a rule that ends a bordered box: in its padding, below the rule.
    let got = extract(&page(
        "<div class=\"b\"><p>x</p><hr/><p>\u{a0}</p></div>",
        ".b { border: 1px solid }",
    ))
    .unwrap();
    let b = &got.blocks[0];
    assert_eq!(
        bx(b, "padding"),
        "{'top': 0.0, 'right': 0.0, 'bottom': 1.9125, 'left': 0.0}"
    );
    assert_eq!(show(kids(b)[1].get("trailing_space")), "absent");
    // In a vertical box with no edge: after it, along its axis, meeting what its last
    // paragraph's margin left there.
    let got = extract(&page(
        "<div data-kfxgen-vertical=\"1\"><p>x</p><hr/><p>\u{a0}</p></div>",
        "",
    ))
    .unwrap();
    let b = &got.blocks[0];
    assert_eq!(
        (bx(b, "start"), bx(b, "end")),
        ("1.0".into(), "1.9125".into())
    );
}

/// `deep` bordered `<div>`s nested in the body, a paragraph at the bottom: a box in a box at
/// every level.
fn nested_boxes(deep: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..deep {
        n = dom.append_child(n, "div");
    }
    let p = dom.append_child(n, "p");
    dom.set_text(p, "x");
    file_of(dom, "div { border: 1px solid; margin: 1em 0 }")
}

/// Bordered boxes as deep as `read_book` lets a tree be: made, spaced and keyed with no
/// recursion, on a test thread's stack. (kfxgen itself raises `RecursionError` at about 249
/// nested divs: DIVERGENCES, "The block walk".)
#[test]
fn bordered_boxes_as_deep_as_a_book_may_nest_are_walked() {
    let deep = deckle_limits::MAX_DEPTH - 2;
    let got = extract(&nested_boxes(deep)).unwrap();
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("type"), Some(&PyValue::Str("box".into())));
    assert_eq!(innermost_text(&got.blocks), "x");
    let mut levels = 0;
    let mut b = got.blocks[0].to_py();
    while let Some(PyValue::List(kids)) = b.get("blocks") {
        levels += 1;
        b = kids[0].clone();
    }
    assert_eq!(levels, deep);
}

/// Bordered boxes nested one level past that, and 20,000 levels in a `File` built by hand:
/// the block walk refuses them by name before any box is made (each is made at its element's
/// end), within the time limit.
#[test]
fn bordered_boxes_nested_past_the_limit_are_refused_not_overflowed() {
    for deep in [deckle_limits::MAX_DEPTH, 20_000] {
        let file = nested_boxes(deep);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        match &got {
            Err(ItemError::Error(Error::TooLarge { what })) => assert!(
                what.ends_with("levels below the body"),
                "not the block walk's: {what}"
            ),
            other => panic!("{deep}: {:?}", other.as_ref().map(|b| b.blocks.len())),
        }
        assert!(took < COST_LIMIT, "{deep}: {took:?}");
    }
}

/// `levels` of a `<div class="m">` holding a `<div class="b">`, the innermost holding `n`
/// paragraphs, each with an id.
fn boxes_in_divs(levels: usize, n: usize, css: &str) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..levels {
        at = dom.append_child(at, "div");
        dom.set_attr(at, "class", Some("m"));
        at = dom.append_child(at, "div");
        dom.set_attr(at, "class", Some("b"));
    }
    for i in 0..n {
        let p = dom.append_child(at, "p");
        dom.set_attr(p, "id", Some(&format!("p{i}")));
        dom.set_text(p, "item");
    }
    file_of(dom, css)
}

/// A finished box is one block: a margined container round it carries its side margins onto
/// the box, one step, not onto each paragraph again, and the next box round it looks at one
/// kid. Each box copies its kids' texts and ids into its own, as kfxgen's model holds them,
/// each copy charged: twice the depth costs about twice as much, not four times. 127 levels
/// of `<div class="m"><div class="b">` are as deep as the walk goes.
#[test]
fn nested_boxes_in_margined_containers_are_worked_once() {
    let levels = (deckle_limits::MAX_DEPTH - 2) / 2;
    let boxed = ".b { border: 1px solid }";
    let margined = ".b { border: 1px solid } .m { margin: 1px 2px 3px 4px }";
    let n = 1_000;
    let (plain, _, _) = cost_of(&boxes_in_divs(levels, n, boxed));
    let (deep, bytes, took) = cost_of(&boxes_in_divs(levels, n, margined));
    eprintln!(
        "{n} paragraphs in {levels} boxes in margined divs: {deep} units ({plain} unmargined), \
         {bytes} bytes, {took:?}"
    );
    assert!(
        deep - plain <= 2 * levels,
        "{plain} units unmargined, {deep} margined"
    );
    let (half, half_bytes, half_took) = cost_of(&boxes_in_divs(levels / 2, n, margined));
    eprintln!(
        "in {}: {half} units, {half_bytes} bytes, {half_took:?}",
        levels / 2
    );
    assert!(
        deep < 3 * half,
        "{half} units, then {deep} on twice the depth"
    );
    assert!(bytes < 3 * half_bytes, "{half_bytes} bytes, then {bytes}");
}

/// One long paragraph in 250 nested `<div>`s, each with a width or none.
fn long_paragraph_in_sized_divs(sized: bool) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..250 {
        at = dom.append_child(at, "div");
    }
    let p = dom.append_child(at, "p");
    dom.set_text(p, &"word ".repeat(2 << 20));
    file_of(
        dom,
        if sized {
            "div { width: 50% }"
        } else {
            "div { }"
        },
    )
}

/// kfxgen looks for a picture in the whole text of every block a sized `<div>` made
/// (`_IMG_TOKEN_RE.search` in `_make_box`). With none there is no box, so the paragraph is
/// looked at again by each sized div round it; what is in its text is read once here: a
/// 10 MB paragraph under 250 sized divs costs about what it costs under 250 plain ones.
#[test]
fn a_long_paragraph_in_nested_sized_divs_is_read_once() {
    let time = |sized: bool| {
        let file = long_paragraph_in_sized_divs(sized);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        assert_eq!(got.unwrap().blocks.len(), 1);
        took
    };
    let (plain, sized) = (time(false), time(true));
    eprintln!("10 MB paragraph in 250 divs: {plain:?} without a width, {sized:?} with");
    assert!(
        sized < 2 * plain + Duration::from_millis(200),
        "{plain:?} without a width, {sized:?} with"
    );
}

/// Widths, paddings, margins, borders and font sizes past what a float holds, negative, NaN
/// or over 100%, on bordered, sized and turned boxes: each page is walked and spaced without a
/// panic (kfxgen's answer for each is the dump-tested arithmetic on the same values).
#[test]
fn odd_box_values_do_not_panic() {
    let huge = "9".repeat(400);
    let values = [
        format!("width: {huge}%"),
        format!("width: {huge}px"),
        "width: -5%".to_owned(),
        "width: 250%".to_owned(),
        "width: 0.0000000000000000000000000000001px".to_owned(),
        format!("padding: {huge}px {huge}em {huge}% 0"),
        format!("margin: {huge}em {huge}% -{huge}px {huge}%"),
        format!("margin-left: {huge}%; margin-right: -{huge}%"),
        format!("border: {huge}px solid red"),
        "border: 1px solid rgb(300, -1, 2)".to_owned(),
        format!("font-size: {huge}px; padding: 1em; margin: 1em"),
        "font-size: 0.0001px; padding: 1em; margin: 1em".to_owned(),
        "float: left; width: 50%; margin: auto".to_owned(),
    ];
    for v in &values {
        for body in [
            "<div class=\"b\"><p>x</p><img src=\"a.png\"/></div>",
            "<p class=\"b\">x</p>",
            "<div class=\"m\"><div class=\"b\" data-kfxgen-vertical=\"1\"><p>x</p></div></div>",
            "<div class=\"m\"><div class=\"b\" data-kfxgen-horizontal=\"1\">x</div></div>",
        ] {
            let css = format!(".b {{ border: 1px solid; {v} }} .m {{ {v} }}");
            let _ = extract(&page(body, &css));
        }
    }
}

/// A `<table>` of `rows` rows of `cols` cells in a `<tbody>`, each cell filled by `fill`.
fn table_of(
    rows: usize,
    cols: usize,
    css: &str,
    fill: impl Fn(&mut deckle_kfxgen::dom::Dom, deckle_kfxgen::dom::NodeId, usize),
) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let table = dom.append_child(body, "table");
    let tbody = dom.append_child(table, "tbody");
    let mut i = 0;
    for _ in 0..rows {
        let tr = dom.append_child(tbody, "tr");
        for _ in 0..cols {
            let td = dom.append_child(tr, "td");
            fill(&mut dom, td, i);
            i += 1;
        }
    }
    file_of(dom, css)
}

/// The table block of a file of one table.
fn table_rows(got: &FileBlocks) -> Vec<PyValue> {
    assert_eq!(got.blocks.len(), 1, "one table block");
    match got.blocks[0]
        .to_py()
        .get("table")
        .and_then(|t| t.get("rows"))
    {
        Some(PyValue::List(rows)) => rows.clone(),
        other => panic!("no rows: {other:?}"),
    }
}

/// The refusal of the file's style text budget, which a table's cells are charged to.
fn is_over_budget<T>(got: &Result<T, ItemError>) -> bool {
    matches!(got, Err(ItemError::Error(Error::Book(deckle_kfxgen::book::Error::TooLarge { what })))
        if what.contains("500000 declarations"))
}

/// A table of `cells` cells of a word each, in rows of 10, with a border on every cell.
fn bordered_table(cells: usize) -> deckle_kfxgen::book::File {
    table_of(cells / 10, 10, "td { border: 1px solid }", |dom, td, i| {
        dom.set_attr(td, "id", Some(&format!("c{i}")));
        dom.set_text(td, "cell");
    })
}

/// 200,000 cells (20,000 rows of 10): each of a table's cells is charged three units of the
/// file's style text budget from a count of the tree, before anything is resolved, so this
/// table is refused by the budget after one pass over its elements.
#[test]
fn a_table_of_200000_cells_stays_under_the_cost_limit() {
    let file = bordered_table(200_000);
    let start = Instant::now();
    let got = extract(&file);
    let took = start.elapsed();
    assert!(is_over_budget(&got), "{:?}", got.map(|b| b.blocks.len()));
    assert!(took < COST_LIMIT, "{took:?}");
}

/// 20,000 cells (2,000 rows of 10) are one table block, made in time linear in the cells:
/// every cell is walked once, and nothing scans earlier rows or cells again.
#[test]
fn a_table_of_20000_cells_converts_under_the_cost_limit() {
    let file = bordered_table(20_000);
    let start = Instant::now();
    let got = extract(&file).expect("converts");
    let took = start.elapsed();
    assert_eq!(table_rows(&got).len(), 2_000);
    assert!(took < COST_LIMIT, "{took:?}");
}

/// `<table><tbody><tr><td>` nested `levels` times; in the innermost cell a table of `rows`
/// rows of ten cells of a word.
fn tables_in_cells(levels: usize, rows: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = body;
    for _ in 0..levels {
        let table = dom.append_child(at, "table");
        let tbody = dom.append_child(table, "tbody");
        let tr = dom.append_child(tbody, "tr");
        at = dom.append_child(tr, "td");
    }
    let table = dom.append_child(at, "table");
    let tbody = dom.append_child(table, "tbody");
    for _ in 0..rows {
        let tr = dom.append_child(tbody, "tr");
        for _ in 0..10 {
            let td = dom.append_child(tr, "td");
            dom.set_text(td, "x");
        }
    }
    file_of(dom, "")
}

/// A table holding a table is written as rows, each row holding one split round it, so the
/// innermost table is a native table block and each table round it is counted in
/// `tables_seen`. Tables nested in cells as deep as a book may nest are walked on the walk's
/// own stack; 5,000 levels (20,000 elements) in a `File` built by hand are refused by depth.
/// Each table's cells are counted once, not once for each table round them: 62 tables round
/// one of 10,000 cells take 30,000 units for the cells, not 1.9 million (which the budget
/// refuses).
#[test]
fn tables_nested_in_cells_are_counted_once() {
    let levels = (deckle_limits::MAX_DEPTH - 2) / 4 - 1;
    for rows in [1, 1_000] {
        let file = tables_in_cells(levels, rows);
        let start = Instant::now();
        let got = extract(&file).unwrap_or_else(|e| panic!("{rows}: {e:?}"));
        let took = start.elapsed();
        assert_eq!(table_rows(&got).len(), rows);
        assert_eq!(got.tables_seen, vec![got.blocks[0].id(); levels]);
        assert!(took < COST_LIMIT, "{rows}: {took:?}");
    }
    let start = Instant::now();
    match extract(&tables_in_cells(5_000, 1)) {
        Err(ItemError::Error(Error::TooLarge { what })) => {
            assert!(what.ends_with("levels below the body"), "{what}");
        }
        other => panic!("{:?}", other.map(|b| b.blocks.len())),
    }
    assert!(start.elapsed() < COST_LIMIT, "{:?}", start.elapsed());
}

/// A row nested in `groups` `<tbody>`s, its one cell holding two paragraphs.
fn rows_in_nested_groups(groups: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut at = dom.append_child(body, "table");
    for _ in 0..groups {
        at = dom.append_child(at, "tbody");
    }
    let tr = dom.append_child(at, "tr");
    let td = dom.append_child(tr, "td");
    for word in ["a", "b"] {
        let p = dom.append_child(td, "p");
        dom.set_text(p, word);
    }
    file_of(dom, "")
}

/// `take` follows row groups nested in row groups (kfxgen recurses once per group; here a
/// stack). As deep as the walk goes, the row is built and its cell walked; past it, and at
/// 20,000 levels in a `File` built by hand, the walk refuses the table by name.
#[test]
fn row_groups_nested_as_deep_as_the_walk_goes_are_built() {
    // body > table (1) > tbody... > tr > td > p: the paragraphs at MAX_DEPTH.
    let groups = deckle_limits::MAX_DEPTH - 4;
    let got = extract(&rows_in_nested_groups(groups)).unwrap();
    let rows = table_rows(&got);
    assert_eq!(rows.len(), 1);
    let cell = &rows[0].get("cells").and_then(PyValue::as_list).unwrap()[0];
    assert_eq!(cell.get("text"), Some(&PyValue::Str("a b".into())));
    for groups in [groups + 1, 20_000] {
        let file = rows_in_nested_groups(groups);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        match &got {
            Err(ItemError::Error(Error::TooLarge { what })) => {
                assert!(what.ends_with("levels below the body"), "{what}");
            }
            other => panic!("{groups}: {:?}", other.as_ref().map(|b| b.blocks.len())),
        }
        assert!(took < COST_LIMIT, "{groups}: {took:?}");
    }
}

/// A cell holding a paragraph and `deep` nested `<div>`s round another: walked as the body
/// is, with the walk's own stack.
fn deep_cell(deep: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let table = dom.append_child(body, "table");
    let tr = dom.append_child(table, "tr");
    let td = dom.append_child(tr, "td");
    let p = dom.append_child(td, "p");
    dom.set_text(p, "a");
    let mut at = td;
    for _ in 0..deep {
        at = dom.append_child(at, "div");
    }
    let p = dom.append_child(at, "p");
    dom.set_text(p, "b");
    file_of(dom, "div { margin: 0 }")
}

/// A cell's blocks as deep as the walk goes are walked into the cell's paragraphs; one level
/// deeper, and 20,000 levels in a `File` built by hand, are refused by the walk, not
/// overflowed.
#[test]
fn cells_holding_blocks_as_deep_as_the_walk_goes_are_walked() {
    // body > table (1) > tr > td > div... > p: the last paragraph at MAX_DEPTH.
    let deep = deckle_limits::MAX_DEPTH - 4;
    let got = extract(&deep_cell(deep)).unwrap();
    let rows = table_rows(&got);
    let cell = &rows[0].get("cells").and_then(PyValue::as_list).unwrap()[0];
    assert_eq!(cell.get("text"), Some(&PyValue::Str("a b".into())));
    for deep in [deep + 1, 20_000] {
        let file = deep_cell(deep);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        match &got {
            Err(ItemError::Error(Error::TooLarge { what })) => {
                assert!(what.ends_with("levels below the body"), "{what}");
            }
            other => panic!("{deep}: {:?}", other.as_ref().map(|b| b.blocks.len())),
        }
        assert!(took < COST_LIMIT, "{deep}: {took:?}");
    }
}

/// Spans are clamped to 1..1000 (`_span_attr`) before any work: a colspan of 10^30 on 10,000
/// cells makes the table too wide to be native after one cell (`_table_width` stops past 24
/// columns); a rowspan of 10^30 on a 1,001-row native table is 1000, carried down one column,
/// and ends at its row group's last row (`clamp_rowspans`); a span past 4300 digits is 1.
#[test]
fn huge_spans_take_bounded_work() {
    let huge = "1".repeat(31);
    let wide = table_of(1, 10_000, "", |dom, td, _| {
        dom.set_attr(td, "colspan", Some(&huge));
        dom.set_text(td, "x");
    });
    let start = Instant::now();
    let got = extract(&wide).expect("written as a row");
    assert!(start.elapsed() < COST_LIMIT, "{:?}", start.elapsed());
    assert_eq!(got.blocks.len(), 1);
    assert_eq!(got.blocks[0].get("row"), Some(&PyValue::Bool(true)));

    // 1,001 rows of 4 columns, the first cell of the first row spanning the rows below,
    // which hold 3 cells each.
    let long = |rowspan: &str| {
        let (mut dom, body) = empty_page();
        let table = dom.append_child(body, "table");
        let tbody = dom.append_child(table, "tbody");
        for row in 0..1_001 {
            let tr = dom.append_child(tbody, "tr");
            for col in 0..4 {
                if row > 0 && col == 3 {
                    continue;
                }
                let td = dom.append_child(tr, "td");
                if row == 0 && col == 0 {
                    dom.set_attr(td, "rowspan", Some(rowspan));
                }
                dom.set_text(td, "x");
            }
        }
        file_of(dom, "")
    };
    for (rowspan, want) in [(huge.as_str(), 1000), (&"9".repeat(5000), 1), ("-5", 1)] {
        let file = long(rowspan);
        let start = Instant::now();
        let got = extract(&file);
        let took = start.elapsed();
        let got = got.unwrap_or_else(|e| panic!("{rowspan:.10}: {e:?}"));
        let rows = table_rows(&got);
        let first = &rows[0].get("cells").and_then(PyValue::as_list).unwrap()[0];
        assert_eq!(
            first.get("rowspan"),
            Some(&PyValue::Int(want)),
            "{rowspan:.10}"
        );
        assert!(took < COST_LIMIT, "{rowspan:.10}: {took:?}");
    }
}

/// Each width a `<col span>` repeats is a value in the model (up to 1,000 per `<col>`), each
/// charged to the file's budget before it is made: 2,000 `<col span="1000">` (two million
/// widths) are refused after about half of them.
#[test]
fn widths_repeated_by_col_spans_are_charged() {
    let (mut dom, body) = empty_page();
    let table = dom.append_child(body, "table");
    let group = dom.append_child(table, "colgroup");
    for _ in 0..2_000 {
        let col = dom.append_child(group, "col");
        dom.set_attr(col, "span", Some("1000"));
    }
    let tr = dom.append_child(table, "tr");
    let td = dom.append_child(tr, "td");
    dom.set_text(td, "x");
    let file = file_of(dom, "");
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let none = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &none,
        note_ids: &HashSet::new(),
        link_targets: &none,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    let start = Instant::now();
    let (got, bytes) =
        allocated_by(|| extract_blocks(&mut Walk::new(&file, &resolver, &mut serials), &opts));
    let took = start.elapsed();
    eprintln!(
        "2,000 col spans of 1,000: {:?}, {bytes} bytes, {took:?}",
        got.as_ref().err()
    );
    assert!(is_over_budget(&got), "{:?}", got.map(|b| b.blocks.len()));
    assert!(took < COST_LIMIT, "{took:?}");
}

/// An id still waiting at a paragraph cell's end goes on its last block with text, not on a
/// rule after it, which the cell drops; every rule keeps its own empty list (kfxgen 6fe3d9e,
/// whose `extract_blocks_from_html` gives the same for both cells, run by name).
#[test]
fn an_id_after_a_cell_s_last_rule_stays_in_its_cell() {
    for cell in [
        "<p>a</p><p>b</p><hr id=\"z\"/>",
        "<p>a</p><p>b</p><hr/><a id=\"z\"></a>",
    ] {
        let file = page(
            &format!("<hr/><table><tr><td>{cell}</td><td>c</td></tr></table><hr/>"),
            "",
        );
        let got = extract(&file).unwrap_or_else(|e| panic!("{cell}: {e:?}"));
        let blocks: Vec<PyValue> = got.blocks.iter().map(|b| b.to_py()).collect();
        let ids = |b: &PyValue| b.get("anchor_ids").cloned();
        let z = Some(PyValue::List(vec![PyValue::Str("z".into())]));
        let none = Some(PyValue::List(Vec::new()));
        let rules: Vec<&PyValue> = blocks.iter().filter(|b| b.get("rule").is_some()).collect();
        assert_eq!(rules.len(), 2, "{cell}");
        for rule in rules {
            assert_eq!(ids(rule), none, "{cell}");
        }
        let table_block = blocks
            .iter()
            .find(|b| b.get("table").is_some())
            .unwrap_or_else(|| panic!("{cell}: no table block"));
        assert_eq!(ids(table_block), z, "{cell}");
        let table = table_block.get("table").expect("table");
        let cells = table.get("rows").and_then(|r| r.as_list()).expect("rows")[0]
            .get("cells")
            .and_then(|c| c.as_list())
            .expect("cells")
            .to_vec();
        let paragraphs = cells[0]
            .get("paragraphs")
            .and_then(|p| p.as_list())
            .expect("paragraphs");
        let got: Vec<_> = paragraphs.iter().map(ids).collect();
        assert_eq!(got, [none, z], "{cell}");
    }
}

/// An empty anchor after a row goes on the row's first block (`_walk_container`'s `follow`):
/// a space block, which spacing takes out with the id, or a rule, which alone keeps it. Each
/// rule and space has its own list since kfxgen 6fe3d9e, so no other block gets it (kfxgen's
/// `extract_blocks_from_html` run by name gives the same ids).
#[test]
fn an_id_after_a_row_lands_on_its_first_block_alone() {
    let ids = |body: &str| -> Vec<(String, PyValue)> {
        let got = extract(&page(body, "")).unwrap_or_else(|e| panic!("{body}: {e:?}"));
        got.blocks
            .iter()
            .map(|b| b.to_py())
            .map(|b| {
                let kind = match b.get("type") {
                    Some(PyValue::Str(t)) => t.clone(),
                    _ => b
                        .get("text")
                        .and_then(PyValue::as_str)
                        .unwrap_or("")
                        .to_owned(),
                };
                (kind, b.get("anchor_ids").cloned().unwrap_or(PyValue::None))
            })
            .collect()
    };
    let list = |v: &[&str]| PyValue::List(v.iter().map(|s| PyValue::Str((*s).into())).collect());
    assert_eq!(
        ids(
            "<table><tr style=\"display: none\"><td>h</td></tr><tr><td>&#160;</td></tr>\
             <a id=\"x\"></a><tr><td>b</td></tr><a id=\"z\"></a></table>"
        ),
        [("b".to_owned(), list(&["z"]))]
    );
    assert_eq!(
        ids(
            "<table><tr><td><hr/><table><tr><td>i</td></tr></table></td></tr><a id=\"x\"></a>\
             <tr><td>b</td></tr><a id=\"z\"></a></table><hr/><p>after</p>"
        ),
        [
            ("rule".to_owned(), list(&["x"])),
            ("table".to_owned(), list(&[])),
            ("b".to_owned(), list(&["z"])),
            ("rule".to_owned(), list(&[])),
            ("after".to_owned(), list(&[])),
        ]
    );
}

/// kfxgen copies a table holding an `<epub:switch>` before reading it (`_shown_tree`), which
/// the port does not repeat: such a table is refused by name, whether the switch is in a cell
/// or loose in the table (DIVERGENCES, "Tables").
#[test]
fn tables_holding_an_epub_switch_are_refused_by_name() {
    let switch = "<epub:switch xmlns:epub=\"http://www.idpf.org/2007/ops\">\
                  <epub:case required-namespace=\"urn:x\">c</epub:case>\
                  <epub:default>d</epub:default></epub:switch>";
    for body in [
        format!("<table><tr><td>{switch}</td></tr></table>"),
        format!("<table>{switch}<tr><td>a</td></tr></table>"),
    ] {
        let got = extract(&page(&body, ""));
        assert!(
            matches!(&got, Err(ItemError::Error(Error::Unsupported { feature, .. }))
                if *feature == "tables holding an epub:switch"),
            "{body}: {:?}",
            got.map(|b| b.blocks.len())
        );
    }
}

/// `blocks[i]`'s value at a path of dict keys and list indexes ("table.rows.0.cells.1.text").
fn at(blocks: &[Block], i: usize, path: &str) -> String {
    let mut v = blocks[i].to_py();
    for step in path.split('.').filter(|s| !s.is_empty()) {
        v = match step.parse::<usize>() {
            Ok(n) => match &v {
                PyValue::List(items) => items[n].clone(),
                other => panic!("{path}: not a list at {step}: {other:?}"),
            },
            Err(_) => match v.get(step) {
                Some(x) => x.clone(),
                None => return "absent".into(),
            },
        };
    }
    show(Some(&v))
}

/// The keys of a dict, in order.
fn keys_at(blocks: &[Block], i: usize, path: &str) -> Vec<String> {
    let mut v = blocks[i].to_py();
    for step in path.split('.').filter(|s| !s.is_empty()) {
        v = match step.parse::<usize>() {
            Ok(n) => v.as_list().unwrap()[n].clone(),
            Err(_) => v.get(step).unwrap().clone(),
        };
    }
    match v {
        PyValue::Dict(pairs) => pairs
            .iter()
            .map(|(k, _)| k.as_str().unwrap().to_owned())
            .collect(),
        other => panic!("{path}: not a dict: {other:?}"),
    }
}

/// What no dump holds, each value read from the pinned `_table_block`, `_emit_fostered`, the
/// table branch of `_walk_element`, `_walk_cell`, `_column_widths`, `_cell_block_style`,
/// `_cell_valign`, `_header_not_bold`, `_attach_anchor_keys` and the file's trailing ids for
/// the style the port resolves (not run: they are closures of `extract_blocks_from_html` or
/// need calibre's resolver).
#[test]
fn tables_no_dump_holds_are_built_as_kfxgen_builds_them() {
    let none: &[&str] = &[];

    // Content outside the cells goes first, the ids carried from before the table on it; the
    // caption takes the table's own ids, which stay in its offsets (kfxgen leaves them).
    let got = walked_with(
        "<div><a id=\"lead\"></a><table id=\"t\"><caption id=\"c\">Cap</caption>loose \
         <b>bold</b><tr><td>a</td></tr><p>para</p></table></div>",
        "",
        none,
    );
    let b = &got.blocks;
    assert_eq!(b.len(), 4);
    assert_eq!(at(b, 0, "text"), "'loose bold'");
    assert_eq!(at(b, 0, "anchor_ids"), "List([Str(\"lead\")])");
    assert_eq!(
        keys_at(b, 0, ""),
        [
            "text",
            "spans",
            "block_style",
            "anchor_ids",
            "anchor_offsets"
        ]
    );
    assert_eq!(at(b, 1, "text"), "'para'");
    assert_eq!(at(b, 1, "anchor_ids"), "List([])");
    assert_eq!(at(b, 2, "text"), "'Cap'");
    assert_eq!(at(b, 2, "anchor_ids"), "List([Str(\"t\"), Str(\"c\")])");
    assert_eq!(at(b, 3, "type"), "'table'");
    assert_eq!(at(b, 3, "anchor_ids"), "List([])");
    assert_eq!(at(b, 3, "anchor_offsets"), "{'t': Int(0)}");
    assert_eq!(at(b, 3, "table.anchor_ids"), "List([])");

    // A contents entry naming a row past the first: written as rows, a paragraph a row, the
    // table's own id on the first, and counted in `tables_seen`. Naming the table itself
    // keeps it native.
    let table = "<table id=\"t\"><tr><td>a</td></tr><tr id=\"r2\"><td>b</td></tr></table>";
    let file = page(table, "");
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let toc: HashSet<String> = ["r2".to_owned()].into();
    let empty = HashSet::new();
    let opts = ExtractOptions {
        native_tables: true,
        toc_targets: &toc,
        note_ids: &HashSet::new(),
        link_targets: &empty,
        keep_nav_listings: false,
        blocks_left: MAX_BOOK_BLOCKS,
        max_blocks: MAX_BOOK_BLOCKS,
    };
    let rows = extract_blocks(&mut Walk::new(&file, &resolver, &mut serials), &opts).unwrap();
    let b = &rows.blocks;
    assert_eq!(b.len(), 2);
    for (i, (text, id)) in [("a", "t"), ("b", "r2")].into_iter().enumerate() {
        assert_eq!(at(b, i, "text"), format!("'{text}'"));
        assert_eq!(at(b, i, "row"), "True");
        assert_eq!(at(b, i, "anchor_ids"), format!("List([Str(\"{id}\")])"));
    }
    assert_eq!(rows.tables_seen, [b[0].id()]);
    let got = walked_with(table, "", &["t"]);
    assert_eq!(at(&got.blocks, 0, "type"), "'table'");

    // Anchors between rows follow the row before them in calibre's notes layout; a row
    // group's own ids and an empty anchor in a row go on the row; the ids left at the file's
    // end go on the table's last row; every part is keyed, the file's key first on the table.
    let file = page(
        "<table><tbody id=\"g\"><tr><td>a</td></tr><a id=\"x1\"></a><tr><td>b<a id=\"in\"></a>\
         </td><a id=\"r\"></a></tr><a id=\"x2\"></a></tbody></table><a id=\"end\"></a>",
        "",
    );
    let got = extract(&file).unwrap();
    let b = &got.blocks;
    let doc = "OEBPS/a.xhtml";
    assert_eq!(got.trailing_ids, ["end"]);
    assert_eq!(
        at(b, 0, "anchor_ids"),
        "List([Str(\"g\"), Str(\"x1\"), Str(\"r\"), Str(\"x2\"), Str(\"in\"), Str(\"end\")])"
    );
    assert_eq!(
        at(b, 0, "table.rows.0.anchor_ids"),
        "List([Str(\"g\"), Str(\"x1\")])"
    );
    assert_eq!(
        at(b, 0, "table.rows.1.anchor_ids"),
        "List([Str(\"r\"), Str(\"x2\"), Str(\"end\")])"
    );
    assert_eq!(
        at(b, 0, "table.anchor_keys"),
        format!("List([Str(\"{doc}\")])")
    );
    assert_eq!(at(b, 0, "table.anchor_offsets"), "{}");
    assert_eq!(
        keys_at(b, 0, "table"),
        [
            "anchor_ids",
            "rows",
            "border",
            "collapse",
            "spacing",
            "column_widths",
            "width",
            "bidi",
            "anchor_keys",
            "anchor_offsets"
        ]
    );
    assert_eq!(
        keys_at(b, 0, "table.rows.1"),
        [
            "group",
            "border",
            "bidi",
            "group_bidi",
            "group_border",
            "anchor_ids",
            "cells",
            "source_order",
            "anchor_keys",
            "anchor_offsets"
        ]
    );
    assert_eq!(
        at(b, 0, "table.rows.1.anchor_keys"),
        format!("List([Str(\"{doc}#r\"), Str(\"{doc}#x2\"), Str(\"{doc}#end\")])")
    );
    assert_eq!(
        at(b, 0, "table.rows.1.cells.0.anchor_offsets"),
        format!("{{'{doc}#in': Int(1)}}")
    );
    assert_eq!(
        keys_at(b, 0, "table.rows.1.cells.0")
            .last()
            .map(String::as_str),
        Some("anchor_keys")
    );
    // An anchor before the first row carries forward onto it.
    let got = walked_with(
        "<table><tbody><a id=\"y\"></a><tr><td>a</td></tr></tbody></table>",
        "",
        none,
    );
    assert_eq!(
        at(&got.blocks, 0, "table.rows.0.anchor_ids"),
        "List([Str(\"y\")])"
    );

    // Column widths from `<col>`s, a span repeating one; else from single-column cells, the
    // last row that sets one winning; a percentage table width.
    let got = walked_with(
        "<table style=\"width: 80%\"><colgroup><col style=\"width: 30%\"/><col span=\"2\"/>\
         </colgroup><tr><td>a</td><td>b</td><td>c</td></tr></table>",
        "",
        none,
    );
    assert_eq!(
        at(&got.blocks, 0, "table.column_widths"),
        "('col', List([Float(30.0), None, None]))"
    );
    assert_eq!(at(&got.blocks, 0, "table.width"), "80.0");
    let got = walked_with(
        "<table><tr><td width=\"25%\">a</td><td colspan=\"2\" width=\"50%\">b</td></tr>\
         <tr><td>c</td><td width=\"10%\">d</td><td>e</td></tr></table>",
        "",
        none,
    );
    let b = &got.blocks;
    assert_eq!(
        at(b, 0, "table.column_widths"),
        "('cell', List([Float(25.0), Float(10.0), None]))"
    );
    let set: Vec<String> = [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2)]
        .iter()
        .map(|(r, c)| at(b, 0, &format!("table.rows.{r}.cells.{c}.width_set")))
        .collect();
    assert_eq!(set, ["True", "True", "False", "True", "False"]);

    // A header cell: `start` is centred, `end` in a right-to-left table is left, its own
    // `right` is right; a header cell whose weight is normal is not bold; a data cell takes
    // its one paragraph's alignment; a heading in a cell.
    let got = walked_with(
        "<table><tr><th style=\"text-align: start\">s</th><th style=\"text-align: right\">r</th>\
         <th style=\"font-weight: normal\">n</th><td><p style=\"text-align: right\">p</p></td>\
         <td><h2>h</h2></td></tr></table><table dir=\"rtl\"><tr><th style=\"text-align: end\">e</th>\
         </tr></table>",
        "p, h2 { margin: 0 }",
        none,
    );
    let b = &got.blocks;
    assert_eq!(
        at(b, 0, "table.rows.0.cells.0.block_style.align"),
        "'center'"
    );
    assert_eq!(
        at(b, 0, "table.rows.0.cells.1.block_style.align"),
        "'right'"
    );
    assert_eq!(at(b, 0, "table.rows.0.cells.2.not_bold"), "True");
    assert_eq!(at(b, 0, "table.rows.0.cells.0.not_bold"), "False");
    assert_eq!(
        at(b, 0, "table.rows.0.cells.3.block_style.align"),
        "'right'"
    );
    assert_eq!(at(b, 0, "table.rows.0.cells.3.paragraphs"), "absent");
    assert_eq!(at(b, 0, "table.rows.0.cells.4.heading"), "True");
    assert_eq!(at(b, 1, "table.rows.0.cells.0.block_style.align"), "'left'");

    // `valign` on the cell, else on its row; CSS on the cell wins over its attribute.
    let got = walked_with(
        "<table><tr valign=\"top\"><td valign=\"bottom\">a</td><td>b</td>\
         <td class=\"c\" valign=\"bottom\">c</td></tr></table>",
        "td.c { vertical-align: top }",
        none,
    );
    let valign: Vec<String> = (0..3)
        .map(|c| at(&got.blocks, 0, &format!("table.rows.0.cells.{c}.valign")))
        .collect();
    assert_eq!(valign, ["'bottom'", "'top'", "'top'"]);

    // Ids left pending at a cell's end go on its last block; a cell whose blocks hold no text
    // is one text entry after all; words and a picture are one paragraph of the cell.
    let got = walked_with(
        "<table><tr><td><p>a</p><p>b</p><span id=\"z\"></span></td><td><p></p><p> </p></td>\
         <td>see <img src=\"a.png\"/> here</td></tr></table>",
        "p { margin: 0 }",
        none,
    );
    let b = &got.blocks;
    assert_eq!(at(b, 0, "table.rows.0.cells.0.text"), "'a b'");
    assert_eq!(
        at(b, 0, "table.rows.0.cells.0.paragraphs.1.anchor_ids"),
        "List([Str(\"z\")])"
    );
    assert_eq!(
        at(b, 0, "table.rows.0.cells.0.paragraphs.1.anchor_offsets"),
        "{'z': Int(0)}"
    );
    assert_eq!(at(b, 0, "anchor_ids"), "List([Str(\"z\")])");
    assert_eq!(at(b, 0, "table.rows.0.cells.1.paragraphs"), "absent");
    assert_eq!(at(b, 0, "table.rows.0.cells.1.heading"), "False");
    let PyValue::List(paragraphs) = b[0]
        .to_py()
        .get("table")
        .and_then(|t| t.get("rows"))
        .and_then(|r| r.as_list().map(|r| r[0].clone()))
        .and_then(|r| {
            r.get("cells")
                .and_then(|c| c.as_list().map(|c| c[2].clone()))
        })
        .and_then(|c| c.get("paragraphs").cloned())
        .unwrap()
    else {
        panic!("no paragraphs");
    };
    assert_eq!(paragraphs.len(), 1);

    // Borders: rows and row groups draw theirs only when collapsed; the `border` attribute's
    // outset frame of N x 0.45pt and its inset rule round each cell.
    let row_border = |collapse: &str| {
        let got = walked_with(
            "<table><tbody><tr><td>a</td></tr></tbody></table>",
            &format!(
                "table {{ border-collapse: {collapse} }} tr, tbody {{ border: 1px solid red }}"
            ),
            none,
        );
        (
            at(&got.blocks, 0, "table.rows.0.border"),
            at(&got.blocks, 0, "table.rows.0.group_border"),
        )
    };
    let side = "('solid', 0.45, Int(4294901760))";
    let drawn = format!("{{'top': {side}, 'right': {side}, 'bottom': {side}, 'left': {side}}}");
    assert_eq!(row_border("collapse"), (drawn.clone(), drawn));
    assert_eq!(
        row_border("separate"),
        ("None".to_owned(), "None".to_owned())
    );
    let got = walked_with("<table border=\"2\"><tr><td>a</td></tr></table>", "", none);
    let frame = "('outset', 0.9, Int(4286611584))";
    assert_eq!(
        at(&got.blocks, 0, "table.border"),
        format!("{{'top': {frame}, 'right': {frame}, 'bottom': {frame}, 'left': {frame}}}")
    );
    let rule = "('inset', 0.45, None)";
    assert_eq!(
        at(&got.blocks, 0, "table.rows.0.cells.0.border"),
        format!("{{'top': {rule}, 'right': {rule}, 'bottom': {rule}, 'left': {rule}}}")
    );

    // A margined container's side margins go on its paragraphs, not on a table (Task 12's
    // table skip in `_carry_container_margins`).
    let got = walked_with(
        "<div class=\"m\"><p>a</p><table><tr><td>b</td></tr></table></div>",
        ".m { margin-left: 10% } p { margin: 0 }",
        none,
    );
    assert_eq!(at(&got.blocks, 1, "type"), "'table'");
    assert_eq!(at(&got.blocks, 1, "block_style"), "None");
    assert_ne!(at(&got.blocks, 0, "block_style.margin_left"), "None");
    // A spacer after a table that ends the file: its space stays on the table
    // (`trailing_space`: a 19px line, 0.6 of it in ems); in a bordered box it goes into the
    // box's padding at the bottom.
    let spacer = "<table><tr><td>a</td></tr></table><p>\u{a0}</p>";
    let got = extract(&page(spacer, "p { margin: 0 }")).unwrap();
    assert_eq!(at(&got.blocks, 0, "trailing_space"), "0.7125");
    let got = extract(&page(
        &format!("<div class=\"b\">{spacer}</div>"),
        ".b { border: 1px solid } p { margin: 0 }",
    ))
    .unwrap();
    assert_eq!(
        at(&got.blocks, 0, "box.padding"),
        "{'top': 0.0, 'right': 0.0, 'bottom': 0.7125, 'left': 0.0}"
    );
    assert_eq!(at(&got.blocks, 0, "blocks.0.trailing_space"), "absent");

    // A contents listing laid out as a table, holding a picture: discarded, its picture kept,
    // and counted in `tables_seen` (a table that made blocks but no table block).
    let got = extract(&page(
        "<p>x</p><table class=\"toc\"><tr><td><img src=\"a.png\"/></td></tr></table>",
        "",
    ))
    .unwrap();
    assert_eq!(got.tables_seen, [got.blocks[1].id()]);
}

/// Each cell's alignment as the pinned `_cell_block_style` (then `_start_end_align` for a data
/// cell) gives it, run under Python 3 on the styles the port resolves for the cell, its
/// ancestors and its child (calibre's resolver is not available): a header cell's `inherit`
/// from CSS above it but not from an `align` attribute, `initial`, `start` and `end` in left-to-
/// right and right-to-left tables, its own alignment, its one paragraph's.
#[test]
fn cells_are_aligned_as_kfxgen_aligns_them() {
    let none: &[&str] = &[];
    let cases: [(&str, &str, &[&str]); 8] = [
        (
            "<table style=\"text-align: right\"><tr><th style=\"text-align: inherit\">a</th>\
             </tr></table>",
            "",
            &["right"],
        ),
        (
            "<table align=\"right\"><tr><th style=\"text-align: inherit\">a</th></tr></table>",
            "",
            &["right"],
        ),
        (
            "<div style=\"text-align: right\"><table><tr><th style=\"text-align: inherit\">a\
             </th></tr></table></div>",
            "",
            &["right"],
        ),
        (
            "<table><tr><th style=\"text-align: initial\">a</th><th style=\"text-align: end\">\
             b</th><th style=\"text-align: justify\">c</th><th>d</th><th style=\"text-align: \
             center\">e</th><th style=\"text-align: left\">f</th></tr></table>",
            "",
            &["left", "right", "justify", "center", "center", "left"],
        ),
        (
            "<table dir=\"rtl\"><tr><th style=\"text-align: initial\">a</th><th style=\"text-\
             align: end\">b</th><th style=\"text-align: start\">c</th><th>d</th><th style=\"\
             text-align: inherit\">e</th></tr></table>",
            "",
            &["right", "left", "center", "center", "left"],
        ),
        (
            "<table><tr><th><p style=\"text-align: right\">a</p></th><th style=\"text-align: \
             left\"><p>b</p></th><td align=\"right\">c</td><td><div style=\"text-align: \
             center\">d</div></td></tr></table>",
            "p, div { margin: 0 }",
            &["right", "left", "right", "center"],
        ),
        (
            "<table><tr style=\"text-align: right\"><th style=\"text-align: inherit\">a</th>\
             </tr></table>",
            "",
            &["right"],
        ),
        (
            "<table><tr><th align=\"right\">a</th><th align=\"left\" style=\"text-align: \
             inherit\">b</th></tr></table>",
            "",
            &["right", "left"],
        ),
    ];
    for (body, css, want) in cases {
        let got = walked_with(body, css, none);
        let aligns: Vec<String> = (0..want.len())
            .map(|c| {
                at(
                    &got.blocks,
                    0,
                    &format!("table.rows.0.cells.{c}.block_style.align"),
                )
            })
            .collect();
        let want: Vec<String> = want.iter().map(|a| format!("'{a}'")).collect();
        assert_eq!(aligns, want, "{body}");
    }
}

/// The blocks of a walk that kfxgen would leave the spine item out of, or the port refuses.
fn walk_error(file: &deckle_kfxgen::book::File) -> ItemError {
    match extract(file) {
        Err(e) => e,
        Ok(b) => panic!("converted: {} blocks", b.blocks.len()),
    }
}

/// What no dump holds of the rows path, each value read from the pinned `_walk_split_row`,
/// `_row_align`, `_walk_container`'s `follow` and `_emit_svg_blocks` for the style the port
/// resolves (not run: they are closures of `extract_blocks_from_html`). A hidden row keeps a
/// table from being native.
#[test]
fn rows_no_dump_holds_are_written_as_kfxgen_writes_them() {
    // A row holding a table: each cell walked as the body is, the row's and the cell's ids
    // on its first paragraph, a header cell's bold on its paragraphs, the inner table a
    // block of its own, and the row's alignment (its own: the cells disagree, an empty cell
    // not counted) where a paragraph sets none.
    let b = before_spacing(
        "<table><tbody><tr id=\"r\"><th id=\"h\">Head<table><tbody><tr><td>in</td></tr>\
         </tbody></table>tail</th><td class=\"odd\">Side</td><td></td></tr></tbody></table>",
        "tr { text-align: right } .odd { text-align: middle }",
    );
    assert_eq!(b.len(), 4);
    assert_eq!(
        keys_at(&b, 0, ""),
        [
            "text",
            "spans",
            "block_style",
            "anchor_ids",
            "anchor_offsets",
            "row"
        ]
    );
    for (i, text, style) in [
        (0, "'Head'", "{'align': 'right', 'bold': True}"),
        (2, "'tail'", "{'align': 'right', 'bold': True}"),
        (3, "'Side'", "{'align': 'right'}"),
    ] {
        assert_eq!(at(&b, i, "text"), text);
        assert_eq!(at(&b, i, "block_style"), style, "{text}");
        assert_eq!(at(&b, i, "row"), "True");
    }
    assert_eq!(at(&b, 0, "anchor_ids"), "List([Str(\"r\"), Str(\"h\")])");
    assert_eq!(at(&b, 2, "anchor_ids"), "List([])");
    assert_eq!(at(&b, 1, "type"), "'table'");
    assert_eq!(at(&b, 1, "row"), "absent");

    // A cell's weight of digits: 600 is bold, 599 is not.
    let b = before_spacing(
        "<table><tr><td style=\"font-weight: 600\">a<table><tr><td>i</td></tr></table></td>\
         <td style=\"font-weight: 599\">b</td></tr></table>",
        "",
    );
    assert_eq!(at(&b, 0, "block_style"), "{'bold': True}");
    assert_eq!(at(&b, 2, "text"), "'b'");
    assert_eq!(at(&b, 2, "block_style"), "None");

    // A row written as one paragraph takes its cells' alignment when every cell showing
    // something agrees (a picture shows; an empty or blank cell does not), else its own.
    let b = before_spacing(
        "<table><tr style=\"display: none\"><td>h</td></tr>\
         <tr><td class=\"c\">a</td><td class=\"c\">b</td><td></td></tr>\
         <tr><td class=\"c\">c</td><td>d</td></tr>\
         <tr><td class=\"c\"><img src=\"p.png\"/></td><td class=\"l\"> </td></tr></table>",
        "tr { text-align: right } .c { text-align: center } .l { text-align: left }",
    );
    assert_eq!(b.len(), 3);
    for (i, align) in ["'center'", "'right'", "'center'"].into_iter().enumerate() {
        assert_eq!(at(&b, i, "block_style.align"), align, "row {i}");
        assert_eq!(at(&b, i, "row"), "True");
    }

    // Empty anchors after a row name that row; after a row that made no block they carry to
    // the next.
    let b = before_spacing(
        "<table><tr><td>a</td></tr><a id=\"x1\"></a><tr style=\"display: none\"><td>h</td>\
         </tr><a id=\"x2\"></a><tr><td>b</td></tr><a id=\"x3\"></a><a id=\"x4\"></a></table>",
        "",
    );
    assert_eq!(b.len(), 2);
    assert_eq!(at(&b, 0, "anchor_ids"), "List([Str(\"x1\")])");
    assert_eq!(at(&b, 0, "anchor_offsets"), "{'x1': Int(0)}");
    assert_eq!(
        at(&b, 1, "anchor_ids"),
        "List([Str(\"x2\"), Str(\"x3\"), Str(\"x4\")])"
    );
    assert_eq!(
        at(&b, 1, "anchor_offsets"),
        "{'x2': Int(0), 'x3': Int(0), 'x4': Int(0)}"
    );
    // A row that opens with a native table: the table and its own ids take the anchor.
    let b = before_spacing(
        "<table><tr><td><table><tr><td>in</td></tr></table>after</td></tr><a id=\"y\"></a>\
         <tr><td>z</td></tr><a id=\"w\"></a></table>",
        "",
    );
    assert_eq!(b.len(), 3);
    assert_eq!(at(&b, 0, "type"), "'table'");
    assert_eq!(at(&b, 0, "anchor_ids"), "List([Str(\"y\")])");
    assert_eq!(at(&b, 0, "anchor_offsets"), "{'y': Int(0)}");
    assert_eq!(at(&b, 0, "table.anchor_ids"), "List([Str(\"y\")])");
    assert_eq!(at(&b, 1, "anchor_ids"), "List([])");
    assert_eq!(at(&b, 2, "anchor_ids"), "List([Str(\"w\")])");
}

const SVG: &str =
    "xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";

/// What no dump holds of `_emit_svg_blocks`: each `<image>` a picture block (the ids carried
/// to the `<svg>` on the first, its own on each), then each `<text>` a paragraph with its
/// ids (the `<svg>`'s and those carried on the first when no picture took them); in a
/// contents listing too. One that draws only shapes, and one with a `data:` picture, are
/// refused as in text.
#[test]
fn svg_blocks_are_written_as_kfxgen_writes_them() {
    let token = |href: &str| format!("'\0IMG\u{1}{href}\u{1}\u{1}h=100%\0'");
    let b = before_spacing(
        &format!(
            "<p id=\"p0\"></p><svg {SVG} id=\"s\"><image xlink:href=\"a.png\"/>\
             <image href=\"b.png\"/><text id=\"t\">Hello <tspan>world</tspan></text></svg>\
             <p>after</p>"
        ),
        "",
    );
    assert_eq!(b.len(), 4);
    assert_eq!(at(&b, 0, "text"), token("a.png"));
    assert_eq!(at(&b, 0, "anchor_ids"), "List([Str(\"p0\"), Str(\"s\")])");
    assert_eq!(
        keys_at(&b, 0, ""),
        [
            "text",
            "spans",
            "block_style",
            "anchor_ids",
            "anchor_offsets"
        ]
    );
    assert_eq!(at(&b, 1, "text"), token("b.png"));
    assert_eq!(at(&b, 1, "anchor_ids"), "List([Str(\"s\")])");
    assert_eq!(at(&b, 2, "text"), "'Hello world'");
    assert_eq!(at(&b, 2, "block_style"), "None");
    assert_eq!(at(&b, 2, "anchor_ids"), "List([Str(\"t\")])");
    assert_eq!(at(&b, 2, "anchor_offsets"), "{'t': Int(0)}");

    let b = before_spacing(
        &format!(
            "<p id=\"p0\"></p><svg {SVG} id=\"s\"><text>One</text><text id=\"t2\">Two</text></svg>"
        ),
        "",
    );
    assert_eq!(b.len(), 2);
    assert_eq!(at(&b, 0, "anchor_ids"), "List([Str(\"p0\"), Str(\"s\")])");
    assert_eq!(at(&b, 1, "text"), "'Two'");
    assert_eq!(at(&b, 1, "anchor_ids"), "List([Str(\"t2\")])");

    let b = before_spacing(
        &format!(
            "<div class=\"toc\"><p>Contents</p><svg {SVG}><image href=\"a.png\"/></svg></div>"
        ),
        "",
    );
    assert_eq!(b.len(), 1);
    assert_eq!(at(&b, 0, "text"), token("a.png"));

    for (body, feature) in [
        (
            format!("<svg {SVG}><rect width=\"1\" height=\"1\"/></svg>"),
            "SVG pictures",
        ),
        (
            format!("<svg {SVG}><image href=\"data:image/png;base64,AA\"/></svg>"),
            "pictures embedded as data: URIs in SVG or CSS",
        ),
    ] {
        match walk_error(&page(&body, "")) {
            ItemError::Error(Error::Unsupported { feature: f, .. }) => assert_eq!(f, feature),
            other => panic!("{body}: {other:?}"),
        }
    }
}

/// An anchor after a row whose first block is space (a row of only a no-break space) goes on
/// that space block, which spacing takes out: the id names nothing (DIVERGENCES, "Tables";
/// kfxgen appends it to the one list every rule and space block shares).
#[test]
fn an_anchor_after_a_row_of_space_is_dropped() {
    let body = "<table><tr style=\"display: none\"><td>h</td></tr><tr><td>\u{a0}</td></tr>\
                <a id=\"x\"></a><tr><td>b</td></tr><a id=\"z\"></a></table><hr/><p>after</p>";
    let walked = before_spacing(body, "");
    assert_eq!(at(&walked, 0, "type"), "'space'");
    assert_eq!(at(&walked, 0, "anchor_ids"), "List([Str(\"x\")])");
    let got = extract(&page(body, "")).unwrap();
    assert_eq!(got.blocks.len(), 3);
    assert_eq!(at(&got.blocks, 0, "anchor_ids"), "List([Str(\"z\")])");
    for b in &got.blocks {
        assert!(!format!("{:?}", b.to_py()).contains("\"x\""));
    }
}

/// An `<svg>`'s own id goes on each picture block it draws (`_emit_image_block`), twice a
/// block: the copies are charged before they are made, so a 1 MiB id on 200 `<image>`s is
/// refused by the walk, and a short id on 200 converts.
#[test]
fn an_svg_s_id_copied_onto_each_picture_is_charged() {
    let walk = |id: &str| {
        let images = "<image href=\"a\"/>".repeat(200);
        let file = page(&format!("<svg {SVG} id=\"{id}\">{images}</svg>"), "");
        let budget = TextBudget::new();
        let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
        let mut serials = Serials::default();
        let none = HashSet::new();
        let opts = ExtractOptions {
            native_tables: true,
            toc_targets: &none,
            note_ids: &HashSet::new(),
            link_targets: &none,
            keep_nav_listings: false,
            blocks_left: MAX_BOOK_BLOCKS,
            max_blocks: MAX_BOOK_BLOCKS,
        };
        blocks_before_spacing(&mut Walk::new(&file, &resolver, &mut serials), &opts)
            .map(|b| b.blocks.len())
    };
    let got = walk(&"i".repeat(1 << 20));
    assert!(is_over_budget(&got), "{got:?}");
    assert_eq!(walk("s").unwrap(), 200);
}

/// A leaf cell (words and a picture) strips a negative margin opening it and keeps a positive
/// one as a run, as a row does (#781, the `elif` after `span_margin_as_indent`, which would
/// make a positive one the indent). The recorded `span_margins` reaches the row; a leaf cell's
/// paragraph carries a block style the generator port refuses in a cell, so it is here.
/// Expected from kfxgen 3641f3d's `extract_blocks_from_html` run by name (kfxgen's venv Python
/// with lxml, no Calibre, native tables): no runs for -1em (without the strip it keeps
/// `(0, 4, -1em)`), and `(0, 4, 2em)` with no indent for 2em.
#[test]
fn a_leaf_cell_keeps_a_margin_opening_it_as_a_row_does() {
    let paragraph = |class: &str| {
        let file = page(
            &format!(
                "<table><tr><td><span class=\"{class}\">leaf</span> cell <img src=\"p.png\"/></td>\
                 <td>w</td></tr></table>"
            ),
            ".neg { margin-left: -1em } .m2 { margin-left: 2em }",
        );
        let got = blocks_py(&extract(&file).unwrap().blocks);
        let cell = got.as_list().unwrap()[0]
            .get("table")
            .and_then(|t| t.get("rows"))
            .and_then(|r| r.as_list()?[0].get("cells"))
            .and_then(|c| c.as_list()?.first())
            .cloned()
            .unwrap();
        let paragraphs = cell.get("paragraphs").and_then(PyValue::as_list).unwrap();
        assert_eq!(paragraphs.len(), 1);
        let p = &paragraphs[0];
        (
            p.get("spans").cloned().unwrap(),
            p.get("block_style").and_then(|b| b.get("indent")).cloned(),
        )
    };
    assert_eq!(
        paragraph("neg"),
        (PyValue::List(Vec::new()), Some(PyValue::None))
    );
    let s = |x: &str| PyValue::Str(x.to_owned());
    let run = PyValue::Tuple(vec![
        PyValue::Int(0),
        PyValue::Int(4),
        PyValue::Set(vec![PyValue::Tuple(vec![
            s("run-margin-left"),
            PyValue::Tuple(vec![s("2"), s("$308")]),
        ])]),
    ]);
    assert_eq!(
        paragraph("m2"),
        (PyValue::List(vec![run]), Some(PyValue::None))
    );
}

/// Each table's `$150`, `$456` and `$457` in the KFX the port makes of the book at `path`, in
/// the order written ([`spacing_keys`]).
fn table_keys(path: &Path) -> Vec<(bool, String, String)> {
    let got = convert(path, &ConvertOptions::default()).unwrap();
    let kfx = generate(&got.model).unwrap();
    table_entries(&kfx.fragments)
        .into_iter()
        .map(spacing_keys)
        .collect()
}

/// A table's border-collapse and cell spacing, as kfxgen 1bf329c writes them (#850). Each
/// case's values are kfxgen's for this book under calibre 9.21.0. `cellspacing` beats calibre's
/// own `border-spacing: 2px` (A01), not the book's 2px from a class rule (A02), its `style` in
/// any case (A03, A04) or a rule after one `Select` refuses (A27), and a rule setting another
/// property marks nothing (A28). The attribute is digits only, of any script, white space
/// round them (A05 to A08). A length with no unit is read for 0 only (A09, A10); px is 0.45pt,
/// pt is pt, em stays em (A11 to A14); any other unit, a negative, three lengths or `1.` is
/// none (A15 to A18, A21). One length is used both ways, two are horizontal then vertical (A19,
/// A20). The table's own collapse counts (A22), and calibre's for `rules` (A23, A24), never a
/// wrapper's (W01); a wrapper's spacing is not the table's (W02). Rounding to 4 places and
/// Python's `:g` (A25, A26, A30); a 400-digit cellspacing is not read where the book sets the
/// spacing (A29).
#[test]
fn a_table_keeps_its_border_collapse_and_spacing() {
    let css = "td { border: 1px solid black }\n.c2 { border-spacing: 2px }\n\
               table::marker { border-spacing: 9px }\n.c4 { border-spacing: 2px }\n\
               .c5 { color: red }\n";
    let nines = "9".repeat(400);
    let attrs = [
        "cellspacing=\"5\"",
        "class=\"c2\" cellspacing=\"5\"",
        "cellspacing=\"5\" style=\"border-spacing:2px\"",
        "cellspacing=\"5\" style=\"Border-Spacing:2px\"",
        "cellspacing=\" 5 \"",
        "cellspacing=\"\u{661}\u{662}\"",
        "cellspacing=\"5px\"",
        "cellspacing=\"+5\"",
        "style=\"border-spacing:0\"",
        "style=\"border-spacing:3\"",
        "style=\"border-spacing:4px\"",
        "style=\"border-spacing:3pt\"",
        "style=\"border-spacing:1.5em\"",
        "style=\"border-spacing:4PX\"",
        "style=\"border-spacing:1rem\"",
        "style=\"border-spacing:1ex\"",
        "style=\"border-spacing:-1px\"",
        "style=\"border-spacing:1px 2px 3px\"",
        "style=\"border-spacing:4px 12px\"",
        "style=\"border-spacing:.5em 0\"",
        "style=\"border-spacing:1.px\"",
        "style=\"border-collapse:collapse\"",
        "rules=\"all\"",
        "rules=\"none\"",
        "style=\"border-spacing:1.23456789em\"",
        "cellspacing=\"10000000\"",
        "class=\"c4\" cellspacing=\"5\"",
        "class=\"c5\" cellspacing=\"5\"",
        &format!("cellspacing=\"{nines}\" style=\"border-spacing:1px\""),
        "style=\"border-spacing:0.00004px\"",
    ];
    let mut body: String = attrs
        .iter()
        .enumerate()
        .map(|(i, a)| {
            format!(
                "<table {a}><tr><td>A{:02}</td><td>b</td></tr></table>",
                i + 1
            )
        })
        .collect();
    for (i, (wrap, a)) in [
        ("border-collapse:collapse", ""),
        ("border-spacing:6px", "cellspacing=\"5\""),
    ]
    .into_iter()
    .enumerate()
    {
        body += &format!(
            "<div style=\"{wrap}\"><table {a}><tr><td>W{:02}</td><td>b</td></tr></table></div>",
            i + 1
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let page = format!("<head><title>T</title><style>{css}</style></head><body>{body}</body>");
    book_of_pages(&path, &[("a.xhtml", &page)], &[]);

    let pt = |n: &str| format!("{n} $318");
    let both = |n: &str| (false, pt(n), pt(n));
    let default = || both("9e-1");
    let want = [
        both("225e-2"),                                          // A01
        default(),                                               // A02
        default(),                                               // A03
        default(),                                               // A04
        both("225e-2"),                                          // A05
        both("54e-1"),                                           // A06
        default(),                                               // A07
        default(),                                               // A08
        both("0e0"),                                             // A09
        default(),                                               // A10
        both("18e-1"),                                           // A11
        both("3e0"),                                             // A12
        (false, "15e-1 $308".into(), "15e-1 $308".into()),       // A13
        both("18e-1"),                                           // A14
        default(),                                               // A15
        default(),                                               // A16
        default(),                                               // A17
        default(),                                               // A18
        (false, pt("54e-1"), pt("18e-1")),                       // A19
        (false, pt("0e0"), "5e-1 $308".into()),                  // A20
        default(),                                               // A21
        (true, pt("9e-1"), pt("9e-1")),                          // A22
        (true, pt("9e-1"), pt("9e-1")),                          // A23
        default(),                                               // A24
        (false, "12346e-4 $308".into(), "12346e-4 $308".into()), // A25
        both("45e5"),                                            // A26
        default(),                                               // A27
        both("225e-2"),                                          // A28
        both("45e-2"),                                           // A29
        both("0e0"),                                             // A30
        default(),                                               // W01
        both("225e-2"),                                          // W02
    ];
    let got = table_keys(&path);
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "table {}", i + 1);
    }

    // The model holds the floats kfxgen's converter makes: (horizontal, vertical).
    let model = convert(&path, &ConvertOptions::default()).unwrap().model;
    let tables: Vec<&PyValue> = model
        .args
        .get("chapters")
        .and_then(PyValue::as_list)
        .unwrap()
        .iter()
        .flat_map(|c| c.get("blocks").and_then(PyValue::as_list).unwrap())
        .filter_map(|b| b.get("table"))
        .collect();
    let length =
        |n: f64, unit: &str| PyValue::Tuple(vec![PyValue::Float(n), PyValue::Str(unit.into())]);
    assert_eq!(
        tables[18].get("spacing"),
        Some(&PyValue::Tuple(vec![
            length(4.0 * 0.45, "$318"),
            length(12.0 * 0.45, "$318")
        ]))
    );
    assert_eq!(tables[14].get("spacing"), Some(&PyValue::None));
    assert_eq!(tables[21].get("collapse"), Some(&PyValue::Bool(true)));
}

/// What kfxgen 1bf329c raises on in a table's cell spacing: `int()` of a `cellspacing` of more
/// than 4,300 digits, and its product with 0.45 past a float (400 and 4,300 digits). kfxgen
/// leaves the file out ("Spine item 1 parse failed (a.xhtml): int too large to convert to
/// float", under calibre 9.21.0).
#[test]
fn a_cellspacing_kfxgen_cannot_read_is_raised() {
    for (digits, exception) in [
        ("9".repeat(400), "OverflowError"),
        ("9".repeat(4300), "OverflowError"),
        ("1".repeat(4301), "ValueError"),
    ] {
        let body = format!("<table cellspacing=\"{digits}\"><tr><td>x</td></tr></table>");
        match extract(&page(&body, "")) {
            Err(ItemError::Raised(r)) => assert_eq!(r.exception, exception, "{}", digits.len()),
            other => panic!("{}: {:?}", digits.len(), other.map(|b| b.blocks.len())),
        }
    }
    // 1e308 px is 4.5e307 pt, and a float.
    let body = format!(
        "<table cellspacing=\"1{}\"><tr><td>x</td></tr></table>",
        "0".repeat(308)
    );
    assert!(extract(&page(&body, "")).is_ok());
}

/// A `border-spacing` of 400 digits is infinite as a float: the converter writes it, and
/// kfxgen's generator raises when it serializes it (`abs()` of a str), failing the book; the
/// port's is a model error.
#[test]
fn a_400_digit_spacing_fails_the_book_in_the_generator() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let page = format!(
        "<p>x</p><table style=\"border-spacing:{}px\"><tr><td>a</td></tr></table>",
        "9".repeat(400)
    );
    book_of_pages(&path, &[("a.xhtml", &page)], &[]);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    match generate(&got.model) {
        Err(GenerateError::Model(m)) => assert_eq!(
            m,
            "chapters[0].blocks[1].table.spacing: [(finite number, unit), (finite number, unit)]"
        ),
        r => panic!("{:?}", r.map(|_| ())),
    }
}

/// A book of one file of 10,000 tables of one cell, the `i`th of class `c{i % 1000}`, under
/// `rules` rules each giving the tables `selector(k)` selects a `border-spacing`.
fn book_of_spaced_tables(path: &Path, rules: usize, selector: impl Fn(usize) -> String) {
    let rules: String = (0..rules)
        .map(|k| format!("{} {{ border-spacing: {}px }}\n", selector(k), k % 7))
        .collect();
    let tables: String = (0..10_000)
        .map(|i| {
            format!(
                "<table class=\"c{}\"><tr><td>t{i}</td></tr></table>",
                i % 1_000
            )
        })
        .collect();
    let page = format!("<head><title>T</title><style>{rules}</style></head><body>{tables}</body>");
    book_of_pages(path, &[("a.xhtml", &page)], &[]);
}

/// 10,000 tables under 1,000 `border-spacing` rules (plan Review Focus 1), each rule a class's:
/// kfxgen 1bf329c converts the book in 19 s (calibre 9.21.0). The mark runs each rule's
/// selector once over the file, through the file's index, charged on from the first cascade:
/// 20,000 steps on the cascade's 90,005, the file read in 0.09 s in a release build. The bound
/// on those steps is `table_spacing_mark_charges_work_in_proportion_to_the_tables` in
/// `src/convert/marks.rs`; the time here is only a backstop.
#[test]
fn many_tables_under_many_spacing_rules_are_marked_in_bounded_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_of_spaced_tables(&path, 1_000, |k| format!("table.c{k}"));
    let start = Instant::now();
    let book = read_book(&path).unwrap();
    let took = start.elapsed();
    let dom = &book.files[0].dom;
    let marked = dom
        .descendants()
        .filter(|&e| dom.attr(e, "data-kfxgen-own-spacing") == Some("1"))
        .count();
    assert_eq!(marked, 10_000);
    assert!(took < COST_LIMIT, "took {took:?}");
}

/// The mark's steps count against the file's selector work: 1,000 rules no index narrows
/// (`body > table:not(.xN)`) take 40 million steps in the first cascade and 40 million in the
/// mark, under the limit (0.27 s in a release build); 1,300 take 52 million in the cascade and
/// pass the limit in the mark, which refuses the file (DIVERGENCES.md, "Work on one book file's
/// selectors").
#[test]
fn spacing_rules_past_the_selector_work_are_refused_in_the_mark() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    book_of_spaced_tables(&path, 1_300, |k| format!("body > table:not(.x{k})"));
    let start = Instant::now();
    match read_book(&path) {
        Err(deckle_kfxgen::book::Error::TooLarge { what }) => {
            assert!(what.starts_with("a.xhtml: "), "{what}")
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(start.elapsed() < COST_LIMIT, "{:?}", start.elapsed());
}

/// kfxgen 987304d's `tests/unit/test_block_span_pictures.py` stylesheet (its `CSS`), written as
/// CSS for the port's resolver. A picture in a span drawn as a block splits its paragraph
/// (#851).
const SPAN_PICTURES_CSS: &str = ".p { display: block; text-align: justify; text-indent: 1.5em } \
     .ac { display: block; margin-top: 1em; margin-bottom: 1em; text-align: center; text-indent: 0 } \
     .al { display: block; margin-top: 1em; margin-bottom: 1em; text-align: left } \
     .ar { display: block; margin-top: 1em; margin-bottom: 1em; text-align: right } \
     .blk { display: block } \
     .fl { display: block; float: left; width: 100% } \
     .aci { text-align: center }";

const SPAN_IMG: &str = "<img src=\"a.png\" alt=\"A\"/>";

/// `IMG_TOKEN_RE.sub("IMG", text)`: each picture token as `IMG`.
fn pictures_named(text: &str) -> String {
    let mut out = String::new();
    let mut parts = text.split('\0');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    // Tokens are `\0IMG\x01…\0`: every other piece between NULs is one.
    let rest: Vec<&str> = parts.collect();
    for (i, part) in rest.iter().enumerate() {
        if i % 2 == 0 && part.starts_with("IMG\u{1}") {
            out.push_str("IMG");
        } else {
            out.push_str(part);
        }
    }
    out
}

/// The test's `_shape`: (words, or `IMG` for each picture; align; indent) of each block.
fn span_shape(body: &str) -> Vec<(String, PyValue, PyValue)> {
    span_shape_in(body, SPAN_PICTURES_CSS)
}

fn span_shape_in(body: &str, css: &str) -> Vec<(String, PyValue, PyValue)> {
    before_spacing(body, css)
        .iter()
        .map(|b| {
            let text = match b.get("text") {
                Some(PyValue::Str(t)) => pictures_named(t).trim().to_owned(),
                _ => String::new(),
            };
            let style = b.get("block_style");
            let key = |k: &str| {
                style
                    .and_then(|s| s.get(k))
                    .cloned()
                    .unwrap_or(PyValue::None)
            };
            (text, key("align"), key("indent"))
        })
        .collect()
}

fn shaped(rows: &[(&str, Option<&str>, bool)]) -> Vec<(String, PyValue, PyValue)> {
    rows.iter()
        .map(|&(text, align, indented)| {
            (
                text.to_owned(),
                align.map_or(PyValue::None, |a| PyValue::Str(a.into())),
                if indented {
                    PyValue::Tuple(vec![
                        PyValue::Str("1.5".into()),
                        PyValue::Str("$308".into()),
                    ])
                } else {
                    PyValue::None
                },
            )
        })
        .collect()
}

/// `test_a_block_span_picture_splits_the_paragraph`: the words keep the paragraph's style; the
/// picture is a block of its own, placed by the span's text-align (P851 B01-B03).
#[test]
fn a_block_span_picture_splits_the_paragraph() {
    for (class, align) in [("ac", "center"), ("al", "left"), ("ar", "right")] {
        assert_eq!(
            span_shape(&format!(
                "<p class=\"p\">(11) Differentiate <span class=\"{class}\">{SPAN_IMG}</span></p>"
            )),
            shaped(&[
                ("(11) Differentiate", Some("justify"), true),
                ("IMG", Some(align), false)
            ]),
            "{class}"
        );
    }
}

/// `test_the_words_after_the_picture_lose_the_first_line_indent` (P851 B05).
#[test]
fn the_words_after_a_block_span_picture_lose_the_first_line_indent() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\">before <span class=\"ac\">{SPAN_IMG}</span> after.</p>"
        )),
        shaped(&[
            ("before", Some("justify"), true),
            ("IMG", Some("center"), false),
            ("after.", Some("justify"), false),
        ])
    );
}

/// `test_a_paragraph_opening_with_the_picture_indents_no_words` (P851 B07).
#[test]
fn a_paragraph_opening_with_a_block_span_picture_indents_no_words() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\"><span class=\"ac\">{SPAN_IMG}</span> after.</p>"
        )),
        shaped(&[
            ("IMG", Some("center"), false),
            ("after.", Some("justify"), false)
        ])
    );
}

/// `test_words_beside_the_picture_are_the_spans_own_paragraph` (P851 B06, B10).
#[test]
fn words_beside_a_block_span_picture_are_the_spans_own_paragraph() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\">beside <span class=\"ac\">y = {SPAN_IMG}</span></p>"
        )),
        shaped(&[
            ("beside", Some("justify"), true),
            ("y = IMG", Some("center"), false)
        ])
    );
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\">two <span class=\"ac\">{SPAN_IMG}{SPAN_IMG}</span></p>"
        )),
        shaped(&[
            ("two", Some("justify"), true),
            ("IMGIMG", Some("center"), false)
        ])
    );
}

/// `test_a_nested_picture_and_a_div_paragraph_split_too` (P851 B14, B16).
#[test]
fn a_nested_block_span_picture_and_a_div_paragraph_split_too() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\">nested <span class=\"ac\"><span>{SPAN_IMG}</span></span></p>"
        )),
        shaped(&[
            ("nested", Some("justify"), true),
            ("IMG", Some("center"), false)
        ])
    );
    assert_eq!(
        span_shape(&format!(
            "<div class=\"p\">div <span class=\"ac\">{SPAN_IMG}</span></div>"
        )),
        shaped(&[
            ("div", Some("justify"), true),
            ("IMG", Some("center"), false)
        ])
    );
}

/// `test_other_block_spans_stay_in_their_paragraph`: words alone (#233's line break), floated,
/// not drawn as a block (P851 B13), inside a link, and a heading, list item and cell.
#[test]
fn other_block_spans_stay_in_their_paragraph() {
    for body in [
        "<p class=\"p\">verse <span class=\"ac\">a line</span></p>".to_owned(),
        format!("<p class=\"p\">floated <span class=\"fl\">{SPAN_IMG}</span> on</p>"),
        format!("<p class=\"p\">inline <span class=\"aci\">{SPAN_IMG}</span></p>"),
        format!(
            "<p class=\"p\">linked <a href=\"#x\"><span class=\"ac\">{SPAN_IMG}</span></a></p>"
        ),
        format!("<h2 class=\"p\">heading <span class=\"ac\">{SPAN_IMG}</span></h2>"),
        format!("<ul><li class=\"p\">item <span class=\"ac\">{SPAN_IMG}</span></li></ul>"),
        format!(
            "<table><tr><td class=\"p\">cell <span class=\"ac\">{SPAN_IMG}</span></td></tr></table>"
        ),
    ] {
        assert_eq!(span_shape(&body).len(), 1, "{body}");
    }
}

/// `test_a_linked_block_span_keeps_its_line_breaks`: inside a link the paragraph is walked as
/// words, the span's line breaks (#233) kept.
#[test]
fn a_linked_block_span_picture_keeps_its_line_breaks() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\">linked <a href=\"#x\"><span class=\"ac\">{SPAN_IMG}</span></a> after</p>"
        )),
        shaped(&[("linked\nIMG\nafter", Some("justify"), true)])
    );
}

/// `test_a_box_of_paragraphs_keeps_its_loose_words_as_they_were`: a `<div>` holding a paragraph
/// too is a container, its loose words with only its alignment (#757).
#[test]
fn a_box_of_paragraphs_round_a_block_span_picture_keeps_its_loose_words() {
    assert_eq!(
        span_shape(&format!(
            "<div class=\"p\">loose <span class=\"ac\">{SPAN_IMG}</span><p>para</p></div>"
        )),
        // kfxgen's test resolver gives "para" no align: it gives each element its class's
        // CSS alone, where the cascade passes the `<div>`'s text-align down to the `<p>`.
        shaped(&[
            ("loose", Some("justify"), false),
            ("IMG", Some("center"), false),
            ("para", Some("justify"), false),
        ])
    );
}

/// `test_the_spans_get_their_tags_back`: the tree is calibre's once the extraction is done;
/// while it runs the span is a `<div>`.
#[test]
fn block_span_pictures_get_their_tags_back() {
    let file = page(
        &format!("<p class=\"p\">x <span class=\"ac\">{SPAN_IMG}</span></p>"),
        SPAN_PICTURES_CSS,
    );
    let budget = TextBudget::new();
    let resolver = Resolver::new(&file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(&file, &resolver, &mut serials);
    let dom = &file.dom;
    let span = dom
        .descendants()
        .find(|&n| dom.children(n).iter().any(|&c| dom.tag(c) == "img"))
        .unwrap();
    assert_eq!(dom.tag(span), "span");
    let renamed = rename_by_display(&walk).unwrap();
    assert_eq!(dom.tag(span), "div");
    drop(renamed);
    assert_eq!(dom.tag(span), "span");
    drop(walk);
    extract(&file).unwrap();
    assert_eq!(dom.tag(span), "span");
}

/// `_page_share` of a margin the model holds: 1em is 12pt of the 384pt page, 3.125%.
fn share(margin: Option<&PyValue>) -> f64 {
    let Some(PyValue::Tuple(parts)) = margin else {
        return 0.0;
    };
    let (Some(PyValue::Str(mag)), Some(PyValue::Str(unit))) = (parts.first(), parts.get(1)) else {
        return 0.0;
    };
    let mag: f64 = mag.parse().unwrap();
    let share = match unit.as_str() {
        "$308" => mag * 3.125,
        "$314" => mag,
        other => panic!("{other}"),
    };
    (share * 10_000.0).round() / 10_000.0
}

/// The test's `_first_piece`: the first block's indent, drop cap, side margins as shares of
/// the page, and spans.
fn first_piece(body: &str) -> (PyValue, PyValue, f64, f64, PyValue) {
    let css = format!(
        "{SPAN_PICTURES_CSS} \
         .m4 {{ display: block; margin-left: 4em; text-indent: 1.5em }} \
         .m23 {{ display: block; margin-left: 3em; margin-right: 3em }} \
         .neg {{ margin-left: -1em }} \
         .m1 {{ display: block; margin-left: 1em; text-indent: 0 }} \
         .neg2 {{ margin-left: -2em }} \
         .dc {{ float: left; font-size: 3em }}"
    );
    let file = page(body, &css);
    let got = extract(&file).unwrap();
    let b = &got.blocks[0];
    let style = b.get("block_style").unwrap();
    let key = |k: &str| style.get(k).cloned().unwrap_or(PyValue::None);
    (
        key("indent"),
        key("drop_cap"),
        share(style.get("margin_left")),
        share(style.get("margin_right")),
        b.get("spans").cloned().unwrap(),
    )
}

/// `test_the_words_before_the_picture_are_the_paragraphs_first_line`: as the same paragraph
/// without the picture writes them (QA's C05, C08, F3_no_margin_arg and C04 on kfxgen #853): a
/// 4em margin, both side margins, an opening span's -1em folded into the indent (#781), -2em in
/// a 1em margin clamped, a floated initial a drop cap (#240).
#[test]
fn the_words_before_a_block_span_picture_are_the_paragraphs_first_line() {
    for (class, words) in [
        ("m4", "words"),
        ("m23", "words"),
        ("m4", "<span class=\"neg\">12</span> words"),
        ("m1", "<span class=\"neg2\">12</span> words"),
        ("p", "<span class=\"dc\">O</span>nce words"),
    ] {
        let split = first_piece(&format!(
            "<p class=\"{class}\">{words} <span class=\"ac\">{SPAN_IMG}</span></p>"
        ));
        let whole = first_piece(&format!("<p class=\"{class}\">{words}</p>"));
        assert_eq!(split, whole, "{class}: {words}");
    }
}

/// Each piece of words' (text, drop cap, the first run's span) with `first` as the `.dc`
/// paragraph's `::first-letter`.
fn piece_drops(body: &str, first: &str) -> Vec<(String, PyValue, Option<PyValue>)> {
    let css =
        format!(".ac {{ display: block; text-align: center }} .dc::first-letter {{ {first} }}");
    before_spacing(body, &css)
        .iter()
        .filter_map(|b| {
            let Some(PyValue::Str(text)) = b.get("text") else {
                return None;
            };
            if text.starts_with('\0') {
                return None;
            }
            let style = b.get("block_style");
            let drop = style.and_then(|s| s.get("drop_cap")).cloned();
            let first_run = match b.get("spans") {
                Some(PyValue::List(spans)) => spans.first().cloned(),
                _ => None,
            };
            Some((text.clone(), drop.unwrap_or(PyValue::None), first_run))
        })
        .collect()
}

/// A span (start, length, {("size", px)}).
fn size_run(len: i64, px: f64) -> Option<PyValue> {
    Some(PyValue::Tuple(vec![
        PyValue::Int(0),
        PyValue::Int(len),
        PyValue::Set(vec![PyValue::Tuple(vec![
            PyValue::Str("size".into()),
            PyValue::Float(px),
        ])]),
    ]))
}

/// `test_every_piece_of_words_drops_the_paragraphs_initial` (P851d D1-D3, QA's D01 on kfxgen
/// #853): every piece of words drops the paragraph's initial, of as many characters as the
/// first piece's, at its size; after an opening picture the words hold the first letter. The
/// port's test reads the model kfxgen hands its generator, which writes `$125`/`$126` from
/// `drop_cap` (`generate_typography.rs`).
#[test]
fn every_piece_of_words_round_block_span_pictures_drops_the_initial() {
    let first = "float: left; font-size: 3em";
    let img = SPAN_IMG;
    for (body, words, n) in [
        (
            format!("<p class=\"dc\">One <span class=\"ac\">{img}</span>two</p>"),
            vec!["One", "two"],
            1,
        ),
        (
            format!(
                "<p class=\"dc\">One <span class=\"ac\">{img}</span>two \
                 <span class=\"ac\">{img}</span>three</p>"
            ),
            vec!["One", "two", "three"],
            1,
        ),
        (
            format!("<p class=\"dc\">\u{201c}One <span class=\"ac\">{img}</span>two</p>"),
            vec!["\u{201c}One", "two"],
            2,
        ),
        (
            format!("<p class=\"dc\"><span class=\"ac\">{img}</span>Once words</p>"),
            vec!["Once words"],
            1,
        ),
    ] {
        let got = piece_drops(&body, first);
        let want: Vec<_> = words
            .iter()
            .map(|w| (w.to_string(), PyValue::Int(n), size_run(n, 48.0)))
            .collect();
        assert_eq!(got, want, "{body}");
    }
}

/// `test_a_raised_initial_is_not_repeated` (P851d D7): a first letter not floated drops
/// nothing, and the later piece's first letter keeps the paragraph's size.
#[test]
fn a_raised_initial_round_a_block_span_picture_is_not_repeated() {
    let got = piece_drops(
        &format!("<p class=\"dc\">One <span class=\"ac\">{SPAN_IMG}</span>two</p>"),
        "font-size: 3em",
    );
    assert_eq!(
        got,
        [
            ("One".to_owned(), PyValue::None, size_run(1, 48.0)),
            ("two".to_owned(), PyValue::None, None),
        ]
    );
}

/// `test_a_linked_picture_drawn_as_a_block_keeps_its_link` (QA's C21 on kfxgen #853): an
/// `<a href>` drawn as a block is not renamed, and its link stays on the picture.
#[test]
fn a_linked_picture_drawn_as_a_block_keeps_its_link() {
    let blocks = before_spacing(
        &format!("<p class=\"p\">a <a class=\"bc\" href=\"#x\">{SPAN_IMG}</a> b</p>"),
        ".bc { display: block; text-align: center }",
    );
    assert_eq!(blocks.len(), 1);
    let spans = format!("{:?}", blocks[0].get("spans"));
    assert!(spans.contains("#x"), "{spans}");
}

/// `test_a_blockquote_is_split_too`.
#[test]
fn a_blockquote_is_split_round_a_block_span_picture() {
    assert_eq!(
        span_shape(&format!(
            "<blockquote class=\"p\">quoted <span class=\"ac\">{SPAN_IMG}</span></blockquote>"
        )),
        shaped(&[
            ("quoted", Some("justify"), true),
            ("IMG", Some("center"), false)
        ])
    );
}

/// A comment before the picture adds only its tail to the words before it (kfxgen cbdec7b's
/// reading; kfxgen 987304d raises on the comment and leaves the file out, DIVERGENCES.md).
#[test]
fn a_comment_before_a_block_span_picture_adds_only_its_tail() {
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\"><!--words--><span class=\"ac\">{SPAN_IMG}</span> after</p>"
        )),
        shaped(&[
            ("IMG", Some("center"), false),
            ("after", Some("justify"), false)
        ])
    );
    assert_eq!(
        span_shape(&format!(
            "<p class=\"p\"><!--c-->lead <span class=\"ac\">{SPAN_IMG}</span> after</p>"
        )),
        shaped(&[
            ("lead", Some("justify"), true),
            ("IMG", Some("center"), false),
            ("after", Some("justify"), false),
        ])
    );
}

/// `levels` spans drawn as blocks below a `<p>`, each in a `<div>` in the one before (each a
/// child of a paragraph, so each can be renamed), or each straight in the one before when not
/// `in_divs`; the innermost round `many` empty `<span>`s and then a picture.
fn nested_block_span_pictures(
    levels: usize,
    many: usize,
    in_divs: bool,
) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = dom.append_child(body, "p");
    for level in 0..levels {
        if in_divs && level > 0 {
            n = dom.append_child(n, "div");
        }
        n = dom.append_child(n, "span");
        dom.set_attr(n, "class", Some("c"));
    }
    for _ in 0..many {
        dom.append_child(n, "span");
    }
    let img = dom.append_child(n, "img");
    dom.set_attr(img, "src", Some("a.png"));
    file_of(dom, ".c { display: block; text-align: center }")
}

/// The units `rename_by_display` charges on `file`, or its error, within `COST_LIMIT`; every
/// span has its own tag back once it is done.
fn picture_spans_charge(file: &deckle_kfxgen::book::File) -> Result<usize, ItemError> {
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(file, &resolver, &mut serials);
    let start = Instant::now();
    let got = rename_by_display(&walk).map(drop);
    let took = start.elapsed();
    assert!(took < COST_LIMIT, "{took:?}");
    let dom = &file.dom;
    assert!(
        dom.descendants()
            .all(|n| dom.attr(n, "class") != Some("c") || dom.tag(n) == "span")
    );
    got.map(|()| budget.charged())
}

/// Each span drawn as a block that is a child of a paragraph looks through what is below it
/// for a picture, as kfxgen does (nested ones look through the same elements once each): a
/// unit for each element each time. Past the file's budget the search stops the file. Spans
/// nested straight in each other are looked through only at the top: those below are children
/// of a span, which kfxgen looks through too but never renames, and the port passes over.
#[test]
fn the_search_below_block_span_pictures_is_charged() {
    let levels = (deckle_limits::MAX_DEPTH - 4) / 2;
    let charge =
        |many, in_divs| picture_spans_charge(&nested_block_span_pictures(levels, many, in_divs));
    assert_eq!(
        charge(400, true).unwrap() - charge(200, true).unwrap(),
        levels * 200
    );
    let got = charge(5_000, true);
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{got:?}"
    );
    assert_eq!(
        charge(400, false).unwrap() - charge(200, false).unwrap(),
        200
    );
}

/// The renaming resolves only an element that can still be renamed, a child of a `<p>`,
/// `<div>` or `<blockquote>` that is no `<a>` without a picture below it: 240,000 empty spans
/// in list items nested 120 deep, and 200,000 empty `<a id>`s in a hidden `<div>`, are none of
/// them resolved (kfxgen resolves each; from ccc8c90f to 9f668e8d the port did too, which took
/// 13 s in a debug build).
#[test]
fn the_renaming_resolves_no_element_that_cannot_be_renamed() {
    let worked_out = |file: &deckle_kfxgen::book::File| {
        let budget = TextBudget::new();
        let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
        let mut serials = Serials::default();
        let walk = Walk::new(file, &resolver, &mut serials);
        drop(rename_by_display(&walk).unwrap());
        resolver.worked_out()
    };
    let (mut dom, body) = empty_page();
    let mut n = body;
    for _ in 0..120 {
        n = dom.append_child(n, "ol");
        n = dom.append_child(n, "li");
        for _ in 0..2_000 {
            dom.append_child(n, "span");
        }
    }
    assert_eq!(worked_out(&file_of(dom, "")), 0);
    let (mut dom, body) = empty_page();
    let hidden = dom.append_child(body, "div");
    dom.set_attr(hidden, "class", Some("h"));
    for i in 0..200_000 {
        let a = dom.append_child(hidden, "a");
        dom.set_attr(a, "id", Some(&format!("i{i}")));
    }
    // The `<div>`, which the search for blocks drawn inline resolves.
    assert_eq!(worked_out(&file_of(dom, ".h { display: none }")), 1);
}

/// `levels` `<a id>`s, each in a `<div>` in the one before, each holding `many` empty spans
/// and the next `<div>`: none drawn as a block, so none is looked through for a picture.
fn nested_named_anchors(levels: usize, many: usize) -> deckle_kfxgen::book::File {
    let (mut dom, body) = empty_page();
    let mut n = body;
    for level in 0..levels {
        n = dom.append_child(n, "div");
        n = dom.append_child(n, "a");
        dom.set_attr(n, "id", Some(&format!("a{level}")));
        for _ in 0..many {
            dom.append_child(n, "span");
        }
    }
    file_of(dom, "")
}

/// An `<a>` without a link that holds elements is resolved, and looked through for a picture
/// only when it is drawn as a block and not floated, as kfxgen orders them: nested `<a id>`s
/// in `<div>`s round many elements are not each looked through to the bottom, and the charge
/// grows with the elements and no faster (aef2c68e looked each through, and refused this file
/// at 200 elements a level).
#[test]
fn nested_named_anchors_are_not_looked_through() {
    let levels = 120;
    let charge = |many| picture_spans_charge(&nested_named_anchors(levels, many)).unwrap();
    let (none, half, all) = (charge(0), charge(200), charge(400));
    assert_eq!(all - none, 2 * (half - none));
    // At most a unit for each element added, where looking each `<a>` through to the bottom
    // charges each about once for every level above it.
    assert!(all - none <= levels * 400, "{none}, {all}");
}

/// 10,000 sibling spans drawn as blocks round a picture each, in one `<p>`: each is looked
/// through once and charged a unit for its picture and one as the paragraph's child, so the
/// charge grows with the count and no faster (the renaming takes 0.48 s in a debug build,
/// 64 ms in a release build). 2,000 of them convert to their 2,000 pictures; the walk after
/// the renaming costs the same for each picture block, so more show nothing new.
#[test]
fn many_block_span_pictures_in_one_paragraph_are_charged_once_each() {
    let siblings = |n: usize| {
        let (mut dom, body) = empty_page();
        let p = dom.append_child(body, "p");
        for _ in 0..n {
            let span = dom.append_child(p, "span");
            dom.set_attr(span, "class", Some("c"));
            let img = dom.append_child(span, "img");
            dom.set_attr(img, "src", Some("a.png"));
        }
        file_of(dom, ".c { display: block; text-align: center }")
    };
    let ten = picture_spans_charge(&siblings(10_000)).unwrap();
    let five = picture_spans_charge(&siblings(5_000)).unwrap();
    let none = picture_spans_charge(&siblings(0)).unwrap();
    assert_eq!(ten - none, 2 * (five - none));
    assert!(ten - none >= 2 * 10_000, "{ten} - {none}");
    let file = siblings(2_000);
    let start = Instant::now();
    let got = extract(&file).unwrap();
    assert!(start.elapsed() < COST_LIMIT, "{:?}", start.elapsed());
    assert_eq!(got.blocks.len(), 2_000);
}

/// What `PyValue` holds below `v`, strings and dict values both, in order.
fn walk_py<'a>(v: &'a PyValue, out: &mut Vec<&'a PyValue>) {
    out.push(v);
    match v {
        PyValue::List(items) | PyValue::Tuple(items) => items.iter().for_each(|i| walk_py(i, out)),
        PyValue::Dict(pairs) => pairs.iter().for_each(|(_, i)| walk_py(i, out)),
        _ => {}
    }
}

/// The (size hint, float side) of every picture token in the blocks of `body`: kfxgen's
/// `tests/unit/test_floats.py` `_tokens(_blocks(body, css))`.
fn picture_floats(body: &str, css: &str) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let blocks: Vec<PyValue> = before_spacing(body, css).iter().map(Block::to_py).collect();
    blocks.iter().for_each(|b| walk_py(b, &mut all));
    let mut out = Vec::new();
    for v in all {
        let Some(text) = v.as_str() else { continue };
        for token in text.split('\0').filter(|t| t.starts_with("IMG\u{1}")) {
            let fields: Vec<&str> = token.split('\u{1}').collect();
            let field = |i: usize| fields.get(i).copied().unwrap_or_default().to_owned();
            out.push((field(3), field(4)));
        }
    }
    out
}

/// `(side, width)` of every floated box in the blocks of `body`: `_floated_boxes`.
fn floated_boxes(body: &str, css: &str) -> Vec<(PyValue, Option<PyValue>)> {
    let mut all = Vec::new();
    let blocks: Vec<PyValue> = before_spacing(body, css).iter().map(Block::to_py).collect();
    blocks.iter().for_each(|b| walk_py(b, &mut all));
    let mut out = Vec::new();
    for v in all {
        if v.get("type") != Some(&PyValue::Str("box".into())) {
            continue;
        }
        let Some(boxed) = v.get("box") else { continue };
        if let Some(side) = boxed.get("float").filter(|s| s.is_truthy()) {
            out.push((side.clone(), boxed.get("width").cloned()));
        }
    }
    out
}

const WRAPPER_CSS: &str = ".fr { float: right } .fl { float: left } \
    .w30 { float: right; width: 30% } .center { text-align: center }";
const WRAPPED: &str = "<img src=\"a.png\" alt=\"A\"/>";

/// kfxgen 840c590's `test_a_picture_floats_with_its_wrapper` (#845): a floated wrapper further
/// up, holding nothing else a reader sees, floats the picture on its own side.
#[test]
fn a_picture_floats_with_its_wrapper() {
    let img = WRAPPED;
    let euclid = format!("<div class=\"center\"><p>\n</p><p>{img}</p></div>");
    let cases = [
        (format!("<div class=\"fr\">{euclid}</div>"), "right"),
        (format!("<div class=\"fl\">{euclid}</div>"), "left"),
        (format!("<div class=\"fr\"><div>{img}</div></div>"), "right"),
        (format!("<div class=\"fl\"><p>{img}</p></div>"), "left"),
        // A paragraph of a non-breaking space draws nothing either.
        (
            format!("<div class=\"fr\"><p>\u{a0}</p><p>{img}</p></div>"),
            "right",
        ),
        // #243's own parent, holding a line break or an empty anchor beside the picture.
        (format!("<p class=\"fr\">{img}<br/></p>"), "right"),
        (
            format!("<div class=\"fl\"><a id=\"x\"></a>{img}</div>"),
            "left",
        ),
        // An anchor with no link around it is not a linked picture.
        (
            format!("<div class=\"fr\"><div><a id=\"y\">{img}</a></div></div>"),
            "right",
        ),
        (
            format!("<p>words <span class=\"fr\"><span>{img}</span></span> more</p>"),
            "right",
        ),
    ];
    for (body, side) in cases {
        assert_eq!(
            picture_floats(&body, WRAPPER_CSS),
            [(String::new(), side.to_owned())],
            "{body}"
        );
    }
}

/// `test_a_wrapper_with_a_width_floats_it_at_that_width`: the wrapper's width is the picture's,
/// as for a picture alone in its floated parent; its own size stays when it is not `w=100%`.
#[test]
fn a_wrapper_with_a_width_floats_it_at_that_width() {
    let want = [("w=30%".to_owned(), "right".to_owned())];
    let wrapped = format!("<div class=\"w30\"><div class=\"center\"><p>{WRAPPED}</p></div></div>");
    assert_eq!(picture_floats(&wrapped, WRAPPER_CSS), want);
    let full = wrapped.replace("alt=\"A\"", "alt=\"A\" style=\"width:100%\"");
    assert_eq!(picture_floats(&full, WRAPPER_CSS), want);
    let own = wrapped.replace("alt=\"A\"", "alt=\"A\" style=\"width:10px\"");
    assert_eq!(
        picture_floats(&own, WRAPPER_CSS),
        [("w=10px".to_owned(), "right".to_owned())]
    );
}

/// `test_a_wrapper_of_more_leaves_it_unfloated`: words, another picture, a drawn `<table>`,
/// `<hr>`, `<video>`, `<object>` or `<embed>` beside it, or no float at all. (An `<svg>` or
/// `<math>` is in `a_wrapper_holding_an_svg_or_math_leaves_the_picture_unfloated`, in
/// `convert_inline.rs`: the block walk does not take an `<svg>` yet.)
#[test]
fn a_wrapper_of_more_leaves_it_unfloated() {
    let img = WRAPPED;
    for body in [
        format!("<div class=\"fr\"><div><p>{img}</p><p>Fig. 5</p></div></div>"),
        format!("<div class=\"fr\"><div>{img}{img}</div></div>"),
        format!("<div class=\"fr\"><div>{img}<table></table></div></div>"),
        format!("<div class=\"fr\"><div>{img}<hr/></div></div>"),
        format!("<div class=\"fr\"><div>{img}<video></video></div></div>"),
        format!("<div class=\"fr\"><div>{img}<object></object></div></div>"),
        format!("<div class=\"fr\"><div>{img}<embed/></div></div>"),
        format!("<div><div><p>{img}</p></div></div>"),
    ] {
        let got = picture_floats(&body, WRAPPER_CSS);
        assert!(
            got.iter().all(|(_, side)| side.is_empty()),
            "{body}: {got:?}"
        );
        assert!(!got.is_empty(), "{body}");
    }
}

/// `test_a_picture_written_unfloated_keeps_the_wrappers_box`: a linked picture, and one in a
/// table cell or list item, is written unfloated, so the sized wrapper keeps its floated box.
#[test]
fn a_picture_written_unfloated_keeps_the_wrappers_box() {
    let img = WRAPPED;
    let want = [(PyValue::Str("right".into()), Some(PyValue::Float(30.0)))];
    for body in [
        format!("<div class=\"w30\"><p><a href=\"#x\">{img}</a></p></div>"),
        format!("<div class=\"w30\"><a href=\"#x\">{img}</a></div>"),
        format!("<table><tr><td><div class=\"w30\"><p>{img}</p></div></td></tr></table>"),
        format!("<table><tr><th><div class=\"w30\"><p>{img}</p></div></th></tr></table>"),
        format!("<ul><li><div class=\"w30\"><p>{img}</p></div></li></ul>"),
    ] {
        assert_eq!(floated_boxes(&body, WRAPPER_CSS), want, "{body}");
        let got = picture_floats(&body, WRAPPER_CSS);
        assert!(
            got.iter().all(|(_, side)| side.is_empty()),
            "{body}: {got:?}"
        );
        assert!(!got.is_empty(), "{body}");
    }
}
