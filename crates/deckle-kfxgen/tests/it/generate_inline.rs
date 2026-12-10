// SPDX-License-Identifier: GPL-3.0-only
//! Inline runs, links and anchors against kfxgen's KFX (phase 1 plan, Task 6).
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::generate_skeleton::matches_kfxgen;

#[test]
fn sub_super_marks_matches_kfxgen() {
    matches_kfxgen("sub_super_marks");
}

#[test]
fn linked_toc_matches_kfxgen() {
    matches_kfxgen("linked_toc");
}

#[test]
fn marker_offsets_matches_kfxgen() {
    matches_kfxgen("marker_offsets");
}

/// Run flags, link targets and ids no shim or Calibre-path fixture reaches.
#[test]
fn inline_runs_matches_kfxgen() {
    matches_kfxgen("inline_runs");
}

#[test]
fn nested_contents_matches_kfxgen() {
    matches_kfxgen("nested_contents");
}

#[test]
fn heading_runs_matches_kfxgen() {
    matches_kfxgen("heading_runs");
}

#[test]
fn links_matches_kfxgen() {
    matches_kfxgen("links");
}

/// A span's own margins on its runs, in em, px and %, summed when nested, and none left
/// negative at the start of a piece after an empty line (#781, kfxgen 6b1512e).
#[test]
fn span_margins_matches_kfxgen() {
    matches_kfxgen("span_margins");
}

/// The value at `key` of a Python dict.
pub(crate) fn entry<'a>(dict: &'a mut PyValue, key: &str) -> &'a mut PyValue {
    let PyValue::Dict(pairs) = dict else {
        panic!("not a dict")
    };
    let (_, v) = pairs
        .iter_mut()
        .find(|(k, _)| k.as_str() == Some(key))
        .unwrap();
    v
}

pub(crate) fn item(list: &mut PyValue, i: usize) -> &mut PyValue {
    let PyValue::List(items) = list else {
        panic!("not a list")
    };
    &mut items[i]
}

/// Math is out of scope: a span holding an equation is an error, not a silent drop.
#[test]
fn math_span_is_reported_unsupported() {
    let dir = deckle_kfx::fixtures::kfxgen("models/minimal");
    let mut model = load_model(&dir).unwrap();
    let chapter = item(entry(&mut model.args, "chapters"), 0);
    let paragraph = item(entry(chapter, "blocks"), 1);
    // `make_math_flag`: ("math", (serial, drawing, alt, source)).
    let math = PyValue::Tuple(vec![
        PyValue::Str("math".into()),
        PyValue::Tuple(vec![
            PyValue::Int(0),
            PyValue::None,
            PyValue::Str("x".into()),
            PyValue::Str("<math/>".into()),
        ]),
    ]);
    *entry(paragraph, "spans") = PyValue::List(vec![PyValue::Tuple(vec![
        PyValue::Int(0),
        PyValue::Int(5),
        PyValue::Set(vec![math]),
    ])]);
    assert!(matches!(
        generate(&model),
        Err(GenerateError::Unsupported("math"))
    ));
}

/// A chapter's heading level picks a `$798` unit, of which there are six: another is an
/// error in the model, not a panic.
#[test]
fn chapter_heading_level_out_of_range_is_a_model_error() {
    let dir = deckle_kfx::fixtures::kfxgen("models/minimal");
    let mut model = load_model(&dir).unwrap();
    let PyValue::Dict(chapter) = item(entry(&mut model.args, "chapters"), 0) else {
        panic!("not a dict")
    };
    chapter.push((PyValue::Str("heading_level".into()), PyValue::Int(7)));
    // With no blocks, no book heading's level replaces the chapter's.
    chapter.retain(|(k, _)| k.as_str() != Some("blocks"));
    assert!(matches!(
        generate(&model),
        Err(GenerateError::Model(m)) if m.contains("heading_level")
    ));
}

/// A run past ±2^61 characters, or whose end overflows, is a model error naming the spans:
/// the port subtracts text lengths from run ends and takes their differences in an i64.
#[test]
fn a_run_out_of_range_is_a_model_error() {
    let edge = 1i64 << 61;
    let cases = [
        (i64::MAX - 1, 5, false),
        (i64::MIN, 1, false),
        (edge, 1, false),
        (-edge - 1, 1, false),
        (edge - 10, 5, true),
        (-edge, 1, true),
    ];
    for name in ["frame_edges", "heading_runs", "box_titles", "table_parts"] {
        for (start, len, ok) in cases {
            let mut model =
                load_model(&deckle_kfx::fixtures::kfxgen(&format!("models/{name}"))).unwrap();
            let PyValue::List(chapters) = entry(&mut model.args, "chapters") else {
                panic!("chapters")
            };
            for chapter in chapters {
                let PyValue::List(blocks) = entry(chapter, "blocks") else {
                    continue;
                };
                for block in blocks {
                    let PyValue::Dict(pairs) = block else {
                        continue;
                    };
                    for (k, v) in pairs.iter_mut() {
                        if k.as_str() == Some("spans") {
                            *v = PyValue::List(vec![PyValue::Tuple(vec![
                                PyValue::Int(start),
                                PyValue::Int(len),
                                PyValue::Set(vec![PyValue::Str("bold".to_owned())]),
                            ])]);
                        }
                    }
                }
            }
            match generate(&model) {
                Err(GenerateError::Model(m)) if !ok => assert!(m.contains("spans"), "{m}"),
                Err(GenerateError::Model(m)) => panic!("{name} {start} {len}: {m}"),
                _ if ok => {}
                Ok(_) | Err(_) => panic!("{name} {start} {len}: no model error"),
            }
        }
    }
}

/// A run's margin kfxgen can't write as a number raises when it serializes it (`abs()` of
/// "inf" or "nan", a px past a float once made pt), so the book fails there too: the port's is a
/// model error. Nested spans summed past a float give "inf" (`convert_inline`'s
/// `span_margins_go_on_the_first_and_last_words`). 40 digits is a model error where kfxgen
/// writes a book (DIVERGENCES.md, "Block lengths deckle-kfx's decimal can't hold"). Two margins
/// on one side, which no converter makes, are refused: kfxgen takes either.
#[test]
fn a_run_margin_kfxgen_cant_write_is_a_model_error() {
    let with_margins = |margins: Vec<(&str, &str, &str)>| {
        let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/span_margins")).unwrap();
        let block = item(
            entry(item(entry(&mut model.args, "chapters"), 0), "blocks"),
            1,
        );
        let s = |x: &str| PyValue::Str(x.to_owned());
        let flags = margins
            .into_iter()
            .map(|(kind, mag, unit)| {
                PyValue::Tuple(vec![s(kind), PyValue::Tuple(vec![s(mag), s(unit)])])
            })
            .collect();
        *entry(block, "spans") = PyValue::List(vec![PyValue::Tuple(vec![
            PyValue::Int(0),
            PyValue::Int(4),
            PyValue::Set(flags),
        ])]);
        generate(&model)
    };
    let digits = format!("1{}", "0".repeat(39));
    let px_past_a_float = format!("{}e300", "9".repeat(30));
    for (kind, mag, unit) in [
        ("run-margin-left", "inf", "$308"),
        ("run-margin-right", "nan", "$308"),
        ("run-margin-left", digits.as_str(), "$308"),
        ("run-margin-right", "1e400", "$319"),
        ("run-margin-left", px_past_a_float.as_str(), "$319"),
    ] {
        match with_margins(vec![(kind, mag, unit)]) {
            Err(GenerateError::Model(m)) => assert!(m.contains("margin"), "{m}"),
            r => panic!("{mag:.10}: {:?}", r.map(|_| ())),
        }
    }
    assert!(matches!(
        with_margins(vec![
            ("run-margin-left", "1", "$308"),
            ("run-margin-left", "2", "$308")
        ]),
        Err(GenerateError::Unsupported(
            "a run of two margins on one side"
        ))
    ));
    assert!(with_margins(vec![("run-margin-left", "1e300", "$319")]).is_ok());
}
