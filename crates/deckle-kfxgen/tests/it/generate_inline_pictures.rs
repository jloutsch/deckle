// SPDX-License-Identifier: GPL-3.0-only
//! Pictures among a paragraph's words, linked pictures, and paragraphs cut after their
//! picture lines and at their empty lines, against kfxgen's KFX (phase 1 plan, Task 9c).
use deckle_kfxgen::generate::{GenerateError, generate};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::generate_inline::{entry, item};
use crate::generate_skeleton::matches_kfxgen;

/// kfxgen's `test_books/floats`: floats opening a paragraph and among its words, linked
/// floats, a picture among words.
#[test]
fn floats_matches_kfxgen() {
    matches_kfxgen("floats");
}

/// kfxgen's `test_books/floats_697`: floats in mid-sentence, left and right.
#[test]
fn floats_697_matches_kfxgen() {
    matches_kfxgen("floats_697");
}

/// What the real books don't reach: every size, given height and vertical-align, pictures
/// the book doesn't hold or can't measure, linked pictures alone and among words, floats of
/// each size, and paragraphs cut after picture lines and at empty lines.
#[test]
fn inline_pictures_matches_kfxgen() {
    matches_kfxgen("inline_pictures");
}

/// The KFX of `inline_pictures` with a picture among words in its second paragraph, sized
/// `size` and with the extras `extra`.
fn picture_kfx(size: &str, extra: &str) -> Result<Vec<u8>, GenerateError> {
    let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/inline_pictures")).unwrap();
    let chapter = item(entry(&mut model.args, "chapters"), 0);
    let block = item(entry(chapter, "blocks"), 1);
    *entry(block, "text") = PyValue::Str(format!(
        "Words \0IMG\x01OEBPS/q.png\x01q\x01{size}\x01\x01{extra}\0 end."
    ));
    generate(&model).map(|out| out.bytes)
}

fn with_picture(size: &str, extra: &str) -> Result<(), GenerateError> {
    picture_kfx(size, extra).map(drop)
}

/// A size or shift kfxgen can't write as a number (it raises) is a model error.
#[test]
fn a_size_past_a_float_is_a_model_error() {
    let digits = "9".repeat(400);
    for (size, extra) in [
        (format!("w={digits}px"), String::new()),
        (format!("h={digits}%"), String::new()),
        (String::new(), format!("va={digits}pt")),
    ] {
        match with_picture(&size, &extra) {
            Err(GenerateError::Model(m)) => assert!(m.contains("picture"), "{m}"),
            r => panic!("{size:.5} {extra:.5}: {r:?}"),
        }
    }
    assert!(with_picture("w=99px", "va=2pt").is_ok());
}

/// A size or shift in other digits is read as `float()` reads it: kfxgen 58b06a0 makes the
/// same bytes for `w=٣em`, `va=٣pt` and `h=٣em` as for their ASCII forms (31,932, 31,926 and
/// 31,919 bytes, run on this model at b4a3c25, whose 0.0001px text is no longer size 0), and
/// so does the port.
#[test]
fn a_size_in_other_digits_is_read_as_python_reads_it() {
    for (other, ascii, kfxgen_len) in [
        (("w=\u{663}em", ""), ("w=3em", ""), 31_932),
        (("", "va=\u{663}pt"), ("", "va=3pt"), 31_926),
        (("h=\u{663}em", ""), ("h=3em", ""), 31_919),
    ] {
        let got = picture_kfx(other.0, other.1).unwrap();
        assert_eq!(got.len(), kfxgen_len, "{other:?}");
        assert!(got == picture_kfx(ascii.0, ascii.1).unwrap(), "{other:?}");
    }
}

/// Runs carrying two links, over a picture and words, the smaller landing nowhere, on a
/// noteref, with an empty target: kfxgen 0bc705d takes the smaller (#759), whatever
/// `PYTHONHASHSEED` is. Under two links' runs kfxgen takes the first run's; `inline_pictures`
/// holds those.
#[test]
fn two_links_matches_kfxgen() {
    matches_kfxgen("two_links");
}

/// A run of `flags` over `[start, start + len)`, as the model holds it.
fn run(start: i64, len: i64, flags: &[PyValue]) -> PyValue {
    PyValue::Tuple(vec![
        PyValue::Int(start),
        PyValue::Int(len),
        PyValue::Set(flags.to_vec()),
    ])
}

/// A run's `(kind, (mag, unit))` margin flag (#781).
fn margin(kind: &str, mag: &str, unit: &str) -> PyValue {
    let s = |x: &str| PyValue::Str(x.to_owned());
    PyValue::Tuple(vec![s(kind), PyValue::Tuple(vec![s(mag), s(unit)])])
}

/// A run carrying a span's margins across a paragraph's cuts at its empty lines (#781): each
/// piece's part of the run takes both margins, but a piece after a cut loses a negative left
/// margin at its start. No recorded source reaches it (a span's margin goes on its first and
/// last parts, which a `<br/>` keeps apart), so the runs are set by hand on `span_margins`'
/// "Cuts" chapter. The digest is of what kfxgen 3641f3d's generator alone
/// (`tools/ref/kfxgen_hook/generate_from_model.py`'s `generate`, no Calibre) wrote from the
/// same model: 10,479 bytes.
#[test]
fn margins_on_a_run_across_cuts_match_kfxgen() {
    use sha2::{Digest, Sha256};
    let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/span_margins")).unwrap();
    let blocks = entry(item(entry(&mut model.args, "chapters"), 2), "blocks");
    let (ml, mr) = ("run-margin-left", "run-margin-right");
    // "cut first\n\nafter blank\n\ncut last": over three pieces, a positive left margin.
    *entry(item(blocks, 1), "spans") = PyValue::List(vec![run(
        4,
        23,
        &[margin(ml, "1", "$308"), margin(mr, "2", "$308")],
    )]);
    // "neg first\n\nneg piece rest": a negative one, and a right margin in px.
    *entry(item(blocks, 2), "spans") = PyValue::List(vec![run(
        4,
        16,
        &[
            margin(ml, "-1", "$308"),
            margin(mr, "20", "$319"),
            PyValue::Str("italic".to_owned()),
        ],
    )]);
    // In a list item, "li first\n\nli piece rest": px that are pt of five digits and of an
    // exponent (`f"{x:.4g}"`), a positive left margin kept on the piece after the cut.
    let li = item(entry(item(blocks, 3), "blocks"), 0);
    *entry(li, "spans") = PyValue::List(vec![run(
        0,
        23,
        &[margin(ml, "0.001", "$319"), margin(mr, "123456", "$319")],
    )]);
    let out = generate(&model).unwrap();
    let digest: String = Sha256::digest(&out.bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        (out.bytes.len(), digest.as_str()),
        (
            10479,
            "d7c855b69ca64ac4c91529945b964abbdb82aa7e0301a35aee249819a75c6395"
        )
    );
}

/// A zero left margin opening a piece after a cut is kept (#781): kfxgen strips only a
/// negative one, and `float("-0") >= 0`. The converter makes such a run from nested spans that
/// cancel, `<p>a<br/><br/><span style="margin-left: 2em"><span style="margin-left: -2em">z
/// </span></span> b</p>`. Here a "0" and a "-0" margin open the pieces after the first cut of
/// `span_margins`' "Cuts" chapter. The digest is of what kfxgen 3641f3d's generator alone wrote
/// from the same model: 10,093 bytes (9,825 with neither run).
#[test]
fn a_zero_margin_after_a_cut_is_kept_as_in_kfxgen() {
    use sha2::{Digest, Sha256};
    let mut model = load_model(&deckle_kfx::fixtures::kfxgen("models/span_margins")).unwrap();
    let blocks = entry(item(entry(&mut model.args, "chapters"), 2), "blocks");
    let ml = "run-margin-left";
    // "cut first\n\nafter blank\n\ncut last" and "neg first\n\nneg piece rest".
    *entry(item(blocks, 1), "spans") = PyValue::List(vec![run(11, 11, &[margin(ml, "0", "$308")])]);
    *entry(item(blocks, 2), "spans") = PyValue::List(vec![run(11, 9, &[margin(ml, "-0", "$308")])]);
    let out = generate(&model).unwrap();
    let digest: String = Sha256::digest(&out.bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        (out.bytes.len(), digest.as_str()),
        (
            10093,
            "066ff6f5fecf4223c792b124ca3aa9b34f593afb8055acbac559facbdc75dfa5"
        )
    );
}
