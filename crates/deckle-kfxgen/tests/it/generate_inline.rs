// SPDX-License-Identifier: GPL-3.0-only
//! Inline runs, links and anchors against kfxgen's KFX (phase 1 plan, Task 6).
use std::collections::HashMap;

use deckle_kfx::ion::{Struct, Value};
use deckle_kfxgen::convert::{ConvertOptions, convert};
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::convert_book::book_of_pages;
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

/// Borders and the padding inside them on words in a sentence, one run each with what is
/// inside layered on it, a line under exactly a link's words left out, and boxes in a
/// vertical-rl page (#859, kfxgen cbdec7b).
#[test]
fn inline_borders_matches_kfxgen() {
    matches_kfxgen("inline_borders");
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

/// The paragraph before the one a test reads, so that one is not the book's first.
const FILLER: &str = "<p>Once upon a time there was a long opening paragraph.</p>";

/// Each run of the paragraph "a INNER z" in a `tag` of a book styled `css`: its text and its
/// `$157`, from the KFX the port makes of it. kfxgen cbdec7b's `_runs`
/// (tests/unit/test_inline_borders.py), through the port's converter and calibre's cascade
/// rather than a stub resolver, so each class is given in CSS.
fn runs_of(inner: &str, css: &str, tag: &str) -> Vec<(String, Struct)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.epub");
    let page = format!(
        "<head><title>T</title><style>.i {{ font-style: italic }}\n{css}</style></head>\
         <body>{FILLER}<{tag}>a {inner} z</{tag}></body>"
    );
    book_of_pages(&path, &[("a.xhtml", &page)], &[]);
    let got = convert(&path, &ConvertOptions::default()).unwrap();
    let kfx = generate(&got.model).unwrap();
    let frags = || kfx.fragments.iter();
    let named = |kind: &str| -> HashMap<String, &Value> {
        frags()
            .filter(|f| f.ftype.as_str() == kind)
            .filter_map(|f| Some((f.fid.as_ref()?.as_str().to_owned(), &f.value)))
            .collect()
    };
    let styles = named("$157");
    let texts = named("$145");
    let mut entries = Vec::new();
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Struct>) {
        let Some(s) = v.as_struct() else { return };
        out.push(s);
        for kid in s.get("$146").and_then(Value::as_list).into_iter().flatten() {
            walk(kid, out);
        }
    }
    for f in frags().filter(|f| f.ftype.as_str() == "$259") {
        walk(&f.value, &mut entries);
    }
    let sym = |v: Option<&Value>| v.and_then(Value::as_sym).map(|s| s.as_str().to_owned());
    for e in entries {
        let Some(r) = e.get("$145").and_then(Value::as_struct) else {
            continue;
        };
        let content = texts[&sym(r.get("name")).unwrap()];
        let index = r.get("$403").and_then(Value::as_int).unwrap() as usize;
        let text = content
            .as_struct()
            .unwrap()
            .get("$146")
            .unwrap()
            .as_list()
            .unwrap()[index]
            .as_str()
            .unwrap();
        if !text.starts_with("a ") {
            continue;
        }
        let chars: Vec<char> = text.chars().collect();
        return (e.get("$142").and_then(Value::as_list).into_iter().flatten())
            .map(|run| {
                let run = run.as_struct().unwrap();
                let at = |k: &str| run.get(k).and_then(Value::as_int).unwrap() as usize;
                let (start, len) = (at("$143"), at("$144"));
                let style = sym(run.get("$157"))
                    .and_then(|n| styles.get(&n)?.as_struct().cloned())
                    .unwrap_or_default();
                (chars[start..start + len].iter().collect(), style)
            })
            .collect();
    }
    panic!("no paragraph \"a ...\"")
}

/// A `$157` length as (magnitude, unit).
fn length_of(style: &Struct, key: &str) -> (f64, String) {
    let m = style.get(key).and_then(Value::as_struct).unwrap();
    let Some(Value::Decimal(d)) = m.get("$307") else {
        panic!("{key}: no decimal")
    };
    let n = d.coefficient as f64 * 10f64.powi(d.exponent);
    let unit = m.get("$306").and_then(Value::as_sym).unwrap().as_str();
    (n, unit.to_owned())
}

fn has(style: &Struct, key: &str) -> bool {
    style.get(key).is_some()
}

fn symbol(style: &Struct, key: &str) -> String {
    style
        .get(key)
        .and_then(Value::as_sym)
        .unwrap()
        .as_str()
        .to_owned()
}

/// The texts of the runs `pick` keeps.
fn texts(runs: &[(String, Struct)], pick: impl Fn(&Struct) -> bool) -> Vec<String> {
    runs.iter()
        .filter(|(_, s)| pick(s))
        .map(|(t, _)| t.clone())
        .collect()
}

/// One side or all drawn: `$93` all, `$94`..`$97` one each (#859's `_bordered`).
fn bordered(style: &Struct) -> bool {
    ["$93", "$94", "$95", "$96", "$97"]
        .iter()
        .any(|k| has(style, k))
}

/// kfxgen's BOX: an inline element with all four sides solid, 1px.
const BOX: &str = ".b { border: 1px solid black }";
/// kfxgen's LINE: only a line under the words, in red.
const LINE: &str = ".b { border-bottom: 1px solid rgb(204, 0, 0) }";

/// B01: a bordered run is written with its border, black written as no colour.
#[test]
fn a_bordered_run_is_written_with_its_border() {
    let runs = runs_of(r#"<span class="b">one two</span>"#, BOX, "p");
    let [(text, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(text, "one two");
    assert_eq!(length_of(style, "$93"), (0.45, "$318".into()));
    assert_eq!(symbol(style, "$88"), "$328");
    assert!(!has(style, "$83"));
}

/// B07: the bottom side alone, dotted and green.
#[test]
fn a_bordered_run_of_one_side_has_its_colour() {
    let css = ".b { border-bottom: 2px dotted rgb(0, 136, 0) }";
    let runs = runs_of(r#"<span class="b">one</span>"#, css, "p");
    let [(_, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(length_of(style, "$96"), (0.9, "$318".into()));
    assert_eq!(symbol(style, "$91"), "$331");
    assert_eq!(style.get("$86").and_then(Value::as_int), Some(0xFF00_8800));
    for k in ["$93", "$88", "$94", "$95", "$97"] {
        assert!(!has(style, k), "{k}");
    }
}

/// B24: three runs of words, one box round them all.
#[test]
fn bold_and_italic_inside_a_border_stay_in_one_box() {
    let inner = r#"<span class="b">one <i class="i">two</i> three</span>"#;
    let runs = runs_of(inner, BOX, "p");
    assert_eq!(texts(&runs, |s| has(s, "$93")), ["one two three"]);
    assert_eq!(texts(&runs, |s| has(s, "$12") && !has(s, "$93")), ["two"]);
}

/// B25.
#[test]
fn a_box_inside_a_box_is_two_runs() {
    let inner = r#"<span class="b">one <span class="b">two</span> three</span>"#;
    let runs = runs_of(inner, BOX, "p");
    assert_eq!(texts(&runs, |s| has(s, "$93")), ["one two three", "two"]);
}

/// Q01's two `<kbd>`.
#[test]
fn two_boxes_side_by_side_stay_two() {
    let inner = r#"<span class="b">one</span><span class="b">two</span>"#;
    let runs = runs_of(inner, BOX, "p");
    assert_eq!(texts(&runs, |s| has(s, "$93")), ["one", "two"]);
}

/// G12: 8px is 3.6pt whatever the run's size, 0.15 of a 2em run's em.
#[test]
fn a_bordered_runs_padding_is_in_its_own_ems() {
    let css = ".b { border: 1px solid black; font-size: 2em; padding: 8px 8px 8px 0.5em }";
    let runs = runs_of(r#"<span class="b">one</span>"#, css, "p");
    let [(_, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    let em = |n: f64| (n, "$308".to_owned());
    assert_eq!(length_of(style, "$52"), em(0.15));
    assert_eq!(length_of(style, "$53"), em(0.5));
    assert_eq!(length_of(style, "$54"), em(0.15));
    assert_eq!(length_of(style, "$55"), em(0.15));
}

/// G02.
#[test]
fn a_bordered_runs_percentage_padding_stays_one() {
    let css = ".b { border: 1px solid black; padding-left: 5% }";
    let runs = runs_of(r#"<span class="b">one</span>"#, css, "p");
    let [(_, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(length_of(style, "$53"), (5.0, "$314".into()));
    assert!(!has(style, "$52"));
}

#[test]
fn padding_without_a_border_is_not_written() {
    let runs = runs_of(
        r#"<span class="b">one</span>"#,
        ".b { padding-left: 1em }",
        "p",
    );
    assert!(runs.is_empty(), "{runs:?}");
}

/// G08.
#[test]
fn a_bordered_runs_language_and_direction_are_on_the_same_run() {
    let inner = r#"<span class="b" dir="rtl" lang="fr">one</span>"#;
    let runs = runs_of(inner, BOX, "p");
    let [(_, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    for k in ["$93", "$682", "$674", "$10"] {
        assert!(has(style, k), "{k}");
    }
}

/// H01.
#[test]
fn a_bordered_run_in_a_heading() {
    let runs = runs_of(r#"<span class="b">one</span>"#, BOX, "h2");
    assert_eq!(texts(&runs, |s| has(s, "$93")), ["one"]);
}

/// Previewer gives a line under exactly a link's words a colour that shows nothing, as the
/// Kindle underlines links itself: J01, J07, N10 (the link's own), J10 (a web link), R01 (a
/// span inside the link), R02 (a span round it), R12 (deeper round it).
#[test]
fn a_line_under_exactly_a_links_words_is_not_drawn() {
    for inner in [
        r##"<a class="b" href="#z">one <b>two</b></a>"##,
        r#"<a class="b" href="http://example.com/">one</a>"#,
        r##"<a href="#z"><span class="b">one</span></a>"##,
        r##"<span class="b"><a href="#z">one</a></span>"##,
        r##"<span class="b"><b><a href="#z">one</a></b></span>"##,
    ] {
        let runs = runs_of(&format!(r#"{inner}<i id="z"/>"#), LINE, "p");
        assert!(texts(&runs, bordered).is_empty(), "{inner}: {runs:?}");
    }
}

/// S01-S03, S05, S09: only a padding below the words brings the line back.
#[test]
fn side_and_top_padding_dont_bring_a_links_line_back() {
    let css =
        format!("{LINE}\n.b {{ padding-top: 0.2em; padding-left: 0.2em; padding-right: 0.2em }}");
    let inner = r##"<a class="b" href="#z">one</a><i id="z"/>"##;
    let runs = runs_of(inner, &css, "p");
    assert!(texts(&runs, bordered).is_empty(), "{runs:?}");
}

/// As K01: the line round them is gone, not left as a run with the link alone and the box on
/// a second.
#[test]
fn a_hidden_line_leaves_the_link_and_its_box_one_run() {
    let css = format!("{LINE}\n.box {{ border: 1px solid black }}");
    let inner = r##"<span class="b"><a class="box" href="#z">one</a></span><i id="z"/>"##;
    let runs = runs_of(inner, &css, "p");
    let [(text, style)] = &runs[..] else {
        panic!("{runs:?}")
    };
    assert_eq!(text, "one");
    assert!(has(style, "$93") && !has(style, "$96"));
}

#[test]
fn a_direction_on_a_hidden_lines_run_stays() {
    let inner = r##"<a class="b" dir="rtl" href="#z">one</a><i id="z"/>"##;
    let runs = runs_of(inner, LINE, "p");
    assert_eq!(texts(&runs, |s| has(s, "$682")), ["one"]);
    assert!(texts(&runs, |s| has(s, "$96")).is_empty());
}

/// J04 (all sides), N01 (top and bottom), N03 (all but the bottom), N07, S04, S06 (a padding
/// below the words).
#[test]
fn a_links_other_borders_are_drawn() {
    for css in [
        BOX.to_owned(),
        format!("{LINE}\n.b {{ border-top: 1px solid black }}"),
        ".b { border: 1px solid black; border-bottom: none }".to_owned(),
        format!("{LINE}\n.b {{ padding-bottom: 1px }}"),
    ] {
        let inner = r##"<a class="b" href="#z">one</a><i id="z"/>"##;
        let runs = runs_of(inner, &css, "p");
        assert_eq!(texts(&runs, bordered), ["one"], "{css}");
    }
}

/// N11 (no href), N12 (a named anchor), R04 (a span opening a link), and one ending it.
#[test]
fn a_line_under_words_that_are_not_just_a_link_is_drawn() {
    for inner in [
        r#"<a class="b">one</a>"#,
        r#"<a class="b" id="n">one</a>"#,
        r##"<a href="#z"><span class="b">one</span> two</a><i id="z"/>"##,
        r##"<a href="#z">two <span class="b">one</span></a><i id="z"/>"##,
    ] {
        let runs = runs_of(inner, LINE, "p");
        assert_eq!(texts(&runs, bordered), ["one"], "{inner}");
    }
}

/// R03.
#[test]
fn a_line_under_a_link_and_more_is_drawn() {
    let inner = r##"<span class="b">two <a href="#z">one</a></span><i id="z"/>"##;
    let runs = runs_of(inner, LINE, "p");
    assert_eq!(texts(&runs, bordered), ["two one"]);
}

/// The KFX the port makes of "a INNER z" under `css`, or its error.
fn generated(
    inner: &str,
    css: &str,
) -> Result<deckle_kfxgen::generate::GenerateOutput, GenerateError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.epub");
    let page = format!(
        "<head><title>T</title><style>{css}</style></head><body>{FILLER}<p>a {inner} z</p></body>"
    );
    book_of_pages(&path, &[("a.xhtml", &page)], &[]);
    generate(&convert(&path, &ConvertOptions::default()).unwrap().model)
}

/// A border of 400 digits is an infinite width, which kfxgen cbdec7b raises on when it
/// serializes the run's style (`abs()` of a str, `serialize_vlsint`; run on these books' CSS):
/// a model error naming the runs, on every side or only the bottom. A link's underline of that
/// width is not written (`_is_link_underline`), so the book is, as kfxgen's is. A NaN width is
/// no side drawn (`> 0`), in both. A padding of 309 digits in ems at font-size 2em is 1e308
/// times 2, infinite, and kfxgen raises on it the same way; under a link's underline it is not
/// written either.
#[test]
fn a_bordered_run_of_an_infinite_width_is_a_model_error() {
    let big = format!("1{}", "0".repeat(400));
    let want = "chapters[0].blocks[1].spans: a run's border, (style, a finite width, colour)";
    for css in [
        format!(".b {{ border: {big}px solid black }}"),
        format!(".b {{ border-bottom: {big}px solid black }}"),
    ] {
        match generated(r#"<span class="b">one</span>"#, &css) {
            Err(GenerateError::Model(m)) => assert_eq!(m, want, "{css}"),
            r => panic!("{css}: {:?}", r.map(|_| ())),
        }
    }
    let underline = format!(".b {{ border-bottom: {big}px solid black }}");
    let inner = r##"<a class="b" href="#z">one</a><i id="z"/>"##;
    assert!(generated(inner, &underline).is_ok());
    let huge = format!("1{}em", "0".repeat(308));
    let padded = format!(".b {{ border: 1px solid black; font-size: 2em; padding-left: {huge} }}");
    let want = "chapters[0].blocks[1].spans: a run's padding, (side, a finite number)";
    match generated(r#"<span class="b">one</span>"#, &padded) {
        Err(GenerateError::Model(m)) => assert_eq!(m, want),
        r => panic!("{:?}", r.map(|_| ())),
    }
    let line = format!(".b {{ border-bottom: 1px solid; font-size: 2em; padding-left: {huge} }}");
    assert!(generated(inner, &line).is_ok());
}

/// A padding of 400 digits kfxgen reads as none (`_padding_em`'s `_number`), in em, px or %,
/// so it writes no padding; one of 300 digits it writes: px in the run's ems as
/// `Decimal("3.75e+298")`, a % as `Decimal("1e+300")`. kfxgen cbdec7b's values, run on these
/// pages' CSS.
#[test]
fn a_bordered_runs_huge_padding_is_written_as_kfxgen_writes_it() {
    let pads = ["$52", "$53", "$54", "$55"];
    for unit in ["em", "px", "%"] {
        let css = format!(
            ".b {{ border: 1px solid black; padding-left: 1{}{unit} }}",
            "0".repeat(400)
        );
        let runs = runs_of(r#"<span class="b">one</span>"#, &css, "p");
        let [(_, style)] = &runs[..] else {
            panic!("{unit}: {runs:?}")
        };
        assert!(has(style, "$93"), "{unit}");
        assert!(!pads.iter().any(|k| has(style, k)), "{unit}: {style:?}");
    }
    for (unit, want) in [("px", (375, 296, "$308")), ("%", (1, 300, "$314"))] {
        let css = format!(
            ".b {{ border: 1px solid black; padding-left: 1{}{unit} }}",
            "0".repeat(300)
        );
        let runs = runs_of(r#"<span class="b">one</span>"#, &css, "p");
        let [(_, style)] = &runs[..] else {
            panic!("{unit}: {runs:?}")
        };
        let m = style.get("$53").and_then(Value::as_struct).unwrap();
        let Some(Value::Decimal(d)) = m.get("$307") else {
            panic!("{unit}: no decimal")
        };
        let got_unit = m.get("$306").and_then(Value::as_sym).unwrap().as_str();
        assert_eq!((d.coefficient, d.exponent, got_unit), want, "{unit}");
        for k in ["$52", "$54", "$55"] {
            assert!(!has(style, k), "{unit}: {k}");
        }
    }
}
