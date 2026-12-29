// SPDX-License-Identifier: GPL-3.0-only
//! Stylesheets to rules (phase 2 plan Task 5): each spine file's stylesheets parsed as Calibre's
//! first-pass Stylizer holds them, against `cascade/<book>/rules/NNN.json` and
//! `cascade/ua_rules.json`, recorded inside a kfxgen run under calibre 9.21.0.
//!
//! Expected strings not read from a dump were read from kgcss 1.5.0 inside calibre 9.21.0
//! (`calibre-debug`), the parser Calibre runs. The 108 cases of `serialize_value_cases` were
//! run through calibre 9.21.0's `parse_style` on 2026-12-29: all give the answer they hold.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use deckle_kfx::epub_zip::{EpubReader, percent_decode};
use deckle_kfx::fixtures;
use deckle_kfxgen::book::LinkedSheets;
use deckle_kfxgen::css::{
    DEFAULT_PROFILE, Decl, Decls, Error, HTML_CSS, Origin, Sheet, media_ok, parse_sheet,
    parse_style_attr, serialize_value,
};
use deckle_kfxgen::dom;
use deckle_kfxgen::epub::read_package;
use deckle_limits::{MAX_STYLE_DECLS, MAX_STYLE_RULES};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};

use crate::support::{self, BOOKS};

/// A JSON object read in its written order (serde_json's `Map` sorts its keys).
#[derive(Debug, PartialEq)]
struct Ordered(Vec<(String, String)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ordered;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object of strings")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut out = Vec::new();
                while let Some(entry) = map.next_entry::<String, String>()? {
                    out.push(entry);
                }
                Ok(Ordered(out))
            }
        }
        d.deserialize_map(V)
    }
}

/// `[origin, selector, declarations, important, key]`.
type DumpRule = (u8, String, Ordered, Vec<String>, Vec<i64>);

#[derive(Deserialize)]
struct RulesDump {
    rules: Vec<DumpRule>,
    /// Not in `ua_rules.json`.
    #[serde(default)]
    font_face: Vec<Ordered>,
}

/// A rule as compared: origin, selector, declarations in order, sorted `!important` names.
#[derive(Debug, Clone, PartialEq)]
struct Flat {
    origin: u8,
    selector: String,
    decls: Vec<(String, String)>,
    important: Vec<String>,
}

fn flat(origin: Origin, selector: &str, decls: &Decls) -> Flat {
    let mut important: Vec<String> = decls
        .iter()
        .filter(|(_, d)| d.important)
        .map(|(n, _)| n.clone())
        .collect();
    important.sort();
    Flat {
        origin: match origin {
            Origin::UserAgent => 0,
            Origin::Book => 1,
        },
        selector: selector.to_owned(),
        decls: decls
            .iter()
            .map(|(n, d)| (n.clone(), d.value.clone()))
            .collect(),
        important,
    }
}

/// The dump's rules in source order: sorted by `key`'s last item, Calibre's rule index. The
/// selectors of one list share an index and come in specificity order, so within an index
/// they are sorted by text, on both sides.
fn dump_in_source_order(rules: &[DumpRule]) -> Vec<Flat> {
    let mut by_index: BTreeMap<i64, Vec<Flat>> = BTreeMap::new();
    for (origin, selector, decls, important, key) in rules {
        by_index
            .entry(*key.last().unwrap())
            .or_default()
            .push(Flat {
                origin: *origin,
                selector: selector.clone(),
                decls: decls.0.clone(),
                important: important.clone(),
            });
    }
    by_index
        .into_values()
        .flat_map(|mut group| {
            group.sort_by(|a, b| a.selector.cmp(&b.selector));
            group
        })
        .collect()
}

/// The port's rules of `sheets`, normalized as the dump's are (`flatten_style`, Task 6), in
/// the order of their index, which runs on across the sheets; each selector list's rules
/// sorted by text.
fn port_in_source_order(sheets: &mut [Sheet]) -> Vec<Flat> {
    let mut by_index: BTreeMap<u32, Vec<Flat>> = BTreeMap::new();
    for sheet in sheets {
        sheet.normalize(&DEFAULT_PROFILE);
        for r in &sheet.rules {
            by_index
                .entry(r.index)
                .or_default()
                .push(flat(r.origin, &r.selector, &r.decls));
        }
    }
    by_index
        .into_values()
        .flat_map(|mut group| {
            group.sort_by(|a, b| a.selector.cmp(&b.selector));
            group
        })
        .collect()
}

fn first_difference(got: &[Flat], want: &[Flat]) -> String {
    let i = got.iter().zip(want).take_while(|(g, w)| g == w).count();
    format!(
        "rule {i}: got {:?}, want {:?} ({} and {} rules)",
        got.get(i),
        want.get(i),
        got.len(),
        want.len()
    )
}

/// A spine file's stylesheets in Calibre's order (`book::file_sheets`, with the sheets the
/// book's files read before it in `linked`) and their `@font-face` rules.
fn spine_file_sheets(
    zip: &mut EpubReader,
    css_items: &std::collections::HashSet<String>,
    linked: &mut LinkedSheets,
    href: &str,
) -> (Vec<Sheet>, Vec<Decls>) {
    let bytes = zip
        .read_bytes(href)
        .or_else(|_| zip.read_bytes(&percent_decode(href)))
        .unwrap();
    let dom = dom::parse(&bytes).unwrap();
    let sheets = deckle_kfxgen::book::file_sheets(zip, css_items, linked, href, &dom).unwrap();
    let font_face = support::font_faces(&sheets);
    (sheets, font_face)
}

/// The `@page` declarations a file's sheets give, in the order `StylizerRules` updates its
/// `page_rule` with them (a later value of a name replaces it in place).
fn page_rule(sheets: &[Sheet]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, d) in sheets.iter().flat_map(|s| &s.page).flat_map(|p| &p.decls) {
        match out.iter_mut().find(|(n, _)| n == k) {
            Some(slot) => slot.1 = d.value.clone(),
            None => out.push((k.clone(), d.value.clone())),
        }
    }
    out
}

/// Which `@page` rules reach calibre 9.21's `page_rule`, probed through `OEBBook` and the
/// `Stylizer` on a one-file book: those at the top of a `<style>`, and those inside an `@media`
/// that applies in any sheet; `_parse_css` deletes those at the top of a linked sheet, and so of
/// an imported one, which it reads as linked before it is imported.
#[test]
fn page_rules_reach_the_stylizer_as_in_calibre() {
    let link = |h: &str| format!(r#"<link href="{h}" rel="stylesheet" type="text/css"/>"#);
    let style = |t: &str| format!(r#"<style type="text/css">{t}</style>"#);
    // A case's name, its sheets (path and text), the page's `<head>`, and calibre's `page_rule`.
    type Case<'a> = (
        &'a str,
        Vec<(&'a str, &'a str)>,
        String,
        &'a [(&'a str, &'a str)],
    );
    let cases: Vec<Case> = vec![
        (
            "linked nested",
            vec![("a.css", "@media screen { @page { margin-left: 2em } }")],
            link("a.css"),
            &[("margin-left", "2em")],
        ),
        (
            "linked imports nested",
            vec![
                ("a.css", "@import \"b.css\";"),
                ("b.css", "@media screen { @page { margin-right: 4em } }"),
            ],
            link("a.css"),
            &[("margin-right", "4em")],
        ),
        (
            "linked top",
            vec![("a.css", "@page { margin-top: 1em }")],
            link("a.css"),
            &[],
        ),
        (
            "linked nested print",
            vec![("a.css", "@media print { @page { margin-left: 2em } }")],
            link("a.css"),
            &[],
        ),
        (
            "linked nested two",
            vec![(
                "a.css",
                "@media screen { @media all { @page { margin-left: 3em } } }",
            )],
            link("a.css"),
            &[("margin-left", "3em")],
        ),
        (
            "linked imports top",
            vec![
                ("a.css", "@import \"b.css\";"),
                ("b.css", "@page { margin-right: 4em }"),
            ],
            link("a.css"),
            &[],
        ),
        (
            "linked imports top under media",
            vec![
                ("a.css", "@import \"b.css\" screen;"),
                ("b.css", "@page { margin-right: 4em }"),
            ],
            link("a.css"),
            &[],
        ),
        (
            "linked imports nested under print",
            vec![
                ("a.css", "@import \"b.css\" print;"),
                ("b.css", "@media screen { @page { margin-right: 4em } }"),
            ],
            link("a.css"),
            &[],
        ),
        (
            "linked imports nested under screen",
            vec![
                ("a.css", "@import \"b.css\" screen;"),
                ("b.css", "@media screen { @page { margin-right: 4em } }"),
            ],
            link("a.css"),
            &[("margin-right", "4em")],
        ),
        (
            "linked imports nested print in b",
            vec![
                ("a.css", "@import \"b.css\";"),
                ("b.css", "@media print { @page { margin-right: 4em } }"),
            ],
            link("a.css"),
            &[],
        ),
        (
            "style top",
            vec![],
            style("@page { margin-top: 1em }"),
            &[("margin-top", "1em")],
        ),
        (
            "style nested",
            vec![],
            style("@media screen { @page { margin-left: 2em } }"),
            &[("margin-left", "2em")],
        ),
        (
            "style imports top",
            vec![("b.css", "@page { margin-right: 4em }")],
            style("@import \"b.css\"; p{}"),
            &[],
        ),
        (
            "style imports nested",
            vec![("b.css", "@media screen { @page { margin-right: 4em } }")],
            style("@import \"b.css\"; p{}"),
            &[("margin-right", "4em")],
        ),
        (
            "linked top and nested order",
            vec![(
                "a.css",
                "@media screen { @page { margin-left: 2em } } @page { margin-left: 5em } \
                 @media screen { @page { margin-top: 1em } }",
            )],
            link("a.css"),
            &[("margin-left", "2em"), ("margin-top", "1em")],
        ),
        (
            "two linked",
            vec![
                ("a.css", "@media screen { @page { margin-left: 2em } }"),
                ("b.css", "@media screen { @page { margin-left: 6em } }"),
            ],
            format!("{}{}", link("a.css"), link("b.css")),
            &[("margin-left", "6em")],
        ),
    ];
    for (name, files, head, want) in cases {
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{head}</head><body><p>a</p></body></html>"#
        );
        let items: String = files
            .iter()
            .enumerate()
            .map(|(i, &(n, _))| format!(r#"<item id="s{i}" href="{n}" media-type="text/css"/>"#))
            .collect();
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="t" href="t.xhtml" media-type="application/xhtml+xml"/>{items}</manifest><spine><itemref idref="t"/></spine></package>"#
        );
        let container: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
        let mut entries: Vec<(&str, &[u8], u64)> = vec![
            ("mimetype", b"application/epub+zip", 0),
            ("META-INF/container.xml", container, 0),
            ("content.opf", opf.as_bytes(), 0),
            ("t.xhtml", page.as_bytes(), 0),
        ];
        entries.extend(files.iter().map(|&(n, t)| (n, t.as_bytes(), 0)));
        for e in &mut entries {
            e.2 = e.1.len() as u64;
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), fixtures::stored_zip(&entries)).unwrap();
        let mut zip = EpubReader::open(file.path()).unwrap();
        let css_items: std::collections::HashSet<String> =
            files.iter().map(|&(n, _)| n.to_owned()).collect();
        let (sheets, _) = spine_file_sheets(
            &mut zip,
            &css_items,
            &mut LinkedSheets::default(),
            "t.xhtml",
        );
        let want: Vec<(String, String)> = want
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        assert_eq!(page_rule(&sheets), want, "{name}");
    }
}

#[test]
fn book_rules_match_calibre_in_text_and_order() {
    let ua_dump: RulesDump =
        serde_json::from_slice(&std::fs::read(fixtures::kfxgen("cascade/ua_rules.json")).unwrap())
            .unwrap();
    let ua = parse_sheet(HTML_CSS, Origin::UserAgent, "", 0, &mut |_| None).unwrap();
    let ua_got = port_in_source_order(&mut [ua]);
    let ua_want = dump_in_source_order(&ua_dump.rules);
    assert_eq!(
        ua_got,
        ua_want,
        "html.css: {}",
        first_difference(&ua_got, &ua_want)
    );

    let mut matched = 0;
    let mut total = 0;
    let mut rules_compared = 0;
    let mut faces_compared = 0;
    let mut failed = Vec::new();
    for book in BOOKS {
        let dir = fixtures::kfxgen(&format!("cascade/{book}"));
        let files: BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(dir.join("files.json")).unwrap()).unwrap();
        let path = fixtures::kfxgen(&format!("sources/{book}.epub"));
        let mut zip = EpubReader::open(&path).unwrap();
        let pkg = read_package(&mut zip).unwrap();
        let css_items = deckle_kfxgen::book::stylesheets(&pkg);
        let mut linked = LinkedSheets::default();
        for (href, n) in &files {
            total += 1;
            let dump: RulesDump = serde_json::from_slice(
                &std::fs::read(dir.join(format!("rules/{n}.json"))).unwrap(),
            )
            .unwrap();
            let (mut sheets, font_face) =
                spine_file_sheets(&mut zip, &css_items, &mut linked, href);
            let got = port_in_source_order(&mut sheets);
            let want = dump_in_source_order(&dump.rules);
            let got_ff: Vec<Vec<(String, String)>> = font_face
                .iter()
                .map(|d| {
                    d.iter()
                        .map(|(k, v)| (k.clone(), v.value.clone()))
                        .collect()
                })
                .collect();
            let want_ff: Vec<Vec<(String, String)>> =
                dump.font_face.into_iter().map(|o| o.0).collect();
            rules_compared += want.len();
            faces_compared += want_ff.len();
            if got == want && got_ff == want_ff {
                matched += 1;
            } else if got != want {
                failed.push(format!("{book} {href}: {}", first_difference(&got, &want)));
            } else {
                failed.push(format!(
                    "{book} {href}: font faces {got_ff:?}, want {want_ff:?}"
                ));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{matched} of {total} files match; differences:\n{}",
        failed.join("\n")
    );
    // Every spine file of the 26 books, with their 712 rules under calibre 9.21 (573 under
    // 9.18: kgcss follows `@import` cycles and keeps `[title="X" i]` and `:nth-child(2 of .k)`)
    // and 3 font faces.
    assert_eq!((matched, total), (100, 100));
    assert_eq!((rules_compared, faces_compared), (712, 3));
}

/// `rules/001.json` of `css_quirks` (`sheet.xhtml`) without the shorthands Task 6 expands:
/// imports first, `@media` flattened, `mso-` dropped and `panose-1` kept, the values as
/// kgcss writes them, the selector list split, one `@font-face` of two.
#[test]
fn sheet_quirks_match_calibre() {
    let path = fixtures::kfxgen("sources/css_quirks.epub");
    let mut zip = EpubReader::open(&path).unwrap();
    let css: std::collections::HashSet<String> =
        ["sheet", "imported", "deep", "cycle_a", "cycle_b"]
            .iter()
            .map(|n| format!("OEBPS/{n}.css"))
            .collect();
    let (sheets, font_face) = spine_file_sheets(
        &mut zip,
        &css,
        &mut LinkedSheets::default(),
        "OEBPS/sheet.xhtml",
    );
    let got: Vec<(String, Vec<(String, String)>)> = sheets
        .iter()
        .flat_map(|s| &s.rules)
        .map(|r| {
            (
                r.selector.clone(),
                r.decls
                    .iter()
                    .map(|(k, d)| (k.clone(), d.value.clone()))
                    .collect(),
            )
        })
        .collect();
    let d = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    let want = vec![
        ("p.deep".to_owned(), d(&[("orphans", "11")])),
        ("p.imp".to_owned(), d(&[("orphans", "10")])),
        ("p.sc".to_owned(), d(&[("orphans", "3")])),
        ("p.kf".to_owned(), d(&[("orphans", "4")])),
        ("p.or".to_owned(), d(&[("orphans", "6")])),
        ("p.au".to_owned(), d(&[("orphans", "7")])),
        (
            "p.mso".to_owned(),
            d(&[("panose-1", "2 2 6 3"), ("color", "red")]),
        ),
        (
            "p.v1".to_owned(),
            d(&[
                ("margin-left", "0.5em"),
                ("margin-right", "0"),
                ("color", "RED"),
                ("text-align", "Center"),
            ]),
        ),
        (
            "p.v2".to_owned(),
            d(&[
                ("font-family", "\"Times New Roman\", serif"),
                ("width", "10PX"),
                ("height", "1EM"),
                ("widows", "2"),
            ]),
        ),
        ("p.v3".to_owned(), d(&[("color", ""), ("orphans", "8")])),
        (
            "p.v4".to_owned(),
            d(&[("margin-left", "foo"), ("height", "10 px")]),
        ),
        (
            "p.v5".to_owned(),
            d(&[
                ("margin-top", "-0.25EM"),
                ("text-indent", "+1.5em"),
                ("line-height", "1.2"),
            ]),
        ),
        (
            "p.v6".to_owned(),
            d(&[
                ("color", "#ABC"),
                ("background-color", "rgb(10, 20, 30)"),
                ("quotes", "\"\u{201c}\" \"\u{201d}\""),
            ]),
        ),
        ("p.v7".to_owned(), d(&[("margin-left", "2em")])),
        ("h4".to_owned(), d(&[("orphans", "9")])),
        ("h5.x".to_owned(), d(&[("orphans", "9")])),
        ("p.st".to_owned(), d(&[("orphans", "12")])),
    ];
    // cycle_a.css imports cycle_b.css and back: followed 138 sheets, the deepest first.
    let cycle = (0..69).flat_map(|_| {
        [
            ("p.cb".to_owned(), d(&[("orphans", "14")])),
            ("p.ca".to_owned(), d(&[("orphans", "13")])),
        ]
    });
    let want: Vec<_> = want.into_iter().chain(cycle).collect();
    assert_eq!(got, want);
    // `h4, h5.x` is one rule: its two selectors share an index.
    let rules: Vec<_> = sheets.iter().flat_map(|s| &s.rules).collect();
    assert_eq!(rules[14].index, rules[15].index);
    assert_ne!(rules[13].index, rules[14].index);
    let ff: Vec<Vec<(String, String)>> = font_face
        .iter()
        .map(|d| {
            d.iter()
                .map(|(k, v)| (k.clone(), v.value.clone()))
                .collect()
        })
        .collect();
    assert_eq!(
        ff,
        vec![d(&[("font-family", "\"Two\""), ("font-weight", "bold")])]
    );
    // The `<style>` element's `@page` is kept for the caller; sheet.css's is dropped.
    assert_eq!(sheets[1].page.len(), 1);
}

#[test]
fn serialize_value_cases() {
    let cases = [
        (".5em", "0.5em"),
        ("0pt", "0"),
        ("0.0EM", "0"),
        ("-.25EM", "-0.25EM"),
        ("+1.50em", "+1.5em"),
        ("1.20", "1.2"),
        ("10PX", "10PX"),
        ("100.0%", "100%"),
        ("0%", "0%"),
        ("0rem", "0"),
        ("-0.0%", "0%"),
        ("007px", "7px"),
        ("1.0000001", "1.0000001"),
        ("0.1234567891234", "0.1234567891234"),
        ("99999.9999999", "99999.9999999"),
        ("12345678901234567890", "12345678901234567890"),
        ("1E3px", "1000px"),
        ("1e999", "1e999"),
        ("RED", "RED"),
        ("Center", "Center"),
        ("#ABC", "#ABC"),
        ("#aabbcc", "#abc"),
        ("#AaBbCc", "#AaBbCc"),
        ("rgb(10,20,30)", "rgb(10, 20, 30)"),
        ("RGB( 10 , 20 , 30 )", "rgb(10, 20, 30)"),
        ("'Times New Roman', serif", "\"Times New Roman\", serif"),
        ("Arial ,Helvetica", "Arial, Helvetica"),
        ("\"\\201C\" '\\201D'", "\"\u{201c}\" \"\u{201d}\""),
        ("'a\"b'", "\"a\\\"b\""),
        ("\"a\\\"b\"", "\"a\\\"b\""),
        ("'\\''", "\"'\""),
        ("\"\\A\"", "\"\\a \""),
        ("url(pic.png)", "url(pic.png)"),
        ("url( \"pic.png\" )", "url(pic.png)"),
        ("url('a b.png')", "url(\"a b.png\")"),
        (
            "url(data:image/png;base64,iVBOR=)",
            "url(data:image/png;base64,iVBOR=)",
        ),
        ("URL(a.png)", "url(a.png)"),
        ("12px / 30px Georgia", "12px / 30px Georgia"),
        ("1em  2em", "1em 2em"),
        ("url(x.png)no-repeat", "url(x.png)no-repeat"),
        ("#fff#000", "#fff#000"),
        ("a /* c */ b", "a /* c */ b"),
        ("\\41 bc", "\\41 bc"),
        ("a\\:b", "a\\:b"),
        ("CALC( 100%  -  2em )", "calc(100% - 2em)"),
        ("calc(1px*2)", "calc(1px*2)"),
        // `calc()`: `+` and `-` need white space on both sides; numbers and `var()` only.
        ("CALC( 1px + 2px )", "calc(1px + 2px)"),
        ("calc(1px - -2px)", "calc(1px - -2px)"),
        ("calc(-2px + 1px)", "calc(-2px + 1px)"),
        ("calc(1px + +2px)", "calc(1px + +2px)"),
        ("calc(1px*-2)", "calc(1px*-2)"),
        ("calc(1px *2)", "calc(1px *2)"),
        ("calc(1px\t+\t2px)", "calc(1px + 2px)"),
        ("calc(VAR(x) + 1px)", "calc(var(x) + 1px)"),
        ("calc( -1px )", "calc(-1px)"),
        ("calc(0px + .5em)", "calc(0px + 0.5em)"),
        // A string's line continuations are dropped after its escapes are resolved: `\\a`
        // (a backslash, then an escaped line feed) is nothing, `\` and a line feed then `31`
        // is `31`.
        ("\"a\\\nb\"", "\"ab\""),
        ("'a\\\nb'", "\"ab\""),
        ("\"a\\\r\nb\"", "\"ab\""),
        ("\"a\\\u{c}b\"", "\"ab\""),
        ("\"a\\\\\\\nb\"", "\"a\\\\b\""),
        ("\"\\\\a\"", "\"\\\\a\""),
        ("\"\\\n31\"", "\"31\""),
        // `url(` and more than one item: a function kgcss writes as it is.
        ("url('a''b')", "url(\"a\"\"b\")"),
        ("URL('a' b)", "url(\"a\" b)"),
        ("url('a', 'b')", "url(\"a\", \"b\")"),
        ("url('a'1px)", "url(\"a\"1px)"),
        ("F(a)", "f(a)"),
        ("counter(a,upper-roman)", "counter(a, upper-roman)"),
        ("alpha(opacity=50)", "alpha(opacity=50)"),
        ("U+0025-00FF", "U+0025-00FF"),
        ("10 px", "10 px"),
        ("foo", "foo"),
        // Dropped: empty. The rest kgcss writes back as it reads them.
        ("", ""),
        ("   ", ""),
        ("50.%", "50.%"),
        ("#", "#"),
        ("#abcd", "#abcd"),
        ("@foo", "@foo"),
        ("[a]", "[a]"),
        ("a + b", "a + b"),
        ("a,", "a,"),
        ("--x", "--x"),
        ("var(--x)", "var(--x)"),
        ("f(a=b)", "f(a=b)"),
        ("rgb(a, b, c)", "rgb(a, b, c)"),
        ("'unterminated", "\"unterminated\""),
        ("url(a'b)", "url(a'b)"),
        ("calc(1px+2px)", "calc(1px+2px)"),
        ("calc(1px -2px)", "calc(1px -2px)"),
        ("calc(1px +2px)", "calc(1px +2px)"),
        ("calc(1px+ 2px)", "calc(1px+ 2px)"),
        ("calc(50% -1px)", "calc(50% -1px)"),
        ("calc(1px 2px)", "calc(1px 2px)"),
        ("calc(1px +)", "calc(1px +)"),
        ("calc(+ 1px)", "calc(+ 1px)"),
        ("calc(1px * * 2)", "calc(1px * * 2)"),
        ("calc((1px + 2px) * 2)", "calc((1px + 2px) * 2)"),
        ("calc(1px + calc(2px))", "calc(1px + calc(2px))"),
        ("calc(a + b)", "calc(a + b)"),
        ("calc(\"a\" + 1px)", "calc(\"a\" + 1px)"),
        ("calc(foo(x) + 1px)", "calc(foo(x) + 1px)"),
        ("calc(var(x)+1px)", "calc(var(x)+1px)"),
        ("calc(1px, 2px)", "calc(1px, 2px)"),
        ("calc()", "calc()"),
        ("url('a' + 'b')", "url(\"a\" + \"b\")"),
        ("url('a'/'b')", "url(\"a\"/\"b\")"),
        ("url(\"a\" , )", "url(\"a\",)"),
    ];
    let mut wrong = Vec::new();
    for (input, want) in cases {
        let got = serialize_value(input);
        if got != want {
            wrong.push(format!("{input:?}: got {got:?}, want {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Numbers and units as kgcss 1.5.0 writes them (`value_to_css`), probed in calibre 9.21: unit
/// letters keep their case; a zero length loses its unit at the top of a value only; a number
/// that runs into its neighbours (`1.2.3px`) is kept as written; white space is kept as one
/// space where the text has it.
#[test]
fn numbers_and_units_as_kgcss_writes_them() {
    // Each unit as `1U`, `0U`, `0u`, `-.5U`, `1.50Uu` (first letter upper case), `f(0U)` and
    // `1U 0U`, against what kgcss writes.
    let units: &[(&str, [&str; 7])] = &[
        (
            "px",
            ["1PX", "0", "0", "-0.5PX", "1.5Px", "f(0PX)", "1PX 0"],
        ),
        (
            "em",
            ["1EM", "0", "0", "-0.5EM", "1.5Em", "f(0EM)", "1EM 0"],
        ),
        (
            "rem",
            ["1REM", "0", "0", "-0.5REM", "1.5Rem", "f(0REM)", "1REM 0"],
        ),
        (
            "ex",
            ["1EX", "0", "0", "-0.5EX", "1.5Ex", "f(0EX)", "1EX 0"],
        ),
        (
            "rex",
            ["1REX", "0", "0", "-0.5REX", "1.5Rex", "f(0REX)", "1REX 0"],
        ),
        (
            "ch",
            ["1CH", "0", "0", "-0.5CH", "1.5Ch", "f(0CH)", "1CH 0"],
        ),
        (
            "rch",
            ["1RCH", "0", "0", "-0.5RCH", "1.5Rch", "f(0RCH)", "1RCH 0"],
        ),
        (
            "cap",
            ["1CAP", "0", "0", "-0.5CAP", "1.5Cap", "f(0CAP)", "1CAP 0"],
        ),
        (
            "rcap",
            [
                "1RCAP", "0", "0", "-0.5RCAP", "1.5Rcap", "f(0RCAP)", "1RCAP 0",
            ],
        ),
        (
            "ic",
            ["1IC", "0", "0", "-0.5IC", "1.5Ic", "f(0IC)", "1IC 0"],
        ),
        (
            "ric",
            ["1RIC", "0", "0", "-0.5RIC", "1.5Ric", "f(0RIC)", "1RIC 0"],
        ),
        (
            "lh",
            ["1LH", "0", "0", "-0.5LH", "1.5Lh", "f(0LH)", "1LH 0"],
        ),
        (
            "rlh",
            ["1RLH", "0", "0", "-0.5RLH", "1.5Rlh", "f(0RLH)", "1RLH 0"],
        ),
        (
            "pt",
            ["1PT", "0", "0", "-0.5PT", "1.5Pt", "f(0PT)", "1PT 0"],
        ),
        (
            "pc",
            ["1PC", "0", "0", "-0.5PC", "1.5Pc", "f(0PC)", "1PC 0"],
        ),
        (
            "in",
            ["1IN", "0", "0", "-0.5IN", "1.5In", "f(0IN)", "1IN 0"],
        ),
        (
            "cm",
            ["1CM", "0", "0", "-0.5CM", "1.5Cm", "f(0CM)", "1CM 0"],
        ),
        (
            "mm",
            ["1MM", "0", "0", "-0.5MM", "1.5Mm", "f(0MM)", "1MM 0"],
        ),
        ("q", ["1Q", "0", "0", "-0.5Q", "1.5Q", "f(0Q)", "1Q 0"]),
        (
            "vw",
            ["1VW", "0", "0", "-0.5VW", "1.5Vw", "f(0VW)", "1VW 0"],
        ),
        (
            "vh",
            ["1VH", "0", "0", "-0.5VH", "1.5Vh", "f(0VH)", "1VH 0"],
        ),
        (
            "vi",
            ["1VI", "0", "0", "-0.5VI", "1.5Vi", "f(0VI)", "1VI 0"],
        ),
        (
            "vb",
            ["1VB", "0", "0", "-0.5VB", "1.5Vb", "f(0VB)", "1VB 0"],
        ),
        (
            "vmin",
            [
                "1VMIN", "0", "0", "-0.5VMIN", "1.5Vmin", "f(0VMIN)", "1VMIN 0",
            ],
        ),
        (
            "vmax",
            [
                "1VMAX", "0", "0", "-0.5VMAX", "1.5Vmax", "f(0VMAX)", "1VMAX 0",
            ],
        ),
        (
            "svw",
            ["1SVW", "0", "0", "-0.5SVW", "1.5Svw", "f(0SVW)", "1SVW 0"],
        ),
        (
            "svh",
            ["1SVH", "0", "0", "-0.5SVH", "1.5Svh", "f(0SVH)", "1SVH 0"],
        ),
        (
            "lvw",
            ["1LVW", "0", "0", "-0.5LVW", "1.5Lvw", "f(0LVW)", "1LVW 0"],
        ),
        (
            "lvh",
            ["1LVH", "0", "0", "-0.5LVH", "1.5Lvh", "f(0LVH)", "1LVH 0"],
        ),
        (
            "dvw",
            ["1DVW", "0", "0", "-0.5DVW", "1.5Dvw", "f(0DVW)", "1DVW 0"],
        ),
        (
            "dvh",
            ["1DVH", "0", "0", "-0.5DVH", "1.5Dvh", "f(0DVH)", "1DVH 0"],
        ),
        (
            "cqw",
            [
                "1CQW",
                "0CQW",
                "0cqw",
                "-0.5CQW",
                "1.5Cqw",
                "f(0CQW)",
                "1CQW 0CQW",
            ],
        ),
        (
            "cqh",
            [
                "1CQH",
                "0CQH",
                "0cqh",
                "-0.5CQH",
                "1.5Cqh",
                "f(0CQH)",
                "1CQH 0CQH",
            ],
        ),
        (
            "cqi",
            [
                "1CQI",
                "0CQI",
                "0cqi",
                "-0.5CQI",
                "1.5Cqi",
                "f(0CQI)",
                "1CQI 0CQI",
            ],
        ),
        (
            "cqb",
            [
                "1CQB",
                "0CQB",
                "0cqb",
                "-0.5CQB",
                "1.5Cqb",
                "f(0CQB)",
                "1CQB 0CQB",
            ],
        ),
        (
            "cqmin",
            [
                "1CQMIN",
                "0CQMIN",
                "0cqmin",
                "-0.5CQMIN",
                "1.5Cqmin",
                "f(0CQMIN)",
                "1CQMIN 0CQMIN",
            ],
        ),
        (
            "cqmax",
            [
                "1CQMAX",
                "0CQMAX",
                "0cqmax",
                "-0.5CQMAX",
                "1.5Cqmax",
                "f(0CQMAX)",
                "1CQMAX 0CQMAX",
            ],
        ),
        (
            "svi",
            [
                "1SVI",
                "0SVI",
                "0svi",
                "-0.5SVI",
                "1.5Svi",
                "f(0SVI)",
                "1SVI 0SVI",
            ],
        ),
        (
            "svb",
            [
                "1SVB",
                "0SVB",
                "0svb",
                "-0.5SVB",
                "1.5Svb",
                "f(0SVB)",
                "1SVB 0SVB",
            ],
        ),
        (
            "svmin",
            [
                "1SVMIN",
                "0SVMIN",
                "0svmin",
                "-0.5SVMIN",
                "1.5Svmin",
                "f(0SVMIN)",
                "1SVMIN 0SVMIN",
            ],
        ),
        (
            "svmax",
            [
                "1SVMAX",
                "0SVMAX",
                "0svmax",
                "-0.5SVMAX",
                "1.5Svmax",
                "f(0SVMAX)",
                "1SVMAX 0SVMAX",
            ],
        ),
        (
            "lvi",
            [
                "1LVI",
                "0LVI",
                "0lvi",
                "-0.5LVI",
                "1.5Lvi",
                "f(0LVI)",
                "1LVI 0LVI",
            ],
        ),
        (
            "lvb",
            [
                "1LVB",
                "0LVB",
                "0lvb",
                "-0.5LVB",
                "1.5Lvb",
                "f(0LVB)",
                "1LVB 0LVB",
            ],
        ),
        (
            "lvmin",
            [
                "1LVMIN",
                "0LVMIN",
                "0lvmin",
                "-0.5LVMIN",
                "1.5Lvmin",
                "f(0LVMIN)",
                "1LVMIN 0LVMIN",
            ],
        ),
        (
            "lvmax",
            [
                "1LVMAX",
                "0LVMAX",
                "0lvmax",
                "-0.5LVMAX",
                "1.5Lvmax",
                "f(0LVMAX)",
                "1LVMAX 0LVMAX",
            ],
        ),
        (
            "dvi",
            [
                "1DVI",
                "0DVI",
                "0dvi",
                "-0.5DVI",
                "1.5Dvi",
                "f(0DVI)",
                "1DVI 0DVI",
            ],
        ),
        (
            "dvb",
            [
                "1DVB",
                "0DVB",
                "0dvb",
                "-0.5DVB",
                "1.5Dvb",
                "f(0DVB)",
                "1DVB 0DVB",
            ],
        ),
        (
            "dvmin",
            [
                "1DVMIN",
                "0DVMIN",
                "0dvmin",
                "-0.5DVMIN",
                "1.5Dvmin",
                "f(0DVMIN)",
                "1DVMIN 0DVMIN",
            ],
        ),
        (
            "dvmax",
            [
                "1DVMAX",
                "0DVMAX",
                "0dvmax",
                "-0.5DVMAX",
                "1.5Dvmax",
                "f(0DVMAX)",
                "1DVMAX 0DVMAX",
            ],
        ),
        (
            "deg",
            [
                "1DEG",
                "0DEG",
                "0deg",
                "-0.5DEG",
                "1.5Deg",
                "f(0DEG)",
                "1DEG 0DEG",
            ],
        ),
        (
            "grad",
            [
                "1GRAD",
                "0GRAD",
                "0grad",
                "-0.5GRAD",
                "1.5Grad",
                "f(0GRAD)",
                "1GRAD 0GRAD",
            ],
        ),
        (
            "rad",
            [
                "1RAD",
                "0RAD",
                "0rad",
                "-0.5RAD",
                "1.5Rad",
                "f(0RAD)",
                "1RAD 0RAD",
            ],
        ),
        (
            "turn",
            [
                "1TURN",
                "0TURN",
                "0turn",
                "-0.5TURN",
                "1.5Turn",
                "f(0TURN)",
                "1TURN 0TURN",
            ],
        ),
        ("s", ["1S", "0S", "0s", "-0.5S", "1.5S", "f(0S)", "1S 0S"]),
        (
            "ms",
            ["1MS", "0MS", "0ms", "-0.5MS", "1.5Ms", "f(0MS)", "1MS 0MS"],
        ),
        (
            "hz",
            ["1HZ", "0HZ", "0hz", "-0.5HZ", "1.5Hz", "f(0HZ)", "1HZ 0HZ"],
        ),
        (
            "khz",
            [
                "1KHZ",
                "0KHZ",
                "0khz",
                "-0.5KHZ",
                "1.5Khz",
                "f(0KHZ)",
                "1KHZ 0KHZ",
            ],
        ),
        (
            "dpi",
            [
                "1DPI",
                "0DPI",
                "0dpi",
                "-0.5DPI",
                "1.5Dpi",
                "f(0DPI)",
                "1DPI 0DPI",
            ],
        ),
        (
            "dpcm",
            [
                "1DPCM",
                "0DPCM",
                "0dpcm",
                "-0.5DPCM",
                "1.5Dpcm",
                "f(0DPCM)",
                "1DPCM 0DPCM",
            ],
        ),
        (
            "dppx",
            [
                "1DPPX",
                "0DPPX",
                "0dppx",
                "-0.5DPPX",
                "1.5Dppx",
                "f(0DPPX)",
                "1DPPX 0DPPX",
            ],
        ),
        ("x", ["1X", "0X", "0x", "-0.5X", "1.5X", "f(0X)", "1X 0X"]),
        (
            "fr",
            ["1FR", "0FR", "0fr", "-0.5FR", "1.5Fr", "f(0FR)", "1FR 0FR"],
        ),
        (
            "foo",
            [
                "1FOO",
                "0FOO",
                "0foo",
                "-0.5FOO",
                "1.5Foo",
                "f(0FOO)",
                "1FOO 0FOO",
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for &(u, want) in units {
        let upper = u.to_uppercase();
        let mixed = format!("{}{}", u[..1].to_uppercase(), &u[1..]);
        let inputs = [
            format!("1{upper}"),
            format!("0{upper}"),
            format!("0{u}"),
            format!("-.5{upper}"),
            format!("1.50{mixed}"),
            format!("f(0{upper})"),
            format!("1{upper} 0{upper}"),
        ];
        for (input, want) in inputs.iter().zip(want) {
            let got = serialize_value(input);
            if got != want {
                wrong.push(format!("{input:?}: got {got:?}, want {want:?}"));
            }
        }
    }
    let cases: &[(&str, &str)] = &[
        ("0%", "0%"),
        ("-0%", "0%"),
        (".5%", "0.5%"),
        ("1.0%", "1%"),
        ("f(0%)", "f(0%)"),
        ("1e2%", "100%"),
        ("+.5%", "+0.5%"),
        ("1e-5%", "1e-5%"),
        ("0e0px", "0"),
        ("1e3e4", "1e3e4"),
        ("1.5e", "1.5e"),
        ("1e+3PX", "1000PX"),
        ("1E-3EM", "0.001EM"),
        ("007PX", "7PX"),
        ("-007", "-7"),
        ("+007", "+7"),
        ("-0.0PX", "0"),
        ("1e16", "1e16"),
        ("1e15", "1000000000000000"),
        ("1.5e16px", "1.5e16px"),
        ("0.0001px", "0.0001px"),
        ("0.00009px", "0.00009px"),
        ("123.456E2PX", "12345.6PX"),
        ("-.25EM", "-0.25EM"),
        ("-.5", "-0.5"),
        ("-0", "0"),
        ("-0px", "0"),
        ("-1.2.3px", "-1.2.3px"),
        ("-10px", "-10px"),
        (".5", "0.5"),
        (".5.5em", ".5.5em"),
        (".5em", "0.5em"),
        ("\"a\" \"b\"", "\"a\" \"b\""),
        ("\"a\"\"b\"", "\"a\"\"b\""),
        ("#AABBCC", "#ABC"),
        ("#aabbcd", "#aabbcd"),
        ("#ABC", "#ABC"),
        ("+.5", "+0.5"),
        ("+0", "0"),
        ("+0px", "0"),
        ("+1.5", "+1.5"),
        ("+1.50em", "+1.5em"),
        ("+10px", "+10px"),
        ("0.0000001px", "0.0000001px"),
        ("0.000001px", "0.000001px"),
        ("0.0px", "0"),
        ("0.1px", "0.1px"),
        ("0.30000000000000004px", "0.30000000000000004px"),
        ("0%", "0%"),
        ("00px", "0"),
        ("0CH", "0"),
        ("0CM", "0"),
        ("0DEG", "0DEG"),
        ("0EM", "0"),
        ("0EX", "0"),
        ("0FOO", "0FOO"),
        ("0IN", "0"),
        ("0MM", "0"),
        ("0PC", "0"),
        ("0PT", "0"),
        ("0PX", "0"),
        ("0px 0em", "0 0"),
        ("0Q", "0"),
        ("0REM", "0"),
        ("0S", "0S"),
        ("0VH", "0"),
        ("0VMIN", "0"),
        ("0VW", "0"),
        ("1 , 2", "1, 2"),
        ("1 ,2", "1, 2"),
        ("1,2", "1, 2"),
        ("1.0000001px", "1.0000001px"),
        ("1.2.3", "1.2.3"),
        ("1.2.3.4em", "1.2.3.4em"),
        ("1.2.3px", "1.2.3px"),
        ("1.2.3px 4PX", "1.2.3px 4PX"),
        ("1.20", "1.2"),
        ("1.20.30px", "1.20.30px"),
        ("1.23456789px", "1.23456789px"),
        ("1.5e2", "150"),
        ("1\\70x", "1\\70x"),
        ("10 px", "10 px"),
        ("100000000000000000000", "100000000000000000000"),
        ("10px", "10px"),
        ("123456789012345678901px", "123456789012345678901px"),
        ("12345678901234567px", "12345678901234567px"),
        ("1CH", "1CH"),
        ("1CM", "1CM"),
        ("1DEG", "1DEG"),
        ("1DPI", "1DPI"),
        ("1e-3px", "0.001px"),
        ("1e-7px", "1e-7px"),
        ("1e+3px", "1000px"),
        ("1e20px", "1e20px"),
        ("1e3", "1000"),
        ("1e3px", "1000px"),
        ("1E3PX", "1000PX"),
        ("1Em", "1Em"),
        ("1EX", "1EX"),
        ("1FOO", "1FOO"),
        ("1HZ", "1HZ"),
        ("1IN", "1IN"),
        ("1MM", "1MM"),
        ("1MS", "1MS"),
        ("1p\\x", "1p\\x"),
        ("1PC", "1PC"),
        ("1PT", "1PT"),
        ("1pX", "1pX"),
        ("1Px", "1Px"),
        ("1PX", "1PX"),
        ("1px\t2px", "1px 2px"),
        ("1px   2px", "1px 2px"),
        ("1px/2px", "1px/2px"),
        ("1px+2px", "1px+2px"),
        ("1Q", "1Q"),
        ("1REM", "1REM"),
        ("1S", "1S"),
        ("1VH", "1VH"),
        ("1VMAX", "1VMAX"),
        ("1VMIN", "1VMIN"),
        ("1VW", "1VW"),
        ("1x", "1x"),
        ("2e1em", "20em"),
        ("3.14159265358979323846px", "3.141592653589793px"),
        ("a / b", "a / b"),
        ("a/b", "a/b"),
        ("alpha(opacity=50)", "alpha(opacity=50)"),
        ("calc( 1px + 2px )", "calc(1px + 2px)"),
        ("calc(0px + 1px)", "calc(0px + 1px)"),
        ("f(0px)", "f(0px)"),
        ("Foo", "Foo"),
        ("red/*c*/", "red"),
        ("rgb( 10 , 20 , 30 )", "rgb(10, 20, 30)"),
        ("rgb(0%, 0%, 0%)", "rgb(0%, 0%, 0%)"),
        ("RGB(10,20,30)", "rgb(10, 20, 30)"),
        ("url( a.png )", "url(a.png)"),
        ("url(\"a b.png\")", "url(\"a b.png\")"),
    ];
    for &(input, want) in cases {
        let got = serialize_value(input);
        if got != want {
            wrong.push(format!("{input:?}: got {got:?}, want {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn declarations_as_kgcss_lists_them() {
    let decls = |s: &str| -> Vec<(String, String, bool)> {
        parse_style_attr(s)
            .into_iter()
            .map(|(k, d)| (k, d.value, d.important))
            .collect()
    };
    let t = |k: &str, v: &str, i: bool| (k.to_owned(), v.to_owned(), i);
    // Probed in calibre 9.21 (`parse_style`, `Style.MS_PAT`, `flatten_style`). A name is listed
    // where it was last declared; the last !important value wins, else the last value.
    assert_eq!(
        decls("margin-left: .5em; COLOR: red; margin-left: 3em"),
        vec![t("color", "red", false), t("margin-left", "3em", false)]
    );
    assert_eq!(
        decls("color: red !important; color: blue; width: 1px ! IMPORTANT"),
        vec![t("color", "red", true), t("width", "1px", true)]
    );
    // `mso-` declarations go, and a name that is not an identifier (`*zoom`); a custom
    // property stays, its name and value as written.
    assert_eq!(
        decls("mso-foo: 1; --x: 1; *zoom: 1; _height: 1px"),
        vec![t("--x", "1", false), t("_height", "1px", false)]
    );
    assert_eq!(
        decls("--X: A  B ; --x: 1"),
        vec![t("--X", "A  B", false), t("--x", "1", false)]
    );
    // `MS_PAT` is matched on the name kgcss keeps, in lower case.
    assert_eq!(
        decls(
            "MSO-foo: 1; Mso-x: 2; panose-1: 3; text-underline-style: x; tab-interval: 1; \
             TEXT-UNDERLINE: y; mso-foo: 1 !important"
        ),
        vec![]
    );
    // Only a final `!important` is a priority; anything else after a `!` stays in the value.
    for (junk, value, important) in [
        ("!foo", "red !foo", false),
        ("!important!important", "red !important", true),
        ("!important !important", "red !important", true),
        ("!", "red !", false),
        ("!1", "red !1", false),
        ("!important x", "red !important x", false),
        ("!foo !important", "red !foo", true),
        ("!(x)", "red !(x)", false),
    ] {
        assert_eq!(
            decls(&format!("color:red {junk}")),
            vec![t("color", value, important)],
            "{junk}"
        );
    }
    // A `}` outside brackets ends the attribute.
    assert_eq!(
        decls("color: red; } width: 1px"),
        vec![t("color", "red", false)]
    );
    assert_eq!(
        decls("color:red ! important"),
        vec![t("color", "red", true)]
    );
    // An empty value is kept, as kgcss 1.5.0 keeps it (probed in calibre 9.21).
    for (style, want) in [
        ("color: ", vec![t("color", "", false)]),
        ("color: ;", vec![t("color", "", false)]),
        ("color:;", vec![t("color", "", false)]),
        ("color:", vec![t("color", "", false)]),
        ("color: /**/ ;", vec![t("color", "", false)]),
        ("color: !important", vec![t("color", "", true)]),
        ("color:!important", vec![t("color", "", true)]),
        ("color: red; color: ;", vec![t("color", "", false)]),
        ("color: ; color: red", vec![t("color", "red", false)]),
        (
            "color: red !important; color: ;",
            vec![t("color", "red", true)],
        ),
        (
            "margin: ; padding: !important",
            vec![t("margin", "", false), t("padding", "", true)],
        ),
        (
            "font-family: ; width:",
            vec![t("font-family", "", false), t("width", "", false)],
        ),
    ] {
        assert_eq!(decls(style), want, "{style}");
    }
    // Any value kgcss reads is kept, so the last width wins.
    assert_eq!(
        decls("width:CALC( 1px + 2px ); width:calc(1px+2px)"),
        vec![t("width", "calc(1px+2px)", false)]
    );
}

/// A rule's selectors as kgcss 1.5.0 keeps and writes them, probed in calibre 9.21 (the Task 1e-1
/// report): each selector of a list its own rule, one kgcss cannot read kept as its source text.
#[test]
fn selectors_as_kgcss_writes_them() {
    let cases: &[(&str, &[&str])] = &[
        ("h3+p, h3>p,h3~p", &["h3 + p", "h3 > p", "h3 ~ p"]),
        // White space and comments start no selector; inside a later one, kgcss keeps them.
        ("/**/", &[]),
        ("/**/ /**/", &[]),
        ("/**/, p", &["", "p"]),
        ("p, /**/", &["p", "/**/"]),
        ("p ,/**/ ,li", &["p", "/**/", "li"]),
        (" /* a */ p", &["p"]),
        // A comment in An+B is kept, as kgcss keeps it.
        (
            "p:nth-child(/**/ odd /**/)",
            &["p:nth-child(/**/ odd /**/)"],
        ),
        ("p:nth-child(2n/**/ + 1)", &["p:nth-child(2n/**/ + 1)"]),
        ("a  >  b", &["a > b"]),
        ("a\tb", &["a b"]),
        ("[ a = b ]", &["[a=b]"]),
        ("[a='b']", &["[a=\"b\"]"]),
        ("[|a]", &["[|a]"]),
        ("[*|a]", &["[*|a]"]),
        ("P#X.y:HOVER::BEFORE", &["P#X.y:HOVER::BEFORE"]),
        ("::first-letter", &["::first-letter"]),
        (":is(p ,li)", &[":is(p, li)"]),
        (":not( p )", &[":not(p)"]),
        (":has(>em)", &[":has(> em)"]),
        (":has(a+b)", &[":has(a + b)"]),
        (":NTH-CHILD(odd)", &[":nth-child(odd)"]),
        (":nth-child(  2n  +  1  )", &[":nth-child(2n + 1)"]),
        (":nth-child(2N+1)", &[":nth-child(2N+1)"]),
        (":lang('fr')", &[":lang(\"fr\")"]),
        (".\\31 x", &[".\\31 x"]),
        (".a\\.b", &[".a\\.b"]),
        ("*|*", &["*|*"]),
        ("|p", &["|p"]),
        ("::before p", &["::before p"]),
        ("p, [title=\"X\" i]", &["p", "[title=\"X\" i]"]),
        ("[title=\"X\"   i]", &["[title=\"X\" i]"]),
        ("[title=\"X\"\ti]", &["[title=\"X\" i]"]),
        ("[title=\"X\"\n  i]", &["[title=\"X\" i]"]),
        ("[title=\"X\"i]", &["[title=\"X\"i]"]),
        ("[title = \"X\"i ]", &["[title=\"X\"i]"]),
        ("[ title = \"X\" i ]", &["[title=\"X\" i]"]),
        ("[title=X i]", &["[title=X i]"]),
        ("[title=\"X\" I]", &["[title=\"X\" I]"]),
        ("[title=\"X\" S]", &["[title=\"X\" S]"]),
        ("[title|=\"X\" i]", &["[title|=\"X\" i]"]),
        ("[title~=X s]", &["[title~=X s]"]),
        ("[*|title=\"X\" i]", &["[*|title=\"X\" i]"]),
        ("[title='a\"b' i]", &["[title=\"a\\\"b\" i]"]),
        ("[title=\"X\" \\49]", &["[title=\"X\" \\49]"]),
        ("li:nth-child(2 of .k)", &["li:nth-child(2 of .k)"]),
        (":nth-child(2   of   .k)", &[":nth-child(2 of .k)"]),
        (":nth-child( 2 of .k )", &[":nth-child(2 of .k)"]),
        (":nth-child(2 of\t.k)", &[":nth-child(2 of .k)"]),
        (":nth-child(2n + 1 of .k)", &[":nth-child(2n + 1 of .k)"]),
        (":nth-child(2n+1 of .k,.j)", &[":nth-child(2n+1 of .k, .j)"]),
        (
            ":nth-child(2n+1 of .k ,  .j)",
            &[":nth-child(2n+1 of .k, .j)"],
        ),
        (":nth-child(2 of .k>li)", &[":nth-child(2 of .k > li)"]),
        (":NTH-CHILD(2 of .k)", &[":nth-child(2 of .k)"]),
        (":nth-child(2 OF .k)", &[":nth-child(2 OF .k)"]),
        (
            ":nth-child(2 of :not( .a , .b ))",
            &[":nth-child(2 of :not(.a, .b))"],
        ),
        (":nth-child(-2n+3 of .k)", &[":nth-child(-2n+3 of .k)"]),
        (":nth-child(ODD of .k)", &[":nth-child(ODD of .k)"]),
        (":nth-child(2N+1 of .k)", &[":nth-child(2N+1 of .k)"]),
        (":nth-last-child(2 of .k)", &[":nth-last-child(2 of .k)"]),
        (":lang(fr, de)", &[":lang(fr, de)"]),
        ("[a=1]", &["[a=1]"]),
        ("ns|p", &["ns|p"]),
        ("[ns|a]", &["[ns|a]"]),
        ("p::before:hover", &["p::before:hover"]),
        ("> p", &["> p"]),
        ("p >", &["p >"]),
        ("p > > a", &["p > > a"]),
        ("a,", &["a", ""]),
        (",a", &["", "a"]),
        (":foo()", &[":foo()"]),
        (":not()", &[":not()"]),
        ("p:matches(.a)", &["p:matches(.a)"]),
        ("p:any(.a)", &["p:any(.a)"]),
        ("p:-moz-any(.a)", &["p:-moz-any(.a)"]),
        ("p:-webkit-any(.a)", &["p:-webkit-any(.a)"]),
        ("p:any(a, b)", &["p:any(a, b)"]),
        ("p:MATCHES( a  b )", &["p:matches(a b)"]),
        ("p:-webkit-any(a)", &["p:-webkit-any(a)"]),
        (".\\31 x .a", &[".\\31 x .a"]),
        ("#\\31 x", &["#\\31 x"]),
        ("p.\\31 x", &["p.\\31 x"]),
    ];
    let mut wrong = Vec::new();
    for (selector, want) in cases {
        let sheet = parse_sheet(
            &format!("{selector} {{ a: 1 }}"),
            Origin::Book,
            "",
            0,
            &mut |_| None,
        )
        .unwrap();
        let got: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
        if got != *want {
            wrong.push(format!("{selector:?}: got {got:?}, want {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // A declared namespace prefix is kept.
    let sheet = parse_sheet(
        "@namespace epub \"http://www.idpf.org/2007/ops\";\n[epub|type~=footnote] { a: 1 }",
        Origin::Book,
        "",
        0,
        &mut |_| None,
    )
    .unwrap();
    assert_eq!(sheet.rules[0].selector, "[epub|type~=footnote]");
}

/// Which media queries Calibre applies CSS under: calibre 9.21's `media_ok`, with kgcss 1.5.0's
/// `media_matches`, probed in calibre 9.21. The media type is read in any case; a feature
/// other than sizes, colour and resolution is true; `not` turns a known answer round; a
/// condition kgcss cannot read is unknown, and an unknown or malformed query does not match.
#[test]
fn media_queries() {
    let cases = [
        ("", true),
        (" ", true),
        ("screen", true),
        ("SCREEN", true),
        ("Screen", true),
        ("all", true),
        ("ALL", true),
        ("print", false),
        ("screen, print", true),
        ("print, screen", true),
        ("only screen", true),
        ("ONLY screen", true),
        ("not screen", false),
        ("NOT screen", false),
        ("not print", true),
        ("only", false),
        ("not", false),
        ("and", false),
        ("or", false),
        ("layer", false),
        ("not not", false),
        ("not only screen", false),
        ("only not screen", false),
        ("screen and", false),
        ("screen and color", false),
        ("screen and (color)", false),
        ("screen AND (orientation: portrait)", true),
        ("screen and (orientation:)", false),
        ("(color)", false),
        ("(min-width: 10px)", false),
        ("(MIN-WIDTH: 10px)", false),
        ("(orientation)", true),
        ("(orientation: portrait)", true),
        ("(ORIENTATION)", true),
        ("screen and (min-width: 600px)", false),
        ("amzn-kf8", true),
        ("AMZN-KF8", true),
        ("amzn-mobi", false),
        ("AMZN-MOBI", false),
        ("garbage!!", false),
        ("screen garbage", false),
        ("screen,", true),
        (",screen", true),
        ("screen,,print", true),
        (",", false),
        ("(", false),
        ("screen and (", false),
        ("all and (color", false),
        ("[", false),
        ("f(", false),
        ("\"", false),
        ("screen /*", true),
        ("screen and (min-aspect-ratio: 16/9)", false),
        ("not all and (monochrome)", true),
        ("not (color)", true),
        ("(not (color))", true),
        ("screen and not (color)", true),
        ("screen and not (orientation)", false),
        ("not (orientation)", false),
        ("(orientation) or (color)", true),
        ("(color) or (orientation)", true),
        ("(color) and (orientation)", false),
        ("(orientation) and (hover)", true),
        ("(orientation) and (color) or (hover)", false),
        ("screen and (orientation) or (hover)", false),
        ("screen and ((orientation) or (hover))", true),
        ("(foo bar)", false),
        ("not (foo bar)", false),
        ("(orientation) and (foo bar)", false),
        ("(color) and (foo bar)", false),
        ("(orientation) or (foo bar)", true),
        ("(color) or (foo bar)", false),
        ("f(x)", false),
        ("screen and f(x)", false),
        ("not f(x)", false),
        ("screen and [x]", false),
        ("screen and (orientation) and", false),
        ("(width < 10px)", false),
        ("(10px < width)", false),
        ("(10px < width < 20px)", false),
        ("(10px < width > 20px)", false),
        ("(10px <= orientation <= 20px)", true),
        ("(10px < = orientation)", false),
        ("(10px <= orientation)", true),
        ("(orientation: 1/2)", true),
        ("(orientation: -1/2)", false),
        ("(orientation: 1 / 2)", true),
        ("(orientation: 1px/2)", false),
        ("(orientation: 50%)", false),
        ("(orientation: \"x\")", false),
        ("(orientation: #fff)", false),
        ("(orientation: calc(1px)", true),
        ("(orientation: calc(1px))", true),
        ("(orientation: a b)", false),
        ("(orientation = 1)", true),
        ("(1 = orientation)", true),
        ("(a = b)", true),
        ("(1 = 2)", false),
        ("(<)", false),
        ("(orientation <)", false),
        ("(< orientation)", false),
        ("(orientation < 1 <)", false),
        ("(orientation:)", false),
        ("((orientation))", true),
        ("(((orientation)))", true),
        ("((color))", false),
        ("not ((color))", true),
        ("(not (orientation))", false),
        ("(not orientation)", false),
        ("(orientation and (hover))", false),
        ("(-webkit-min-device-pixel-ratio: 2)", false),
        ("(-webkit-max-device-pixel-ratio: 2)", true),
        ("(prefers-color-scheme: dark)", true),
        ("screen and (-webkit-min-device-pixel-ratio:0)", false),
        ("(WİDTH)", true),
        ("scréen", false),
        ("speech", false),
        ("tv", false),
        ("handheld", false),
        ("aural", true),
        ("aural and (color)", false),
        ("not aural", false),
        ("screen\t", true),
        ("\tscreen", true),
        ("screen ,print", true),
        ("screen, (color)", true),
        ("(color), screen", true),
        ("screen and (color), print", false),
        ("only print", false),
        ("only screen and (orientation)", true),
        ("not screen and (color)", true),
        ("not screen and (orientation)", false),
        ("not print and (color)", true),
        ("not print and (foo bar)", true),
        ("not screen and (foo bar)", false),
        ("screen and (foo bar)", false),
        ("screen and (orientation) and (foo bar)", false),
        ("/**/", true),
        ("screen/**/and/**/(orientation)", true),
        ("screen and(orientation)", false),
        ("screen and (orientation)(hover)", false),
        ("{}", false),
        ("screen {", false),
        (";", false),
        ("screen;", false),
        ("all and", false),
        ("not all", false),
        ("not all and (orientation)", false),
        ("@x", false),
        ("1", false),
        ("screen 1", false),
        ("(1)", false),
        ("(orientation 1)", false),
        ("(orientation:1:2)", false),
        ("(orientation <= 1)", true),
        ("(orientation < = 1)", false),
        ("(1 >= orientation)", true),
        ("(1 < orientation > 2)", false),
        ("(1 < 2 < 3)", false),
        ("(a < b < c)", true),
        ("(orientation: 1/-2)", false),
        ("(orientation: f(x)", true),
        ("((orientation) and (color))", false),
        ("((orientation) or (color))", true),
        ("(not (foo bar))", false),
        ("not ((foo bar))", false),
    ];
    let mut wrong = Vec::new();
    for (query, want) in cases {
        if media_ok(query) != want {
            wrong.push(format!("{query:?}: want {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Brackets nested up to 32 levels are read as kgcss reads them; deeper ones are read as
/// unknown, where kgcss reads any depth (DIVERGENCES.md, "CSS nested past 32 levels").
#[test]
fn media_query_brackets_past_32_levels_are_unknown() {
    let nested = |n: usize, inner: &str| format!("{}{inner}{}", "(".repeat(n), ")".repeat(n));
    // Probed in calibre 9.21: true, true, false.
    assert!(media_ok(&nested(31, "orientation")));
    assert!(media_ok(&nested(32, "orientation")));
    assert!(!media_ok(&nested(33, "color")));
    // calibre 9.21 applies these; the port does not.
    assert!(!media_ok(&nested(40, "orientation")));
    assert!(!media_ok(&format!("not {}", nested(40, "color"))));
}

/// The rules of an `@media` that applies, as calibre 9.21's `applicable_rules` reads them
/// (probed): style rules, `@page` and `@font-face` rules, and the rules of an `@media` inside
/// it that applies; a declaration directly in the block is left out.
#[test]
fn media_rules_are_flattened_at_any_depth() {
    let css = "@media print { p.pr { a: 1 } }\n\
               @media screen { p.sc { a: 2 } @media all { p.nested { a: 3 } } @page { margin: 1em } }\n\
               @media screen and { p.bad { a: 4 } }\n\
               @media SCREEN { p.upper { a: 5 } }\n\
               @media not print { p.np { a: 6 } }\n\
               @media { p.empty { a: 7 } }\n\
               @font-face { font-family: a; font-family: b }\n\
               @font-face { src: url(x) !important; font-family: a }\n\
               p.z { a: 8 }";
    let sheet = parse_sheet(css, Origin::Book, "", 0, &mut |_| None).unwrap();
    let sel: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
    assert_eq!(
        sel,
        ["p.sc", "p.nested", "p.upper", "p.np", "p.empty", "p.z"]
    );
    assert_eq!(sheet.page.len(), 1);
    // One property named twice is one declaration: that @font-face is dropped.
    assert_eq!(sheet.font_face.len(), 1);
    let ff: Vec<(&str, &str)> = sheet.font_face[0]
        .iter()
        .map(|(k, d)| (k.as_str(), d.value.as_str()))
        .collect();
    assert_eq!(ff, [("src", "url(x)"), ("font-family", "a")]);

    let css = "@media screen { a: 1; p.d { b: 2 } @font-face { font-family: f; src: url(f) } \
               @font-face { font-family: g } @media print { p.x { c: 1 } } \
               @media screen { @media all { p.deep { d: 1 } } } @page { margin: 2em } \
               @foo { p.f { e: 1 } } }";
    let sheet = parse_sheet(css, Origin::Book, "", 0, &mut |_| None).unwrap();
    let sel: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
    assert_eq!(sel, ["p.d", "p.deep"]);
    assert_eq!(sheet.page.len(), 1);
    let ff: Vec<Vec<(&str, &str)>> = sheet
        .font_face
        .iter()
        .map(|f| {
            f.iter()
                .map(|(k, d)| (k.as_str(), d.value.as_str()))
                .collect()
        })
        .collect();
    assert_eq!(ff, [[("font-family", "f"), ("src", "url(f)")]]);
}

#[test]
fn imports_come_first_with_their_urls_rebased() {
    let files: BTreeMap<&str, &str> = [
        (
            "sub/a.css",
            "@import \"b.css\";\np.a { background: url(pic.png) }\n@page { margin: 2em }",
        ),
        ("sub/b.css", "p.b { background: url(../up.png) }"),
        ("print.css", "p.print { a: 1 }"),
    ]
    .into_iter()
    .collect();
    let mut asked = Vec::new();
    let mut import = |h: &str| {
        asked.push(h.to_owned());
        files.get(h).map(|s| (*s).to_owned())
    };
    let css = "@import url(sub/a.css);\n@import 'print.css' print;\n@import \"missing.css\";\n\
               p.own { background: url(own.png) }\n@import \"late.css\";";
    let sheet = parse_sheet(css, Origin::Book, "OEBPS/css/top.css", 0, &mut import).unwrap();
    assert_eq!(asked, ["sub/a.css", "sub/b.css", "missing.css"]);
    let got: Vec<(&str, &str)> = sheet
        .rules
        .iter()
        .map(|r| (r.selector.as_str(), r.decls[0].1.value.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("p.b", "url(OEBPS/css/up.png)"),
            ("p.a", "url(OEBPS/css/sub/pic.png)"),
            ("p.own", "url(OEBPS/css/own.png)"),
        ]
    );
    // An imported sheet's @page is dropped, as Calibre drops it from every linked sheet.
    assert!(sheet.page.is_empty());
    assert!(sheet.rules.windows(2).all(|w| w[0].index < w[1].index));
}

/// The selectors of `sheet`'s rules.
fn selectors(sheet: &Sheet) -> Vec<&str> {
    sheet.rules.iter().map(|r| r.selector.as_str()).collect()
}

/// An import cycle is followed until 138 sheets of it are on the chain, as calibre 9.21 read
/// `css_quirks`'s `cycle_a.css` (rules/001.json: 69 `p.cb` and 69 `p.ca`, the deepest first);
/// a sheet importing itself is dropped (kgcss's `import-loop`). Calibre's count comes from
/// Python's recursion limit and was 138 or 139 sheets from one run to the next
/// (DIVERGENCES.md, "Import cycles").
#[test]
fn import_cycles_are_followed_138_sheets() {
    let files: BTreeMap<&str, &str> = [
        ("a.css", "@import \"b.css\";\np.ca { orphans: 13 }"),
        ("b.css", "@import \"a.css\";\np.cb { orphans: 14 }"),
        ("x.css", "@import \"y.css\";\np.x { a: 1 }"),
        ("y.css", "@import \"z.css\";\np.y { a: 1 }"),
        ("z.css", "@import \"x.css\";\np.z { a: 1 }"),
        ("self.css", "@import \"self.css\";\np.self { a: 1 }"),
        ("v.css", "@import \"a.css\";\np.v { a: 1 }"),
    ]
    .into_iter()
    .collect();
    let mut import = |h: &str| files.get(h).map(|s| (*s).to_owned());
    let mut linked = |name: &str| {
        parse_sheet(
            files[name],
            Origin::Book,
            &format!("OEBPS/{name}"),
            0,
            &mut import,
        )
        .unwrap()
    };
    let two = linked("a.css");
    let want: Vec<&str> = (0..69).flat_map(|_| ["p.cb", "p.ca"]).collect();
    assert_eq!(selectors(&two), want);
    let three = linked("x.css");
    let want: Vec<&str> = (0..46).flat_map(|_| ["p.z", "p.y", "p.x"]).collect();
    assert_eq!(selectors(&three), want);
    assert_eq!(selectors(&linked("self.css")), ["p.self"]);
    // The 138 are counted from the cycle's first sheet: `v.css` is not in it.
    let via = linked("v.css");
    assert_eq!(via.rules.len(), 139);
    assert_eq!(selectors(&via)[0], "p.cb");
    assert_eq!(selectors(&via)[138], "p.v");
}

#[test]
fn import_chain_ends_past_256_levels() {
    // l0 imports l1, …, l299 imports nothing: levels past 256 are dropped. Calibre 9.21 reads
    // all 300 (DIVERGENCES.md, "Imports more than 256 deep").
    let mut import = |h: &str| {
        let n: u32 = h
            .trim_start_matches('l')
            .trim_end_matches(".css")
            .parse()
            .ok()?;
        Some(if n < 299 {
            format!("@import \"l{}.css\";\np.l{n} {{ a: 1 }}", n + 1)
        } else {
            format!("p.l{n} {{ a: 1 }}")
        })
    };
    let sheet = parse_sheet(
        "@import \"l1.css\";\np.top { a: 1 }",
        Origin::Book,
        "",
        0,
        &mut import,
    )
    .unwrap();
    let sel = selectors(&sheet);
    assert_eq!(sel.len(), 257);
    assert_eq!(sel[0], "p.l256");
    assert_eq!(sel[255], "p.l1");
    assert_eq!(sel[256], "p.top");
}

#[test]
fn fifty_thousand_and_one_rules_is_too_large() {
    let at_limit = "p{a:1}\n".repeat(MAX_STYLE_RULES);
    let sheet = parse_sheet(&at_limit, Origin::Book, "", 0, &mut |_| None).unwrap();
    assert_eq!(sheet.rules.len(), MAX_STYLE_RULES);
    let over = format!("{at_limit}p{{a:1}}\n");
    assert!(matches!(
        parse_sheet(&over, Origin::Book, "", 0, &mut |_| None),
        Err(Error::TooLarge(_))
    ));
}

/// Runs `f`, failing past `COST_LIMIT`. (Release-build times of
/// these cases are in the phase 2 Task 5 report.)
fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    eprintln!("{what}: {took:?}");
    assert!(took < crate::support::COST_LIMIT, "{what} took {took:?}");
    out
}

#[test]
fn a_sheet_imported_under_many_spellings_is_read_once() {
    // A 2 MB sheet of `@page` declarations imported under 300 spellings of one address
    // (`p.css`, `./p.css`, `././p.css`…): read once, and refused as its declarations are
    // read, though an imported sheet's `@page` rules are dropped.
    let big: String = (0..200_000).map(|i| format!("a{i}:1;")).collect();
    let big = format!("@page{{{big}}}");
    let top: String = (0..300)
        .map(|k| format!("@import '{}p.css';", "./".repeat(k)))
        .collect();
    let mut asked = Vec::new();
    // Each spelling names the sheet, as a resolver of addresses finds it.
    let mut import = |h: &str| {
        asked.push(h.to_owned());
        h.ends_with("p.css").then(|| big.clone())
    };
    let got = timed("a 2 MB sheet under 300 names", || {
        parse_sheet(&top, Origin::Book, "", 0, &mut import)
    });
    assert!(matches!(got, Err(Error::TooLarge(MAX_STYLE_DECLS))));
    assert_eq!(asked, ["p.css"]);

    // A small sheet under 300 spellings, `a/../` among them: one sheet, asked for once.
    let top: String = (0..300)
        .map(|k| format!("@import '{}p.css';@import 'a/../p.css';", "./".repeat(k)))
        .collect();
    let mut asked = Vec::new();
    let mut import = |h: &str| {
        asked.push(h.to_owned());
        h.ends_with("p.css")
            .then(|| "@page{margin:1em} p{a:1}".to_owned())
    };
    let sheet = parse_sheet(&top, Origin::Book, "", 0, &mut import).unwrap();
    assert_eq!(asked, ["p.css"]);
    assert!(sheet.page.is_empty());
    assert_eq!(sheet.rules.len(), 600);

    // 300 different 2 MB sheets of comments: each sheet's text is charged as it is loaded,
    // so the fifth is refused.
    let comment = format!("/*{}*/", "x".repeat(2 << 20));
    let top: String = (0..300).map(|k| format!("@import 'x{k}.css';")).collect();
    let mut asked = 0;
    let mut import = |_: &str| {
        asked += 1;
        Some(comment.clone())
    };
    let got = parse_sheet(&top, Origin::Book, "", 0, &mut import);
    assert!(matches!(got, Err(Error::TooLarge(MAX_STYLE_DECLS))));
    assert_eq!(asked, 5);
}

#[test]
fn declarations_past_the_limit_are_refused() {
    // 125,000 short declarations and their 1.2 MB of text fit in MAX_STYLE_DECLS; 150,000
    // do not.
    let decls = |n: usize| -> String { (0..n).map(|i| format!("a{i}:1;")).collect() };
    let sheet = parse_sheet(
        &format!("p{{{}}}", decls(125_000)),
        Origin::Book,
        "",
        0,
        &mut |_| None,
    )
    .unwrap();
    assert_eq!(sheet.rules[0].decls.len(), 125_000);
    assert!(matches!(
        parse_sheet(
            &format!("p{{{}}}", decls(150_000)),
            Origin::Book,
            "",
            0,
            &mut |_| None
        ),
        Err(Error::TooLarge(MAX_STYLE_DECLS))
    ));
    // A shorthand counts once for each declaration it becomes: `border` 12.
    let border = |n: usize| format!("p{{{}}}", "border:0;".repeat(n));
    assert!(parse_sheet(&border(12_000), Origin::Book, "", 0, &mut |_| None).is_ok());
    assert!(matches!(
        parse_sheet(&border(12_600), Origin::Book, "", 0, &mut |_| None),
        Err(Error::TooLarge(MAX_STYLE_DECLS))
    ));
    // A stylesheet's text counts once for each 64 bytes, read or not.
    let comment = format!("/*{}*/", "x".repeat((MAX_STYLE_DECLS + 1) * 64));
    assert!(matches!(
        parse_sheet(&comment, Origin::Book, "", 0, &mut |_| None),
        Err(Error::TooLarge(MAX_STYLE_DECLS))
    ));
}

#[test]
fn selectors_of_a_list_share_one_block() {
    // 50,000 selectors sharing 19 declarations of 60 bytes: one block, normalized once.
    let list: Vec<String> = (0..50_000).map(|i| format!(".c{i}")).collect();
    let decls: String = (0..18)
        .map(|i| format!("x{i}:{};", "v".repeat(58)))
        .collect();
    let css = format!("{}{{margin:1px 2px;{decls}}}", list.join(","));
    let mut sheet = timed("50,000 selectors × 19 declarations", || {
        parse_sheet(&css, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert_eq!(sheet.rules.len(), 50_000);
    let shared = |sheet: &Sheet| {
        sheet
            .rules
            .iter()
            .all(|r| Arc::ptr_eq(&r.decls, &sheet.rules[0].decls))
    };
    assert!(shared(&sheet));
    sheet.normalize(&DEFAULT_PROFILE);
    assert!(shared(&sheet));
    assert_eq!(sheet.rules[0].decls[0].0, "margin-top");
    assert_eq!(sheet.rules[49_999].decls.len(), 18 + 4);
}

#[test]
fn rule_index_runs_on_across_sheets() {
    let a = parse_sheet(
        "p{a:1} q,r{b:2} @font-face{src:url(x);font-family:y}",
        Origin::Book,
        "",
        0,
        &mut |_| None,
    )
    .unwrap();
    let index = |s: &Sheet| s.rules.iter().map(|r| r.index).collect::<Vec<_>>();
    assert_eq!(index(&a), [0, 1, 1]);
    assert_eq!(a.next_index, 3);
    let b = parse_sheet(
        "@import 'i.css'; s{c:3}",
        Origin::Book,
        "",
        a.next_index,
        &mut |_| Some("t{d:4}".to_owned()),
    )
    .unwrap();
    assert_eq!(index(&b), [3, 4]);
    assert_eq!(b.next_index, 5);
}

/// kgcss reads `url(a\)b.png)` as the address `a)b.png`, written as a string, and reads on
/// (probed in calibre 9.21).
#[test]
fn an_escaped_parenthesis_in_a_url_keeps_the_sheet() {
    let sheet = parse_sheet(
        "p{background:url(a\\)b.png)} q{color:red}",
        Origin::Book,
        "",
        0,
        &mut |_| None,
    )
    .unwrap();
    let got: Vec<(&str, &str)> = sheet
        .rules
        .iter()
        .map(|r| (r.selector.as_str(), r.decls[0].1.value.as_str()))
        .collect();
    assert_eq!(got, [("p", "url(\"a)b.png\")"), ("q", "red")]);
}

/// The walks kgcss's reading adds: rules nested in a style rule, declarations in an `@media`
/// block, media queries, custom properties written as the text has them, and a `style`
/// attribute cut at a `}`. Each finishes in linear time.
#[test]
fn hostile_kgcss_reading_finishes() {
    // One declaration, then 100,000 nested rules and a declaration after them, which goes.
    let nested = format!("p{{a:1;{}c:2}}", "q{b:1}".repeat(100_000));
    let sheet = timed("100,000 rules nested in a style rule", || {
        parse_sheet(&nested, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    let names: Vec<&str> = sheet.rules[0]
        .decls
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(names, ["a"]);
    // 100,000 declarations directly in an @media block: read, charged and left out.
    let media = format!("@media screen{{{}p{{x:1}}}}", "a:1;".repeat(100_000));
    let sheet = timed("100,000 declarations in @media", || {
        parse_sheet(&media, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert_eq!(sheet.rules.len(), 1);
    // A 1 MB media query, and one of brackets 100,000 deep.
    let long = format!(
        "@media screen{}{{p{{x:1}}}}",
        " and (orientation)".repeat(1 << 20 >> 4)
    );
    let sheet = timed("1 MB media query", || {
        parse_sheet(&long, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert_eq!(sheet.rules.len(), 1);
    let deep = format!(
        "@media {}orientation{}{{p{{x:1}}}} q{{y:1}}",
        "(".repeat(100_000),
        ")".repeat(100_000)
    );
    let sheet = timed("media query 100,000 brackets deep", || {
        parse_sheet(&deep, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    let sel: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
    assert_eq!(sel, ["q"]);
    // A 1 MB custom property inside `url(` 31 deep, written as the text has it.
    let custom = format!(
        "p{{--x:{}{}{}}}",
        "url(".repeat(31),
        "a ".repeat(1 << 19),
        ")".repeat(31)
    );
    let sheet = timed("1 MB custom property in url() 31 deep", || {
        parse_sheet(&custom, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert!(sheet.rules[0].decls[0].1.value.len() > 1 << 20);
    // A 1 MB style attribute with a stray `}` at the end.
    let style = format!("{}}} b: 2", "a: 1; ".repeat(1 << 20 >> 3));
    let decls = timed("1 MB style attribute", || parse_style_attr(&style));
    assert_eq!(decls.len(), 1);
}

#[test]
fn hostile_sheets_finish_or_are_refused() {
    // 5 MB of one-declaration rules: far past the rule limit, refused.
    let many = "p.x{color:red}\n".repeat(5 * 1024 * 1024 / 15);
    timed("5 MB of rules", || {
        assert!(matches!(
            parse_sheet(&many, Origin::Book, "", 0, &mut |_| None),
            Err(Error::TooLarge(_))
        ));
    });
    // One rule, 100,000 declarations of one property: the last wins, in linear time.
    let decls: String = (0..100_000)
        .map(|i| format!("margin-left:{i}px;"))
        .collect();
    let sheet = timed("100,000 declarations", || {
        parse_sheet(&format!("p{{{decls}}}"), Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert_eq!(
        *sheet.rules[0].decls,
        vec![(
            "margin-left".to_owned(),
            Decl {
                value: "99999px".to_owned(),
                important: false
            }
        )]
    );
    // 100,000 selectors in one list: refused.
    let list = vec!["p"; 100_000].join(",");
    timed("100,000 selectors", || {
        assert!(matches!(
            parse_sheet(&format!("{list}{{a:1}}"), Origin::Book, "", 0, &mut |_| {
                None
            }),
            Err(Error::TooLarge(_))
        ));
    });
    // 40,000 selectors sharing one 1 MB value: one copy, shared.
    let list = vec!["p"; 40_000].join(",");
    let value = "a".repeat(1 << 20);
    let sheet = timed("40,000 selectors × a 1 MB value", || {
        parse_sheet(
            &format!("{list}{{font-family:{value}}}"),
            Origin::Book,
            "",
            0,
            &mut |_| None,
        )
        .unwrap()
    });
    assert_eq!(sheet.rules.len(), 40_000);
    assert!(
        sheet
            .rules
            .iter()
            .all(|r| Arc::ptr_eq(&r.decls, &sheet.rules[0].decls))
    );
    // A 500 KB selector in a sheet imported 255 times over (a diamond, as below): 127 MB of
    // copies, refused (each copy is charged again; the limit allows about 9.6 MB of text).
    let long = format!("p.{}", "x".repeat(500_000));
    let mut import = |h: &str| {
        let n: u32 = h
            .trim_start_matches('d')
            .trim_end_matches(".css")
            .parse()
            .ok()?;
        Some(format!(
            "@import \"d{0}.css\";\n@import \"d{0}.css\";\n{long} {{ a: 1 }}",
            n + 1
        ))
    };
    timed("a long selector imported 255 times", || {
        assert!(matches!(
            parse_sheet("@import \"d1.css\";", Origin::Book, "", 0, &mut import),
            Err(Error::TooLarge(_))
        ));
    });
    // @media nested 10,000 deep: the first 32 levels are read; p.deep is past them.
    let nested = format!(
        "{}p.deep{{a:1}}{}p.after{{a:2}}",
        "@media screen{".repeat(10_000),
        "}".repeat(10_000)
    );
    let sheet = timed("@media 10,000 deep", || {
        parse_sheet(&nested, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    let sel: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
    assert_eq!(sel, ["p.after"]);
    // :not() nested 10,000 deep: nothing overflows.
    let deep = format!(
        "{}p{}{{a:1}} q{{a:2}}",
        ":not(".repeat(10_000),
        ")".repeat(10_000)
    );
    let sheet = timed(":not() 10,000 deep", || {
        parse_sheet(&deep, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    // kgcss keeps the selector, as its source text, and refuses it at matching.
    assert_eq!(sheet.rules.len(), 2);
    // A function nested 10,000 deep in a value: the declaration is dropped.
    let deep = format!("p{{a:{}1{};b:2}}", "f(".repeat(10_000), ")".repeat(10_000));
    let sheet = timed("value 10,000 deep", || {
        parse_sheet(&deep, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    let names: Vec<&str> = sheet.rules[0]
        .decls
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(names, ["b"]);
    // A 1 MB value.
    let long = format!("p{{font-family:{}}}", "a, ".repeat(350_000) + "b");
    let sheet = timed("1 MB value", || {
        parse_sheet(&long, Origin::Book, "", 0, &mut |_| None).unwrap()
    });
    assert!(sheet.rules[0].decls[0].1.value.len() > 1_000_000);
    // A diamond of imports eight levels deep, each sheet importing the next twice: 2^8 visits
    // of one tiny sheet, each read once.
    let diamond = |depth: u32| {
        move |h: &str| {
            let n: u32 = h
                .trim_start_matches('d')
                .trim_end_matches(".css")
                .parse()
                .ok()?;
            Some(if n < depth {
                format!(
                    "@import \"d{0}.css\";\n@import \"d{0}.css\";\np.d{n} {{ a: 1 }}",
                    n + 1
                )
            } else {
                format!("p.d{n} {{ a: 1 }}")
            })
        }
    };
    let mut reads = 0;
    let eight = diamond(8);
    let mut import = |h: &str| {
        reads += 1;
        eight(h)
    };
    let sheet = timed("import diamond", || {
        parse_sheet("@import \"d1.css\";", Origin::Book, "", 0, &mut import).unwrap()
    });
    assert_eq!(reads, 8);
    assert_eq!(sheet.rules.len(), (1 << 8) - 1);
    // One without end doubles its rules at each level, as Calibre's does: the sheet is refused
    // when the imports followed pass the limit.
    let refused = timed("endless import diamond", || {
        parse_sheet(
            "@import \"d1.css\";",
            Origin::Book,
            "",
            0,
            &mut diamond(u32::MAX),
        )
    });
    assert!(matches!(refused, Err(Error::TooLarge(_))), "{refused:?}");
    // A ring of five sheets, each importing the next: followed until 138 sheets of it are on
    // the chain.
    let mut import = |h: &str| {
        let n: u32 = h
            .trim_start_matches('r')
            .trim_end_matches(".css")
            .parse()
            .ok()?;
        Some(format!(
            "@import \"r{}.css\";\np.r{n} {{ a: 1 }}",
            (n + 1) % 5
        ))
    };
    let sheet = timed("import ring", || {
        parse_sheet(
            "@import \"r0.css\";\np.top{a:1}",
            Origin::Book,
            "",
            0,
            &mut import,
        )
        .unwrap()
    });
    assert_eq!(sheet.rules.len(), 139);
}

/// `*` and `/` in `calc()` are written with the spacing the text has, as kgcss 1.5.0 writes
/// them (probed in calibre 9.21).
#[test]
fn calc_spacing_is_kept_as_written() {
    for input in [
        "calc(1px* 2)",
        "calc(1px/ 2)",
        "calc(1px/2/3)",
        "calc(1px*2/3)",
    ] {
        assert_eq!(serialize_value(input), input);
    }
}
