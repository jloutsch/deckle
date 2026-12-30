// SPDX-License-Identifier: GPL-3.0-only
//! Shorthands and font-size keywords (phase 2 plan Task 6): `css::normalize` against
//! `css_quirks`'s `shorthand.xhtml` (`cascade/css_quirks/rules/002.json`), the declarations
//! calibre 9.21's `StylizerRules.flatten_style` made of `shorthand.css`, and against
//! `flatten_style` of single declarations probed in calibre 9.21.

use std::collections::BTreeMap;
use std::time::Instant;

use deckle_kfx::epub_zip::EpubReader;
use deckle_kfx::fixtures;
use deckle_kfxgen::css::{
    DEFAULT_PROFILE, DEFAULTS, Decl, Decls, INHERITED, Origin, normalize, parse_sheet,
    parse_style_attr,
};
use serde_json::Value;

/// `decls` as `(name, value)` pairs, `!` before the name of an important one.
fn pairs(decls: &Decls) -> Vec<(String, String)> {
    decls
        .iter()
        .map(|(k, d)| {
            let k = if d.important {
                format!("!{k}")
            } else {
                k.clone()
            };
            (k, d.value.clone())
        })
        .collect()
}

fn norm(style: &str) -> Vec<(String, String)> {
    pairs(&normalize(parse_style_attr(style), &DEFAULT_PROFILE))
}

fn want(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Every rule of `shorthand.css`, normalized, against the dump, in order: the margin,
/// padding, border, list-style and font shorthands, the font-size keywords, the shorthands
/// Calibre leaves alone and the `-epub-` properties.
#[test]
fn shorthands_expand_as_calibre() {
    let path = fixtures::kfxgen("sources/css_quirks.epub");
    let mut zip = EpubReader::open(&path).unwrap();
    let css = zip.read_string("OEBPS/shorthand.css").unwrap();
    let mut sheet =
        parse_sheet(&css, Origin::Book, "OEBPS/shorthand.css", 0, &mut |_| None).unwrap();
    sheet.normalize(&DEFAULT_PROFILE);
    let dump: Value = serde_json::from_slice(
        &std::fs::read(fixtures::kfxgen("cascade/css_quirks/rules/002.json")).unwrap(),
    )
    .unwrap();
    // The dump's objects in written order: serde_json's Map sorts keys, so read the order
    // from the text of each rule.
    let text =
        std::fs::read_to_string(fixtures::kfxgen("cascade/css_quirks/rules/002.json")).unwrap();
    let mut wanted: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (rule, line) in dump["rules"]
        .as_array()
        .unwrap()
        .iter()
        .zip(text.lines().filter(|l| l.trim_start().starts_with("[1, ")))
    {
        let selector = rule[1].as_str().unwrap().to_owned();
        let decls = rule[2].as_object().unwrap();
        let important: Vec<&str> = rule[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let mut names: Vec<(usize, &String)> = decls
            .keys()
            .map(|k| (line.find(&format!("\"{k}\":")).unwrap(), k))
            .collect();
        names.sort();
        let ordered = names
            .into_iter()
            .map(|(_, k)| {
                let shown = if important.contains(&k.as_str()) {
                    format!("!{k}")
                } else {
                    k.clone()
                };
                (shown, decls[k].as_str().unwrap().to_owned())
            })
            .collect();
        wanted.insert(selector, ordered);
    }
    assert_eq!(wanted.len(), sheet.rules.len());
    let mut wrong = Vec::new();
    for rule in &sheet.rules {
        let got = pairs(&rule.decls);
        if Some(&got) != wanted.get(&rule.selector) {
            wrong.push(format!(
                "{}: got {got:?}, want {:?}",
                rule.selector,
                wanted.get(&rule.selector)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each shorthand calibre 9.21 expands (kgcss 1.5.0's `expand_shorthand`), and some it keeps
/// whole, against `StylizerRules.flatten_style` of the declaration in calibre 9.21: the value
/// as kgcss writes it (`value_to_css`), whether it is important, then what `flatten_style`
/// made of it (`!` before an important name). Probed with `calibre-debug`.
#[test]
fn shorthands_expand_as_kgcss_does() {
    let cases: &[(&str, &str, bool, &str)] = &[
        (
            "border",
            "1px solid red",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:red|border-right-width:1px|border-right-style:solid|border-right-color:red|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:red|border-left-width:1px|border-left-style:solid|border-left-color:red",
        ),
        (
            "border",
            "red 2px dotted",
            false,
            "border-top-width:2px|border-top-style:dotted|border-top-color:red|border-right-width:2px|border-right-style:dotted|border-right-color:red|border-bottom-width:2px|border-bottom-style:dotted|border-bottom-color:red|border-left-width:2px|border-left-style:dotted|border-left-color:red",
        ),
        (
            "border",
            "1PX SOLID RED",
            false,
            "border-top-width:1PX|border-top-style:SOLID|border-top-color:RED|border-right-width:1PX|border-right-style:SOLID|border-right-color:RED|border-bottom-width:1PX|border-bottom-style:SOLID|border-bottom-color:RED|border-left-width:1PX|border-left-style:SOLID|border-left-color:RED",
        ),
        (
            "border",
            "solid",
            false,
            "border-top-width:medium|border-top-style:solid|border-top-color:currentColor|border-right-width:medium|border-right-style:solid|border-right-color:currentColor|border-bottom-width:medium|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:medium|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border",
            "red",
            false,
            "border-top-width:medium|border-top-style:none|border-top-color:red|border-right-width:medium|border-right-style:none|border-right-color:red|border-bottom-width:medium|border-bottom-style:none|border-bottom-color:red|border-left-width:medium|border-left-style:none|border-left-color:red",
        ),
        (
            "border",
            "thin",
            false,
            "border-top-width:thin|border-top-style:none|border-top-color:currentColor|border-right-width:thin|border-right-style:none|border-right-color:currentColor|border-bottom-width:thin|border-bottom-style:none|border-bottom-color:currentColor|border-left-width:thin|border-left-style:none|border-left-color:currentColor",
        ),
        (
            "border",
            "5",
            false,
            "border-top-width:5|border-top-style:none|border-top-color:currentColor|border-right-width:5|border-right-style:none|border-right-color:currentColor|border-bottom-width:5|border-bottom-style:none|border-bottom-color:currentColor|border-left-width:5|border-left-style:none|border-left-color:currentColor",
        ),
        ("border", "-5", false, "border:-5"),
        (
            "border",
            "0",
            false,
            "border-top-width:0|border-top-style:none|border-top-color:currentColor|border-right-width:0|border-right-style:none|border-right-color:currentColor|border-bottom-width:0|border-bottom-style:none|border-bottom-color:currentColor|border-left-width:0|border-left-style:none|border-left-color:currentColor",
        ),
        ("border", "-1px solid", false, "border:-1px solid"),
        (
            "border",
            "1px solid red green",
            false,
            "border:1px solid red green",
        ),
        ("border", "1px 2px", false, "border:1px 2px"),
        ("border", "foo", false, "border:foo"),
        (
            "border",
            "inherit",
            false,
            "border-top-width:inherit|border-top-style:inherit|border-top-color:inherit|border-right-width:inherit|border-right-style:inherit|border-right-color:inherit|border-bottom-width:inherit|border-bottom-style:inherit|border-bottom-color:inherit|border-left-width:inherit|border-left-style:inherit|border-left-color:inherit",
        ),
        (
            "border",
            "INHERIT",
            false,
            "border-top-width:inherit|border-top-style:inherit|border-top-color:inherit|border-right-width:inherit|border-right-style:inherit|border-right-color:inherit|border-bottom-width:inherit|border-bottom-style:inherit|border-bottom-color:inherit|border-left-width:inherit|border-left-style:inherit|border-left-color:inherit",
        ),
        (
            "border",
            "initial",
            false,
            "border-top-width:initial|border-top-style:initial|border-top-color:initial|border-right-width:initial|border-right-style:initial|border-right-color:initial|border-bottom-width:initial|border-bottom-style:initial|border-bottom-color:initial|border-left-width:initial|border-left-style:initial|border-left-color:initial",
        ),
        ("border", "1px inherit", false, "border:1px inherit"),
        ("border", "var(--x)", false, "border:var(--x)"),
        (
            "border",
            "1px var(--x) red",
            false,
            "border:1px var(--x) red",
        ),
        (
            "border",
            "calc(1px + 2px) solid",
            false,
            "border-top-width:calc(1px + 2px)|border-top-style:solid|border-top-color:currentColor|border-right-width:calc(1px + 2px)|border-right-style:solid|border-right-color:currentColor|border-bottom-width:calc(1px + 2px)|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:calc(1px + 2px)|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border",
            "calc(var(--x)) solid",
            false,
            "border:calc(var(--x)) solid",
        ),
        (
            "border",
            "1px solid #abc",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:#abc|border-right-width:1px|border-right-style:solid|border-right-color:#abc|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:#abc|border-left-width:1px|border-left-style:solid|border-left-color:#abc",
        ),
        (
            "border",
            "1px solid #abcd",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:#abcd|border-right-width:1px|border-right-style:solid|border-right-color:#abcd|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:#abcd|border-left-width:1px|border-left-style:solid|border-left-color:#abcd",
        ),
        ("border", "1px solid #ab", false, "border:1px solid #ab"),
        (
            "border",
            "1px solid rgb(1, 2, 3)",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:rgb(1, 2, 3)|border-right-width:1px|border-right-style:solid|border-right-color:rgb(1, 2, 3)|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:rgb(1, 2, 3)|border-left-width:1px|border-left-style:solid|border-left-color:rgb(1, 2, 3)",
        ),
        (
            "border",
            "1px solid rgb(1 2 3 / 50%)",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:rgb(1 2 3 / 50%)|border-right-width:1px|border-right-style:solid|border-right-color:rgb(1 2 3 / 50%)|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:rgb(1 2 3 / 50%)|border-left-width:1px|border-left-style:solid|border-left-color:rgb(1 2 3 / 50%)",
        ),
        (
            "border",
            "1px solid canvastext",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:canvastext|border-right-width:1px|border-right-style:solid|border-right-color:canvastext|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:canvastext|border-left-width:1px|border-left-style:solid|border-left-color:canvastext",
        ),
        (
            "border",
            "1px solid currentColor",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:currentColor|border-right-width:1px|border-right-style:solid|border-right-color:currentColor|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:1px|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border",
            "1px solid transparent",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:transparent|border-right-width:1px|border-right-style:solid|border-right-color:transparent|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:transparent|border-left-width:1px|border-left-style:solid|border-left-color:transparent",
        ),
        (
            "border",
            "medium none",
            false,
            "border-top-width:medium|border-top-style:none|border-top-color:currentColor|border-right-width:medium|border-right-style:none|border-right-color:currentColor|border-bottom-width:medium|border-bottom-style:none|border-bottom-color:currentColor|border-left-width:medium|border-left-style:none|border-left-color:currentColor",
        ),
        (
            "border",
            "none",
            false,
            "border-top-width:medium|border-top-style:none|border-top-color:currentColor|border-right-width:medium|border-right-style:none|border-right-color:currentColor|border-bottom-width:medium|border-bottom-style:none|border-bottom-color:currentColor|border-left-width:medium|border-left-style:none|border-left-color:currentColor",
        ),
        (
            "border",
            "hidden 3em",
            false,
            "border-top-width:3em|border-top-style:hidden|border-top-color:currentColor|border-right-width:3em|border-right-style:hidden|border-right-color:currentColor|border-bottom-width:3em|border-bottom-style:hidden|border-bottom-color:currentColor|border-left-width:3em|border-left-style:hidden|border-left-color:currentColor",
        ),
        ("border", "1px, solid", false, "border:1px, solid"),
        ("border", "1px / solid", false, "border:1px / solid"),
        (
            "border",
            "1px solid red !x",
            false,
            "border:1px solid red !x",
        ),
        (
            "border",
            "1em double",
            false,
            "border-top-width:1em|border-top-style:double|border-top-color:currentColor|border-right-width:1em|border-right-style:double|border-right-color:currentColor|border-bottom-width:1em|border-bottom-style:double|border-bottom-color:currentColor|border-left-width:1em|border-left-style:double|border-left-color:currentColor",
        ),
        ("border", "1% solid", false, "border:1% solid"),
        ("border", "1deg solid", false, "border:1deg solid"),
        (
            "border",
            "thick groove ButtonFace",
            false,
            "border-top-width:thick|border-top-style:groove|border-top-color:ButtonFace|border-right-width:thick|border-right-style:groove|border-right-color:ButtonFace|border-bottom-width:thick|border-bottom-style:groove|border-bottom-color:ButtonFace|border-left-width:thick|border-left-style:groove|border-left-color:ButtonFace",
        ),
        (
            "border",
            "1px solid color-mix(in srgb, red, blue)",
            false,
            "border:1px solid color-mix(in srgb, red, blue)",
        ),
        (
            "border",
            "1px solid \\72 ed",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:\\72 ed|border-right-width:1px|border-right-style:solid|border-right-color:\\72 ed|border-bottom-width:1px|border-bottom-style:solid|border-bottom-color:\\72 ed|border-left-width:1px|border-left-style:solid|border-left-color:\\72 ed",
        ),
        (
            "border",
            "1q solid",
            false,
            "border-top-width:1q|border-top-style:solid|border-top-color:currentColor|border-right-width:1q|border-right-style:solid|border-right-color:currentColor|border-bottom-width:1q|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:1q|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border",
            "1vmax solid",
            false,
            "border-top-width:1vmax|border-top-style:solid|border-top-color:currentColor|border-right-width:1vmax|border-right-style:solid|border-right-color:currentColor|border-bottom-width:1vmax|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:1vmax|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border",
            "1cqw solid",
            false,
            "border-top-width:1cqw|border-top-style:solid|border-top-color:currentColor|border-right-width:1cqw|border-right-style:solid|border-right-color:currentColor|border-bottom-width:1cqw|border-bottom-style:solid|border-bottom-color:currentColor|border-left-width:1cqw|border-left-style:solid|border-left-color:currentColor",
        ),
        (
            "border-top",
            "1px solid red",
            false,
            "border-top-width:1px|border-top-style:solid|border-top-color:red",
        ),
        (
            "border-right",
            "2em dashed blue",
            false,
            "border-right-width:2em|border-right-style:dashed|border-right-color:blue",
        ),
        (
            "border-bottom",
            "thin",
            false,
            "border-bottom-width:thin|border-bottom-style:none|border-bottom-color:currentColor",
        ),
        (
            "border-left",
            "red 2px dotted",
            false,
            "border-left-width:2px|border-left-style:dotted|border-left-color:red",
        ),
        (
            "border-left",
            "2px/SOLID Red",
            false,
            "border-left:2px/SOLID Red",
        ),
        (
            "border-left",
            "2px SOLID Red, blue",
            false,
            "border-left:2px SOLID Red, blue",
        ),
        (
            "border-left",
            "2px SOLID Red",
            false,
            "border-left-width:2px|border-left-style:SOLID|border-left-color:Red",
        ),
        (
            "border-top",
            "red blue bogus 3PX",
            false,
            "border-top:red blue bogus 3PX",
        ),
        (
            "border-top",
            "inherit",
            false,
            "border-top-width:inherit|border-top-style:inherit|border-top-color:inherit",
        ),
        (
            "border-left",
            "0 none",
            false,
            "border-left-width:0|border-left-style:none|border-left-color:currentColor",
        ),
        ("border-top", "1px 1px", false, "border-top:1px 1px"),
        ("border-top", "solid solid", false, "border-top:solid solid"),
        (
            "border-color",
            "red",
            false,
            "border-top-color:red|border-right-color:red|border-bottom-color:red|border-left-color:red",
        ),
        (
            "border-color",
            "red blue",
            false,
            "border-top-color:red|border-right-color:blue|border-bottom-color:red|border-left-color:blue",
        ),
        (
            "border-color",
            "red blue green",
            false,
            "border-top-color:red|border-right-color:blue|border-bottom-color:green|border-left-color:blue",
        ),
        (
            "border-color",
            "red blue green yellow",
            false,
            "border-top-color:red|border-right-color:blue|border-bottom-color:green|border-left-color:yellow",
        ),
        (
            "border-color",
            "red blue green yellow black",
            false,
            "border-color:red blue green yellow black",
        ),
        (
            "border-color",
            "rgb(1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111%, 0, 0)",
            false,
            "border-color:rgb(1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111%, 0, 0)",
        ),
        (
            "border-color",
            "rgb(1111111111111111111111111111111111111111%, 0%, 0%)",
            false,
            "border-top-color:rgb(1111111111111111111111111111111111111111%, 0%, 0%)|border-right-color:rgb(1111111111111111111111111111111111111111%, 0%, 0%)|border-bottom-color:rgb(1111111111111111111111111111111111111111%, 0%, 0%)|border-left-color:rgb(1111111111111111111111111111111111111111%, 0%, 0%)",
        ),
        ("border-color", "foo", false, "border-color:foo"),
        ("border-color", "1px", false, "border-color:1px"),
        (
            "border-color",
            "inherit",
            false,
            "border-top-color:inherit|border-right-color:inherit|border-bottom-color:inherit|border-left-color:inherit",
        ),
        (
            "border-color",
            "activeborder",
            false,
            "border-top-color:activeborder|border-right-color:activeborder|border-bottom-color:activeborder|border-left-color:activeborder",
        ),
        (
            "border-style",
            "solid",
            false,
            "border-top-style:solid|border-right-style:solid|border-bottom-style:solid|border-left-style:solid",
        ),
        (
            "border-style",
            "solid dashed",
            false,
            "border-top-style:solid|border-right-style:dashed|border-bottom-style:solid|border-left-style:dashed",
        ),
        (
            "border-style",
            "solid dashed dotted",
            false,
            "border-top-style:solid|border-right-style:dashed|border-bottom-style:dotted|border-left-style:dashed",
        ),
        (
            "border-style",
            "SOLID none hidden double",
            false,
            "border-top-style:SOLID|border-right-style:none|border-bottom-style:hidden|border-left-style:double",
        ),
        ("border-style", "solid red", false, "border-style:solid red"),
        (
            "border-width",
            "1px",
            false,
            "border-top-width:1px|border-right-width:1px|border-bottom-width:1px|border-left-width:1px",
        ),
        (
            "border-width",
            "1px 2px 3px",
            false,
            "border-top-width:1px|border-right-width:2px|border-bottom-width:3px|border-left-width:2px",
        ),
        (
            "border-width",
            "thin medium thick 0",
            false,
            "border-top-width:thin|border-right-width:medium|border-bottom-width:thick|border-left-width:0",
        ),
        (
            "border-width",
            "5",
            false,
            "border-top-width:5|border-right-width:5|border-bottom-width:5|border-left-width:5",
        ),
        ("border-width", "-5", false, "border-width:-5"),
        ("border-width", "-1px", false, "border-width:-1px"),
        ("border-width", "1%", false, "border-width:1%"),
        (
            "border-width",
            "calc(1px)",
            false,
            "border-top-width:calc(1px)|border-right-width:calc(1px)|border-bottom-width:calc(1px)|border-left-width:calc(1px)",
        ),
        ("border-width", "calc(1%)", false, "border-width:calc(1%)"),
        (
            "margin",
            "1em",
            false,
            "margin-top:1em|margin-right:1em|margin-bottom:1em|margin-left:1em",
        ),
        (
            "margin",
            "1em 2em",
            false,
            "margin-top:1em|margin-right:2em|margin-bottom:1em|margin-left:2em",
        ),
        (
            "margin",
            "1em 2em 3em",
            false,
            "margin-top:1em|margin-right:2em|margin-bottom:3em|margin-left:2em",
        ),
        (
            "margin",
            "1em 2em 3em 4em",
            false,
            "margin-top:1em|margin-right:2em|margin-bottom:3em|margin-left:4em",
        ),
        (
            "margin",
            "1px 2px 3px 4px 5px",
            false,
            "margin:1px 2px 3px 4px 5px",
        ),
        ("margin", "1em, 2em", false, "margin:1em, 2em"),
        (
            "margin",
            "auto",
            false,
            "margin-top:auto|margin-right:auto|margin-bottom:auto|margin-left:auto",
        ),
        (
            "margin",
            "auto 0",
            false,
            "margin-top:auto|margin-right:0|margin-bottom:auto|margin-left:0",
        ),
        (
            "margin",
            "-1em",
            false,
            "margin-top:-1em|margin-right:-1em|margin-bottom:-1em|margin-left:-1em",
        ),
        (
            "margin",
            "5",
            false,
            "margin-top:5|margin-right:5|margin-bottom:5|margin-left:5",
        ),
        (
            "margin",
            "-5",
            false,
            "margin-top:-5|margin-right:-5|margin-bottom:-5|margin-left:-5",
        ),
        (
            "margin",
            "1%",
            false,
            "margin-top:1%|margin-right:1%|margin-bottom:1%|margin-left:1%",
        ),
        ("margin", "foo", false, "margin:foo"),
        ("margin", "1em foo", false, "margin:1em foo"),
        (
            "margin",
            "inherit",
            false,
            "margin-top:inherit|margin-right:inherit|margin-bottom:inherit|margin-left:inherit",
        ),
        (
            "margin",
            "1.2 0.3px",
            false,
            "margin-top:1.2|margin-right:0.3px|margin-bottom:1.2|margin-left:0.3px",
        ),
        (
            "margin",
            "calc(1px + 2%)",
            false,
            "margin-top:calc(1px + 2%)|margin-right:calc(1px + 2%)|margin-bottom:calc(1px + 2%)|margin-left:calc(1px + 2%)",
        ),
        ("margin", "calc(1deg)", false, "margin:calc(1deg)"),
        (
            "margin",
            "min(1px, 2em)",
            false,
            "margin-top:min(1px, 2em)|margin-right:min(1px, 2em)|margin-bottom:min(1px, 2em)|margin-left:min(1px, 2em)",
        ),
        (
            "margin",
            "max(1px, 2%)",
            false,
            "margin-top:max(1px, 2%)|margin-right:max(1px, 2%)|margin-bottom:max(1px, 2%)|margin-left:max(1px, 2%)",
        ),
        (
            "margin",
            "calc(pi * 1px)",
            false,
            "margin-top:calc(pi * 1px)|margin-right:calc(pi * 1px)|margin-bottom:calc(pi * 1px)|margin-left:calc(pi * 1px)",
        ),
        (
            "margin",
            "calc(1px * (2 + 3))",
            false,
            "margin-top:calc(1px * (2 + 3))|margin-right:calc(1px * (2 + 3))|margin-bottom:calc(1px * (2 + 3))|margin-left:calc(1px * (2 + 3))",
        ),
        ("margin", "calc(foo)", false, "margin:calc(foo)"),
        (
            "margin",
            "clamp(1px, 2em, 3rem)",
            false,
            "margin-top:clamp(1px, 2em, 3rem)|margin-right:clamp(1px, 2em, 3rem)|margin-bottom:clamp(1px, 2em, 3rem)|margin-left:clamp(1px, 2em, 3rem)",
        ),
        (
            "margin",
            "1PX",
            false,
            "margin-top:1PX|margin-right:1PX|margin-bottom:1PX|margin-left:1PX",
        ),
        (
            "margin",
            "0 auto",
            false,
            "margin-top:0|margin-right:auto|margin-bottom:0|margin-left:auto",
        ),
        (
            "margin",
            "1em auto",
            true,
            "!margin-top:1em|!margin-right:auto|!margin-bottom:1em|!margin-left:auto",
        ),
        (
            "padding",
            "1px",
            false,
            "padding-top:1px|padding-right:1px|padding-bottom:1px|padding-left:1px",
        ),
        ("padding", "-1px", false, "padding:-1px"),
        (
            "padding",
            "-5",
            false,
            "padding-top:-5|padding-right:-5|padding-bottom:-5|padding-left:-5",
        ),
        (
            "padding",
            "5",
            false,
            "padding-top:5|padding-right:5|padding-bottom:5|padding-left:5",
        ),
        (
            "padding",
            "1% 2%",
            false,
            "padding-top:1%|padding-right:2%|padding-bottom:1%|padding-left:2%",
        ),
        ("padding", "-1%", false, "padding:-1%"),
        ("padding", "auto", false, "padding:auto"),
        (
            "padding",
            "1px 2px 3px 4px 5px",
            false,
            "padding:1px 2px 3px 4px 5px",
        ),
        (
            "list-style",
            "square inside",
            false,
            "list-style-type:square|list-style-position:inside|list-style-image:none",
        ),
        (
            "list-style",
            "none",
            false,
            "list-style-type:none|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "none none",
            false,
            "list-style-type:none|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "none none none",
            false,
            "list-style:none none none",
        ),
        (
            "list-style",
            "square",
            false,
            "list-style-type:square|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "inside",
            false,
            "list-style-type:disc|list-style-position:inside|list-style-image:none",
        ),
        (
            "list-style",
            "url(a.png)",
            false,
            "list-style-type:disc|list-style-position:outside|list-style-image:url(a.png)",
        ),
        (
            "list-style",
            "url(a.png) none",
            false,
            "list-style-type:none|list-style-position:outside|list-style-image:url(a.png)",
        ),
        (
            "list-style",
            "none url(a.png)",
            false,
            "list-style-type:none|list-style-position:outside|list-style-image:url(a.png)",
        ),
        (
            "list-style",
            "none square",
            false,
            "list-style-type:square|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "square none",
            false,
            "list-style-type:square|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "inherit",
            false,
            "list-style-type:inherit|list-style-position:inherit|list-style-image:inherit",
        ),
        (
            "list-style",
            "disc outside none",
            false,
            "list-style-type:disc|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "thin",
            false,
            "list-style-type:thin|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "red",
            false,
            "list-style-type:red|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "\"x\"",
            false,
            "list-style-type:\"x\"|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "\"x\" inside",
            false,
            "list-style-type:\"x\"|list-style-position:inside|list-style-image:none",
        ),
        (
            "list-style",
            "symbols(cyclic \"*\")",
            false,
            "list-style-type:symbols(cyclic \"*\")|list-style-position:outside|list-style-image:none",
        ),
        (
            "list-style",
            "linear-gradient(red, blue)",
            false,
            "list-style-type:disc|list-style-position:outside|list-style-image:linear-gradient(red, blue)",
        ),
        ("list-style", "1px", false, "list-style:1px"),
        (
            "list-style",
            "inside inside",
            false,
            "list-style:inside inside",
        ),
        (
            "list-style",
            "square circle",
            false,
            "list-style:square circle",
        ),
        ("list-style", "a b c d", false, "list-style:a b c d"),
        (
            "list-style",
            "upper-roman inside url(a.png)",
            false,
            "list-style-type:upper-roman|list-style-position:inside|list-style-image:url(a.png)",
        ),
        ("list-style", "--foo", false, "list-style:--foo"),
        ("list-style", "default", false, "list-style:default"),
        (
            "list-style",
            "foo",
            false,
            "list-style-type:foo|list-style-position:outside|list-style-image:none",
        ),
        (
            "font",
            "12pt serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12pt|line-height:normal|font-family:serif",
        ),
        ("font", "12pt", false, "font:12pt"),
        (
            "font",
            "bold 12pt serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:bold|font-stretch:normal|font-size:12pt|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "italic bold 12pt/1.5 Georgia, serif",
            false,
            "font-style:italic|font-variant:normal|font-weight:bold|font-stretch:normal|font-size:12pt|line-height:1.5|font-family:Georgia, serif",
        ),
        (
            "font",
            "condensed 700 1em/2 \"My Font\", SansSerif, and-x",
            false,
            "font-style:normal|font-variant:normal|font-weight:700|font-stretch:condensed|font-size:1em|line-height:2|font-family:\"My Font\", sans-serif, and-x",
        ),
        (
            "font",
            "caption",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:1.0rem|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "CAPTION",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:1.0rem|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "inherit",
            false,
            "font-style:inherit|font-variant:inherit|font-weight:inherit|font-stretch:inherit|font-size:inherit|line-height:inherit|font-family:inherit",
        ),
        (
            "font",
            "bold x-large serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:bold|font-stretch:normal|font-size:1.4rem|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "normal 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "normal normal 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "normal normal normal normal 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "normal normal normal normal normal 12px serif",
            false,
            "font:normal normal normal normal normal 12px serif",
        ),
        (
            "font",
            "italic italic 12px serif",
            false,
            "font:italic italic 12px serif",
        ),
        (
            "font",
            "oblique 12px serif",
            false,
            "font-style:oblique|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "oblique 10deg 12px serif",
            false,
            "font-style:oblique 10deg|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "oblique 100deg 12px serif",
            false,
            "font:oblique 100deg 12px serif",
        ),
        (
            "font",
            "oblique -10deg 12px serif",
            false,
            "font-style:oblique -10deg|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "italic oblique 12px serif",
            false,
            "font:italic oblique 12px serif",
        ),
        (
            "font",
            "small-caps 12px serif",
            false,
            "font-style:normal|font-variant:small-caps|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "400 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:400|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "1000 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:1000|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        ("font", "1001 12px serif", false, "font:1001 12px serif"),
        ("font", "0 12px serif", false, "font:0 12px serif"),
        (
            "font",
            "12px/normal serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        ("font", "12px/ serif", false, "font:12px/ serif"),
        (
            "font",
            "12px/1 serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:1|font-family:serif",
        ),
        ("font", "12px/-1 serif", false, "font:12px/-1 serif"),
        (
            "font",
            "12px/1px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:1px|font-family:serif",
        ),
        (
            "font",
            "12px/1% serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:1%|font-family:serif",
        ),
        ("font", "-12px serif", false, "font:-12px serif"),
        (
            "font",
            "12% serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12%|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "xxx-large serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:xxx-large|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "math serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:math|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "MEDIUM SERIF",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:1.0rem|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "12px Times New Roman",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"Times New Roman\"",
        ),
        (
            "font",
            "12px \"Times New Roman\", serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"Times New Roman\", serif",
        ),
        ("font", "12px serif,", false, "font:12px serif,"),
        ("font", "12px, serif", false, "font:12px, serif"),
        ("font", "12px inherit", false, "font:12px inherit"),
        ("font", "12px default", false, "font:12px default"),
        ("font", "12px \"a\" \"b\"", false, "font:12px \"a\" \"b\""),
        ("font", "12px a \"b\"", false, "font:12px a \"b\""),
        ("font", "12px a/b", false, "font:12px a/b"),
        ("font", "12px 1a", false, "font:12px 1a"),
        (
            "font",
            "12px -a",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"-a\"",
        ),
        (
            "font",
            "12px \\31 a",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"1a\"",
        ),
        (
            "font",
            "12px Crème",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"Crème\"",
        ),
        ("font", "bold", false, "font:bold"),
        (
            "font",
            "12px serif",
            true,
            "!font-style:normal|!font-variant:normal|!font-weight:normal|!font-stretch:normal|!font-size:12px|!line-height:normal|!font-family:serif",
        ),
        (
            "font",
            "condensed 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:condensed|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "ultra-expanded italic 12px serif",
            false,
            "font-style:italic|font-variant:normal|font-weight:normal|font-stretch:ultra-expanded|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "left 12px serif",
            false,
            "font-style:left|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "bolder lighter 12px serif",
            false,
            "font:bolder lighter 12px serif",
        ),
        (
            "font",
            "calc(400) 12px serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:calc(400)|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "calc(12px) serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:calc(12px)|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "12px/calc(2) serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:calc(2)|font-family:serif",
        ),
        (
            "font",
            "12px/calc(1px + 1%) serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:calc(1px + 1%)|font-family:serif",
        ),
        (
            "font",
            "italic small-caps bold condensed 12px/2 serif",
            false,
            "font-style:italic|font-variant:small-caps|font-weight:bold|font-stretch:condensed|font-size:12px|line-height:2|font-family:serif",
        ),
        (
            "font",
            "italic small-caps bold condensed normal 12px/2 serif",
            false,
            "font:italic small-caps bold condensed normal 12px/2 serif",
        ),
        ("font", "12px var(--x)", false, "font:12px var(--x)"),
        (
            "font",
            "12px a b",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"a b\"",
        ),
        (
            "font",
            "12px \"a\\\"b\"",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"a\\\"b\"",
        ),
        (
            "font",
            "12px \"a\\\\b\"",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"a\\\\b\"",
        ),
        (
            "font",
            "12px \"1 2\"",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"1 2\"",
        ),
        (
            "font",
            "12px Serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:serif",
        ),
        (
            "font",
            "12px SANSSERIF",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:sans-serif",
        ),
        (
            "font",
            "12px a_b",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:a_b",
        ),
        (
            "font",
            "12px \"default\"",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:\"default\"",
        ),
        (
            "font",
            "12px fantasy, cursive, monospace, sans-serif",
            false,
            "font-style:normal|font-variant:normal|font-weight:normal|font-stretch:normal|font-size:12px|line-height:normal|font-family:fantasy, cursive, monospace, sans-serif",
        ),
        ("outline", "1px solid red", false, "outline:1px solid red"),
        ("background", "red", false, "background:red"),
        (
            "text-decoration",
            "underline",
            false,
            "text-decoration:underline",
        ),
        ("margin-left", "foo", false, "margin-left:foo"),
        ("border-radius", "1px 2px", false, "border-radius:1px 2px"),
        ("flex", "1 1 0", false, "flex:1 1 0"),
    ];
    let mut wrong = Vec::new();
    for &(name, value, important, flat) in cases {
        let got = pairs(&normalize(
            vec![(
                name.to_owned(),
                Decl {
                    value: value.to_owned(),
                    important,
                },
            )],
            &DEFAULT_PROFILE,
        ));
        let want: Vec<(String, String)> = flat
            .split('|')
            .map(|kv| {
                let (k, v) = kv.split_once(':').unwrap();
                (k.to_owned(), v.to_owned())
            })
            .collect();
        if got != want {
            wrong.push(format!(
                "{name}: {value:?}\n  got  {got:?}\n  want {want:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn font_size_large_is_1_1rem() {
    assert_eq!(norm("font-size: large"), want(&[("font-size", "1.1rem")]));
    assert_eq!(norm("font-size: small"), want(&[("font-size", "0.8rem")]));
    assert_eq!(norm("font-size: normal"), want(&[("font-size", "1.0rem")]));
    assert_eq!(
        norm("font-size: smallest"),
        want(&[("font-size", "0.4rem")])
    );
    assert_eq!(
        norm("font: bold x-large serif"),
        want(&[
            ("font-style", "normal"),
            ("font-variant", "normal"),
            ("font-weight", "bold"),
            ("font-stretch", "normal"),
            ("font-size", "1.4rem"),
            ("line-height", "normal"),
            ("font-family", "serif"),
        ])
    );
}

#[test]
fn font_size_upper_case_keyword_is_left_alone() {
    // Review Focus 5: Calibre's keyword test is case-sensitive, and an invalid value stays.
    assert_eq!(norm("font-size: LARGE"), want(&[("font-size", "LARGE")]));
    assert_eq!(norm("font-size: SMALL"), want(&[("font-size", "SMALL")]));
    assert_eq!(
        norm("margin-left: foo; height: 10 px"),
        want(&[("margin-left", "foo"), ("height", "10 px")])
    );
}

#[test]
fn background_is_not_expanded() {
    assert_eq!(
        norm("background: #eee url(pic.png) no-repeat"),
        want(&[("background", "#eee url(pic.png) no-repeat")])
    );
    assert_eq!(
        norm("text-decoration: underline overline; outline: 1px solid red"),
        want(&[
            ("text-decoration", "underline overline"),
            ("outline", "1px solid red"),
        ])
    );
}

#[test]
fn epub_prefix_is_copied() {
    // `-epub-writing-mode` becomes `-webkit-writing-mode` and `writing-mode`, after the
    // rest; `-epub-hyphens` is not one Calibre copies.
    assert_eq!(
        norm("-epub-hyphens: auto; -epub-writing-mode: vertical-rl"),
        want(&[
            ("-epub-hyphens", "auto"),
            ("-webkit-writing-mode", "vertical-rl"),
            ("writing-mode", "vertical-rl"),
        ])
    );
    // A copy does not replace a property already set.
    assert_eq!(
        norm("writing-mode: horizontal-tb; -epub-text-emphasis-style: dot"),
        want(&[
            ("writing-mode", "horizontal-tb"),
            ("-webkit-text-emphasis-style", "dot"),
            ("text-emphasis-style", "dot"),
        ])
    );
}

#[test]
fn important_marks_each_part_and_stays() {
    assert_eq!(
        norm("margin: 1em 2em !important"),
        want(&[
            ("!margin-top", "1em"),
            ("!margin-right", "2em"),
            ("!margin-bottom", "1em"),
            ("!margin-left", "2em"),
        ])
    );
    // A later plain margin-left replaces the value; Calibre's set of important names keeps
    // it (`style_map.important_properties` only grows).
    assert_eq!(
        norm("margin: 1em !important; margin-left: 2em"),
        want(&[
            ("!margin-top", "1em"),
            ("!margin-right", "1em"),
            ("!margin-bottom", "1em"),
            ("!margin-left", "2em"),
        ])
    );
}

#[test]
fn tables_match_calibre() {
    assert_eq!(DEFAULTS.len(), 101);
    assert!(DEFAULTS.contains(&("border-top-color", "currentColor")));
    assert!(DEFAULTS.contains(&("margin-left", "0")));
    assert!(DEFAULTS.contains(&("quotes", "'\u{201c}' '\u{201d}' '\u{2018}' '\u{2019}'")));
    assert_eq!(INHERITED.len(), 41);
    assert!(INHERITED.contains(&"text-indent"));
    assert_eq!(DEFAULT_PROFILE.fbase, 12.0);
    assert_eq!(DEFAULT_PROFILE.fnames[4], ("large", 13.5));
}

#[test]
fn a_shorthand_of_100_000_parts_is_linear() {
    let parts = vec!["1px"; 100_000].join(" ");
    let start = Instant::now();
    let got = normalize(
        vec![
            (
                "margin".to_owned(),
                Decl {
                    value: parts.clone(),
                    important: false,
                },
            ),
            (
                "border".to_owned(),
                Decl {
                    value: parts.clone(),
                    important: false,
                },
            ),
            (
                "font".to_owned(),
                Decl {
                    value: format!("{parts} serif"),
                    important: false,
                },
            ),
            (
                "list-style".to_owned(),
                Decl {
                    value: parts,
                    important: false,
                },
            ),
        ],
        &DEFAULT_PROFILE,
    );
    assert!(
        start.elapsed() < crate::support::COST_LIMIT,
        "{:?}",
        start.elapsed()
    );
    // kgcss reads no more than four sides, three border parts or three list-style parts, so
    // each is kept whole; the `font` has no family past its size.
    let names: Vec<&str> = got.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, ["margin", "border", "font", "list-style"]);
}

/// Calibre 9.21's `normalize_css` raises `ValueError` ("Exceeds the limit (4300 digits)") for an
/// `rgb()` channel of more than 4,300 digits in `border`, `border-<side>`, `border-color`,
/// `border-width` and `border-style`, and ebook-convert fails. The port keeps converting and
/// leaves the declaration as written: `DIVERGENCES.md`, "An rgb() channel over 4,300 digits in
/// a border shorthand".
#[test]
fn a_4301_digit_channel_in_a_border_shorthand_is_kept_not_refused() {
    let colour = format!("rgb({}, 0, 0)", "9".repeat(4301));
    for name in [
        "border",
        "border-top",
        "border-right",
        "border-bottom",
        "border-left",
        "border-color",
        "border-width",
        "border-style",
    ] {
        assert_eq!(
            norm(&format!("{name}: {colour}")),
            want(&[(name, &colour)]),
            "{name}"
        );
    }
    // Calibre keeps these without error, and so does the port.
    for name in [
        "color",
        "background-color",
        "background",
        "outline",
        "outline-color",
        "column-rule",
        "text-decoration-color",
        "border-top-color",
        "border-right-color",
        "border-bottom-color",
        "border-left-color",
    ] {
        assert_eq!(
            norm(&format!("{name}: {colour}")),
            want(&[(name, &colour)]),
            "{name}"
        );
    }
}
