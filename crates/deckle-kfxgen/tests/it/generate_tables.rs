// SPDX-License-Identifier: GPL-3.0-only
//! Tables against kfxgen's KFX (phase 1 plan, Task 8).
use deckle_kfx::fragment::FragmentList;
use deckle_kfx::ion::{Struct, Value};
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::generate_inline::{entry, item};
use crate::generate_skeleton::matches_kfxgen;

#[test]
fn table_cells_matches_kfxgen() {
    matches_kfxgen("table_cells");
}

#[test]
fn table_layout_matches_kfxgen() {
    matches_kfxgen("table_layout");
}

#[test]
fn table_paragraph_cells_matches_kfxgen() {
    matches_kfxgen("table_paragraph_cells");
}

/// Borders, widths, padding, groups, header and empty cells, runs and ids no EPUB-made
/// fixture reaches.
#[test]
fn table_parts_matches_kfxgen() {
    matches_kfxgen("table_parts");
}

/// A chapter's title in or over a table.
#[test]
fn table_title_matches_kfxgen() {
    matches_kfxgen("table_title");
}

/// A chapter's title in its table past spacer rows, with no letter or digit, and in the order
/// the table is written (kfxgen #827, #830, #832).
#[test]
fn table_title_spacers_matches_kfxgen() {
    matches_kfxgen("table_title_spacers");
}

/// kfxgen's `quantize` raises on a cell padding too wide for 28 digits (:2071): a model
/// error naming the padding, not a panic or a padding of 0. The cell's table is 50% wide,
/// so 1.5e24 ems is 9.375e24 %, 25 digits and 3 decimals: still written; 1.7e24 ems is 1.0625e25 %, one digit too many.
#[test]
fn a_padding_kfxgen_cannot_write_is_a_model_error() {
    for (em, ok) in [(1.5e24, true), (1.7e24, false), (1e300, false)] {
        let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
        let chapter = item(entry(&mut model.args, "chapters"), 1);
        let table = entry(item(entry(chapter, "blocks"), 1), "table");
        let cell = item(entry(item(entry(table, "rows"), 0), "cells"), 0);
        *entry(entry(cell, "padding"), "right") = PyValue::Float(em);
        match generate(&model) {
            Ok(_) => assert!(ok, "{em}"),
            Err(GenerateError::Model(m)) => assert!(!ok && m.contains("padding"), "{em}: {m}"),
            Err(e) => panic!("{em}: {e}"),
        }
    }
}

/// A run that starts outside its cell's text is a model error: the positions map walked
/// from the run's start, to a panic past the end and without limit before it (issue #4).
#[test]
fn a_cell_run_outside_the_text_is_a_model_error() {
    let tcy = PyValue::Tuple(vec![
        PyValue::Str("tcy".into()),
        PyValue::Tuple(vec![PyValue::Int(0), PyValue::Str("12".into())]),
    ]);
    for (start, ok) in [
        (0, true),
        (4, true),
        (5, false),
        (2027, false),
        (1 << 60, false),
        (-1, false),
        (-100_000_000, false),
    ] {
        let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
        let chapter = item(entry(&mut model.args, "chapters"), 1);
        let table = entry(item(entry(chapter, "blocks"), 1), "table");
        let cell = item(entry(item(entry(table, "rows"), 0), "cells"), 0);
        let run = PyValue::Tuple(vec![
            PyValue::Int(start),
            PyValue::Int(1),
            PyValue::Set(vec![tcy.clone()]),
        ]);
        *cell = PyValue::Dict(vec![
            (PyValue::Str("text".into()), PyValue::Str("Kept".into())),
            (PyValue::Str("spans".into()), PyValue::List(vec![run])),
        ]);
        match generate(&model) {
            Ok(_) => assert!(ok, "{start}"),
            Err(GenerateError::Model(m)) => assert!(!ok && m.contains("spans"), "{start}: {m}"),
            Err(e) => panic!("{start}: {e}"),
        }
    }
}

/// Colspans that sum past an i64 are no panic (issue #12): kfxgen's ints have no bound.
#[test]
fn colspans_past_an_i64_do_not_panic() {
    let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
    let chapter = item(entry(&mut model.args, "chapters"), 1);
    let table = entry(item(entry(chapter, "blocks"), 1), "table");
    let cells = entry(item(entry(table, "rows"), 0), "cells");
    for (i, n) in [(0, i64::MAX), (1, i64::MAX)] {
        let PyValue::Dict(cell) = item(cells, i) else {
            panic!("not a dict")
        };
        cell.retain(|(k, _)| k.as_str() != Some("colspan"));
        cell.push((PyValue::Str("colspan".into()), PyValue::Int(n)));
    }
    let _ = generate(&model);
}

/// The first dict of `"type": kind` under `v`.
fn block_of<'a>(v: &'a mut PyValue, kind: &str) -> Option<&'a mut PyValue> {
    let is = matches!(&*v, PyValue::Dict(p) if p.iter().any(|(k, t)| k.as_str() == Some("type") && t.as_str() == Some(kind)));
    if is {
        return Some(v);
    }
    match v {
        PyValue::Dict(p) => p.iter_mut().find_map(|(_, x)| block_of(x, kind)),
        PyValue::List(l) | PyValue::Tuple(l) => l.iter_mut().find_map(|x| block_of(x, kind)),
        _ => None,
    }
}

fn put(dict: &mut PyValue, key: &str, value: PyValue) {
    let PyValue::Dict(pairs) = dict else {
        panic!("not a dict")
    };
    pairs.retain(|(k, _)| k.as_str() != Some(key));
    pairs.push((PyValue::Str(key.into()), value));
}

/// Keys kfxgen reads on a block of another type are refused, not ignored, and a row order of
/// None, which kfxgen cannot sort, is a model error (issue #13).
#[test]
fn keys_kfxgen_reads_on_another_block_are_refused() {
    let dict = |k: &str, v: PyValue| PyValue::Dict(vec![(PyValue::Str(k.into()), v)]);
    let rtl = || dict("direction", PyValue::Str("rtl".into()));
    type Edit<'a> = Box<dyn Fn(&mut PyValue) + 'a>;
    let cases: Vec<(&str, &str, Edit<'_>, &str)> = vec![
        (
            "table_parts",
            "table",
            Box::new(|b| put(b, "heading", PyValue::Bool(true))),
            "a table marked as a heading",
        ),
        (
            "table_parts",
            "table",
            Box::new(move |b| put(b, "box", rtl())),
            "boxes",
        ),
        (
            "boxes",
            "box",
            Box::new(move |b| put(b, "block_style", dict("bidi", rtl()))),
            "a direction on a rule's or box's own style",
        ),
        (
            "rules_spaces",
            "rule",
            Box::new(|b| put(b, "text", PyValue::Str("x".into()))),
            "a rule with text or a box",
        ),
        (
            "rules_spaces",
            "rule",
            Box::new(move |b| put(b, "box", rtl())),
            "a rule with text or a box",
        ),
    ];
    for (fixture, kind, edit, feature) in cases {
        let dir = deckle_kfx::fixtures::kfxgen(&format!("models/{fixture}"));
        let mut model = load_model(&dir).unwrap();
        edit(block_of(&mut model.args, kind).unwrap());
        match generate(&model) {
            Err(GenerateError::Unsupported(f)) => assert_eq!(f, feature),
            other => panic!("{feature}: {:?}", other.map(|_| ())),
        }
    }
    let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
    let table = entry(block_of(&mut model.args, "table").unwrap(), "table");
    put(item(entry(table, "rows"), 0), "source_order", PyValue::None);
    match generate(&model) {
        Err(GenerateError::Model(m)) => assert!(m.contains("source_order"), "{m}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// Every cell paragraph under `v` marked as one of a run of short lines set tight (#331).
fn tighten_cell_paragraphs(v: &mut PyValue) -> usize {
    match v {
        PyValue::Dict(pairs) => {
            let mut n = 0;
            for (k, v) in pairs.iter_mut() {
                if k.as_str() == Some("cells")
                    && let PyValue::List(cells) = v
                {
                    for cell in cells {
                        if let PyValue::Dict(c) = cell
                            && let Some((_, PyValue::List(paragraphs))) =
                                c.iter_mut().find(|(k, _)| k.as_str() == Some("paragraphs"))
                        {
                            for p in paragraphs {
                                put(p, "tight", PyValue::Bool(true));
                                n += 1;
                            }
                        }
                    }
                } else {
                    n += tighten_cell_paragraphs(v);
                }
            }
            n
        }
        PyValue::List(items) | PyValue::Tuple(items) => {
            items.iter_mut().map(tighten_cell_paragraphs).sum()
        }
        _ => 0,
    }
}

/// The converter marks short lines with no gap between them `tight`, in a table cell too;
/// kfxgen's generator writes a cell's text paragraph from other keys and never reads it
/// (`native_generator.py` at d43b54f), so the book is the same with or without it. The phase 4
/// review's I-1: the port refused the key as unknown.
#[test]
fn tight_lines_in_a_table_cell_are_written_as_kfxgen_writes_them() {
    let model = load_model(&deckle_kfx::fixtures::kfxgen(
        "models/table_paragraph_cells",
    ))
    .unwrap();
    let mut tight = model.clone();
    assert!(tighten_cell_paragraphs(&mut tight.args) > 0);
    assert_eq!(
        generate(&tight).unwrap().bytes,
        generate(&model).unwrap().bytes
    );
}

/// Every table's `$278` entry in the storylines of `fragments`, in the order written.
pub(crate) fn table_entries(fragments: &FragmentList) -> Vec<&Struct> {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Struct>) {
        let Some(s) = v.unannotated().as_struct() else {
            return;
        };
        if s.get("$159").and_then(Value::as_sym).map(|x| x.as_str()) == Some("$278") {
            out.push(s);
        }
        for kid in s.get("$146").and_then(Value::as_list).into_iter().flatten() {
            walk(kid, out);
        }
    }
    let mut out = Vec::new();
    for f in fragments.iter().filter(|f| f.ftype.as_str() == "$259") {
        walk(&f.value, &mut out);
    }
    out
}

/// A `$278` entry's `$150`, `$456` and `$457`: (collapse, vertical, horizontal), each length
/// as `coefficient e exponent unit`.
pub(crate) fn spacing_keys(entry: &Struct) -> (bool, String, String) {
    let length = |key: &str| {
        let m = entry.get(key).and_then(Value::as_struct).unwrap();
        let Some(Value::Decimal(d)) = m.get("$307") else {
            panic!("{key}: no decimal");
        };
        let unit = m.get("$306").and_then(Value::as_sym).unwrap().as_str();
        format!("{}e{} {unit}", d.coefficient, d.exponent)
    };
    let collapse = match entry.get("$150") {
        Some(Value::Bool(b)) => *b,
        v => panic!("$150: {v:?}"),
    };
    (collapse, length("$456"), length("$457"))
}

/// `key` set to `value` on the table of every table block under `v`.
fn on_every_table(v: &mut PyValue, key: &str, value: &PyValue) {
    let is_table = matches!(&*v, PyValue::Dict(p) if p.iter().any(|(k, t)| k.as_str() == Some("type") && t.as_str() == Some("table")));
    if is_table {
        let PyValue::Dict(pairs) = v else { return };
        if let Some((_, table)) = pairs.iter_mut().find(|(k, _)| k.as_str() == Some("table")) {
            put(table, key, value.clone());
        }
        return;
    }
    match v {
        PyValue::Dict(p) => p
            .iter_mut()
            .for_each(|(_, x)| on_every_table(x, key, value)),
        PyValue::List(l) | PyValue::Tuple(l) => {
            l.iter_mut().for_each(|x| on_every_table(x, key, value))
        }
        _ => {}
    }
}

/// A table's `collapse` and `spacing` as kfxgen 1bf329c's `_table_entry_keys` writes them on
/// its `$278` entry (P850): `$150`, then `$456` the vertical spacing and `$457` the horizontal,
/// in Previewer's key order, each `IonDecimal(f"{round(n, 4):g}")`. The first four cases are
/// kfxgen's own test's; the rest, kfxgen's values for the same extras (its generator run on
/// them): `:g` past six digits, rounding to 4 places and to 0, an int, `zip` taking one pair
/// or the first two, an empty spacing and a falsy collapse leaving the defaults.
#[test]
fn a_table_writes_its_collapse_and_spacing() {
    let s = |x: &str| PyValue::Str(x.to_owned());
    let pair = |n: PyValue, unit: &str| PyValue::Tuple(vec![n, s(unit)]);
    let f = |n: f64, unit: &str| pair(PyValue::Float(n), unit);
    let spacing = |pairs: Vec<PyValue>| PyValue::Tuple(pairs);
    let pt = |n: &str| format!("{n} $318");
    let em = |n: &str| format!("{n} $308");
    let cases = [
        (None, None, (false, pt("9e-1"), pt("9e-1"))),
        (
            Some(PyValue::Bool(true)),
            Some(spacing(vec![f(1.8, "$318"), f(5.4, "$318")])),
            (true, pt("54e-1"), pt("18e-1")),
        ),
        (
            None,
            Some(spacing(vec![f(0.5, "$308"), f(0.5, "$308")])),
            (false, em("5e-1"), em("5e-1")),
        ),
        (
            None,
            Some(spacing(vec![
                pair(PyValue::Int(0), "$318"),
                pair(PyValue::Int(0), "$318"),
            ])),
            (false, pt("0e0"), pt("0e0")),
        ),
        (
            None,
            Some(spacing(vec![f(4_500_000.0, "$318"); 2])),
            (false, pt("45e5"), pt("45e5")),
        ),
        (
            None,
            Some(spacing(vec![f(4.5e306, "$318"); 2])),
            (false, pt("45e305"), pt("45e305")),
        ),
        (
            None,
            Some(spacing(vec![f(1.23456789, "$308"); 2])),
            (false, em("12346e-4"), em("12346e-4")),
        ),
        (
            None,
            Some(spacing(vec![f(1.8e-5, "$318"); 2])),
            (false, pt("0e0"), pt("0e0")),
        ),
        (
            None,
            Some(spacing(vec![f(2.0, "$318")])),
            (false, pt("9e-1"), pt("2e0")),
        ),
        (
            None,
            Some(spacing(vec![
                f(1.0, "$318"),
                f(2.0, "$318"),
                f(3.0, "$318"),
            ])),
            (false, pt("2e0"), pt("1e0")),
        ),
        (
            None,
            Some(spacing(Vec::new())),
            (false, pt("9e-1"), pt("9e-1")),
        ),
        (
            None,
            Some(spacing(vec![
                pair(PyValue::Int(7), "$318"),
                pair(PyValue::Int(10_000_000), "$318"),
            ])),
            (false, pt("1e7"), pt("7e0")),
        ),
        (Some(PyValue::Int(0)), None, (false, pt("9e-1"), pt("9e-1"))),
    ];
    for (i, (collapse, spacing, want)) in cases.into_iter().enumerate() {
        let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
        if let Some(c) = &collapse {
            on_every_table(&mut model.args, "collapse", c);
        }
        if let Some(sp) = &spacing {
            on_every_table(&mut model.args, "spacing", sp);
        }
        let out = generate(&model).unwrap();
        let tables = table_entries(&out.fragments);
        assert!(!tables.is_empty());
        for t in tables {
            assert_eq!(spacing_keys(t), want, "case {i}");
            let keys: Vec<&str> = t.iter().take(6).map(|(k, _)| k.as_str()).collect();
            assert_eq!(
                keys,
                ["$155", "$159", "$157", "$150", "$456", "$457"],
                "case {i}"
            );
        }
    }
}

/// A spacing kfxgen cannot write is a model error: an infinite number, which kfxgen raises on
/// when it serializes it (`abs()` of a str), and a pair of another shape, a unit no KFX symbol
/// names or a number of another type, which `_table_entry_keys` raises on or would write as a
/// symbol of the book's.
#[test]
fn a_spacing_kfxgen_cannot_write_is_a_model_error() {
    let s = |x: &str| PyValue::Str(x.to_owned());
    let pair = |n: PyValue, unit: &str| PyValue::Tuple(vec![n, s(unit)]);
    for bad in [
        PyValue::Tuple(vec![pair(PyValue::Float(f64::INFINITY), "$318"); 2]),
        PyValue::Tuple(vec![pair(PyValue::Float(f64::NAN), "$318"); 2]),
        PyValue::Tuple(vec![PyValue::Tuple(vec![PyValue::Float(1.0)])]),
        PyValue::Tuple(vec![pair(PyValue::Float(1.0), "pt")]),
        PyValue::Tuple(vec![pair(s("1"), "$318")]),
        s("2px"),
    ] {
        let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/table_parts")).unwrap();
        on_every_table(&mut model.args, "spacing", &bad);
        match generate(&model) {
            Err(GenerateError::Model(m)) => assert!(
                m.ends_with(".table.spacing: [(finite number, unit), (finite number, unit)]"),
                "{bad:?}: {m}"
            ),
            r => panic!("{bad:?}: {:?}", r.map(|_| ())),
        }
    }
}
