// SPDX-License-Identifier: GPL-3.0-only
//! Selector matching (phase 2 plan Task 7) against Calibre's own engine: the matches recorded
//! inside a kfxgen run under calibre 9.21 (`cascade/css_quirks`'s `selectors.xhtml`, where
//! selector n sets `orphans: n`), the specificity calibre 9.21 gave every recorded rule,
//! `data/css_select_probe.json`, calibre 9.21's kgcss answers for a page and 266 selectors (the
//! file began as calibre 9.18's `css_selectors` answers; every case is 9.21's now), and
//! `data/css_select_kgcss_probe.json`, calibre 9.21's kgcss answers for attribute flags, `of`
//! and siblings (how each was made is in the file).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use deckle_kfx::epub_zip::EpubReader;
use deckle_kfx::fixtures;
use deckle_kfxgen::css::{
    DocIndex, Origin, Parsed, Selector, TooLarge, parse_selector, parse_sheet, select,
};
use deckle_kfxgen::dom::{self, Dom, NodeId};
use deckle_limits::MAX_SELECTOR_WORK;
use serde_json::Value;

/// Every book under `fixtures/kfxgen/cascade/`.
const BOOKS: [&str; 14] = [
    "comments_in_tree",
    "css_quirks",
    "directions",
    "fake_margins",
    "fonts",
    "frames",
    "lists",
    "malformed",
    "navigation",
    "no_toc",
    "notes",
    "package_quirks",
    "rtl",
    "vertical",
];

/// Recorded selectors Calibre's `Select` refuses (probed with calibre-debug: every recorded
/// selector run through `Select(…, ignore_inappropriate_pseudo_classes=True)`).
const CALIBRE_DROPS: [&str; 1] = ["#s37 li::marker"];

fn read(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn ok(text: &str) -> (Selector, Option<&'static str>, (u32, u32, u32)) {
    match parse_selector(text) {
        Parsed::Ok {
            selector,
            pseudo,
            specificity,
        } => (selector, pseudo, specificity),
        Parsed::Dropped => panic!("{text:?} dropped"),
    }
}

/// The elements `sel` matches, over an index of their own.
fn run(sel: &Selector, dom: &Dom) -> Vec<NodeId> {
    select(sel, dom, &DocIndex::new(dom)).unwrap()
}

fn paths(dom: &Dom, sel: &Selector) -> Vec<Vec<u32>> {
    run(sel, dom).into_iter().map(|n| dom.path(n)).collect()
}

/// Runs `f`, failing past `COST_LIMIT`. (Release-build times are
/// in the phase 2 Task 7 report.)
fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    eprintln!("{what}: {took:?}");
    assert!(took < crate::support::COST_LIMIT, "{what} took {took:?}");
    out
}

fn page(body: &str) -> Dom {
    let src = format!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title></head><body>{body}</body></html>"
    );
    // A tree hundreds of levels deep takes more than a test thread's 2 MiB to read in a debug
    // build (the XML parser); the selectors then run on the test's own thread.
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || dom::parse(src.as_bytes()).unwrap())
        .unwrap()
        .join()
        .unwrap()
}

/// An+B as kgcss 1.5.0 reads it, probed in calibre 9.21 (the Task 1e-1 report): CSS Syntax 3's
/// grammar without the forms that start with `+`, integers only, held to 32 bits.
#[test]
fn nth_child_reads_an_plus_b_as_kgcss_does() {
    let dom = page(&"<p>x</p>".repeat(6));
    let body = dom.children(dom.root())[1];
    let ps = dom.children(body);
    let at = |sel: &str| -> Option<Vec<usize>> {
        let Parsed::Ok { selector, .. } = parse_selector(sel) else {
            return None;
        };
        Some(
            run(&selector, &dom)
                .into_iter()
                .map(|n| ps.iter().position(|&p| p == n).unwrap() + 1)
                .collect(),
        )
    };
    for (text, want) in [
        ("p:nth-child(ODD)", &[1, 3, 5][..]),
        ("p:nth-child(Even)", &[2, 4, 6]),
        ("p:nth-child(N)", &[1, 2, 3, 4, 5, 6]),
        ("p:nth-child(-n+3)", &[1, 2, 3]),
        ("p:nth-child(-N-1)", &[]),
        ("p:nth-child(2\\6e)", &[2, 4, 6]),
        ("p:nth-child(2n/**/+1)", &[1, 3, 5]),
        ("p:nth-child( 2n + 1 )", &[1, 3, 5]),
        ("p:nth-child(2n+ 1)", &[1, 3, 5]),
        ("p:nth-child(2n -1)", &[1, 3, 5]),
        ("p:nth-child(n- 2)", &[1, 2, 3, 4, 5, 6]),
        ("p:nth-child(+5)", &[5]),
        ("p:nth-child(3n-2147483649)", &[1, 4]),
        ("p:nth-child(3n+4294967297)", &[]),
        ("p:nth-child(4294967297n+1)", &[1]),
    ] {
        assert_eq!(at(text).as_deref(), Some(want), "{text}");
    }
    for text in [
        "p:nth-child(\u{663})",
        "p:nth-child(\u{662}n+\u{661})",
        "p:nth-child(+n)",
        "p:nth-child(+ 2n)",
        "p:nth-child(+N-1)",
        "p:nth-child(- n)",
        "p:nth-child(- 5)",
        "p:nth-child(2 n)",
        "p:nth-child(1 2)",
        "p:nth-child(2n+-1)",
        "p:nth-child(2n++1)",
        "p:nth-child(n-+1)",
        "p:nth-child(n+)",
        "p:nth-child(1n-)",
        "p:nth-child(--n)",
        "p:nth-child(1.0)",
        "p:nth-child(2e1)",
        "p:nth-child(2.5n)",
        "p:nth-child(2n1)",
        "p:nth-child(1_0)",
        "p:nth-child(\\32 n)",
        "p:nth-child(\"2n\")",
        "p:nth-child()",
        "p:nth-of-type(2 of .k)",
        "p:nth-child(2of p)",
    ] {
        assert_eq!(at(text), None, "{text}");
    }
}

#[test]
fn selector_matches_agree_with_calibre() {
    let dir = fixtures::kfxgen("cascade/css_quirks");
    let mut zip = EpubReader::open(&fixtures::kfxgen("sources/css_quirks.epub")).unwrap();
    let dom = dom::parse(&zip.read_bytes("OEBPS/selectors.xhtml").unwrap()).unwrap();
    let rules = read(&dir.join("rules/003.json"));
    let styles = read(&dir.join("styles/003.json"));

    // Which elements each selector matched in Calibre, and the pseudo-class it stored under.
    let table = styles["table"].as_array().unwrap();
    let mut want: BTreeMap<String, (BTreeSet<Vec<u32>>, Option<String>)> = BTreeMap::new();
    for node in styles["nodes"].as_array().unwrap() {
        let path: Vec<u32> = serde_json::from_value(node[0].clone()).unwrap();
        let style = &table[node[1].as_u64().unwrap() as usize];
        if let Some(n) = style["specified"]["orphans"].as_str() {
            let e = want.entry(n.to_owned()).or_default();
            e.0.insert(path.clone());
        }
        for (name, decls) in style["pseudo"].as_object().into_iter().flatten() {
            if let Some(n) = decls["orphans"].as_str() {
                let e = want.entry(n.to_owned()).or_default();
                e.0.insert(path.clone());
                e.1 = Some(name.clone());
            }
        }
    }

    let mut agreed = 0;
    let mut failed = Vec::new();
    let mut compared = 0;
    for rule in rules["rules"].as_array().unwrap() {
        if rule[0] != 1 {
            continue;
        }
        compared += 1;
        let text = rule[1].as_str().unwrap();
        let n = rule[2]["orphans"].as_str().unwrap();
        let key: Vec<u32> = serde_json::from_value(rule[4].clone()).unwrap();
        let (want_paths, want_pseudo) = want.remove(n).unwrap_or_default();
        let got = match parse_selector(text) {
            Parsed::Dropped => None,
            Parsed::Ok {
                selector,
                pseudo,
                specificity,
            } => Some((
                paths(&dom, &selector).into_iter().collect::<BTreeSet<_>>(),
                pseudo.map(str::to_owned),
                specificity,
            )),
        };
        let agrees = match &got {
            // Calibre's Stylizer logged and skipped it: nothing matched.
            None => want_paths.is_empty() && CALIBRE_DROPS.contains(&text),
            Some((p, pseudo, spec)) => {
                *p == want_paths && *pseudo == want_pseudo && *spec == (key[1], key[2], key[3])
            }
        };
        if agrees {
            agreed += 1;
        } else {
            failed.push(format!(
                "{text}: got {got:?}, want {want_paths:?} {want_pseudo:?} {:?}",
                &key[1..4]
            ));
        }
    }
    // 41 under calibre 9.21: kgcss keeps `[title="X" i]` and `:nth-child(2 of .k)`.
    assert_eq!(compared, 41, "selectors.xhtml's rules");
    assert!(
        failed.is_empty(),
        "{agreed} of {compared} agree; differ:\n{}",
        failed.join("\n")
    );
    assert!(want.is_empty(), "matched in Calibre by no rule: {want:?}");
}

#[test]
fn recorded_selectors_have_calibres_specificity() {
    // key = [origin, a, b, c, index]: calibre 9.21's (ids, classes, types), the port's
    // specificity, is key[1..4]. (Under calibre 9.18's css_parser the key had one more number
    // before them, for a style attribute, always 0 for a rule.)
    let mut rules: Vec<Value> = read(&fixtures::kfxgen("cascade/ua_rules.json"))["rules"]
        .as_array()
        .unwrap()
        .clone();
    for book in BOOKS {
        let dir = fixtures::kfxgen(&format!("cascade/{book}/rules"));
        for entry in std::fs::read_dir(dir).unwrap() {
            let dump = read(&entry.unwrap().path());
            rules.extend(dump["rules"].as_array().unwrap().iter().cloned());
        }
    }
    let mut seen = BTreeSet::new();
    let mut failed = Vec::new();
    for rule in &rules {
        let text = rule[1].as_str().unwrap();
        let key: Vec<u32> = serde_json::from_value(rule[4].clone()).unwrap();
        if !seen.insert((text.to_owned(), key.clone())) {
            continue;
        }
        assert_eq!(key.len(), 5, "{text}: calibre's sort key");
        match parse_selector(text) {
            Parsed::Ok { specificity, .. } if specificity == (key[1], key[2], key[3]) => {}
            Parsed::Dropped if CALIBRE_DROPS.contains(&text) => {}
            Parsed::Ok { specificity, .. } => {
                failed.push(format!("{text}: {specificity:?}, want {:?}", &key[1..4]))
            }
            Parsed::Dropped => failed.push(format!("{text}: dropped")),
        }
    }
    assert!(seen.len() > 300, "{} selectors", seen.len());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn probed_selectors_agree_with_calibre() {
    let probe = read(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/it/data/css_select_probe.json"),
    );
    let dom = dom::parse(probe["page"].as_str().unwrap().as_bytes()).unwrap();
    let mut agreed = 0;
    let mut failed = Vec::new();
    let cases = probe["cases"].as_array().unwrap();
    for case in cases {
        let text = case["selector"].as_str().unwrap();
        let got = parse_selector(text);
        let agrees = match (&got, case.get("matches")) {
            (
                Parsed::Ok {
                    selector, pseudo, ..
                },
                Some(want),
            ) => {
                let want: Vec<Vec<u32>> = serde_json::from_value(want.clone()).unwrap();
                let mut want = want;
                want.sort();
                let want_pseudo = case["pseudo"].as_str();
                paths(&dom, selector) == want && *pseudo == want_pseudo
            }
            (Parsed::Dropped, None) => case["error"].is_string(),
            _ => false,
        };
        if agrees {
            agreed += 1;
            continue;
        }
        let got = match &got {
            Parsed::Ok {
                selector, pseudo, ..
            } => format!("{:?} {pseudo:?}", paths(&dom, selector)),
            Parsed::Dropped => "dropped".to_owned(),
        };
        failed.push(format!("{text:?}: got {got}, want {case}"));
    }
    assert!(
        failed.is_empty(),
        "{agreed} of {} agree; differ:\n{}",
        cases.len(),
        failed.join("\n")
    );
    assert_eq!(cases.len(), 266);
}

/// Cases of `data/css_select_kgcss_probe.json` whose text the port's sheet writes otherwise
/// (`DIVERGENCES.md`, "Comments in selectors"): (selector, why).
const KGCSS_TEXT_DIFFERS: [(&str, &str); 1] = [(
    "#d [title=\"X\" /**/ i]",
    "kgcss keeps a comment in the selector text; the port's sheet drops it",
)];

/// An element as the kgcss probe names it: its id, else the local names and element indexes
/// from the root (`html0/body1`).
fn probe_name(dom: &Dom, n: NodeId) -> String {
    if let Some(id) = dom.attr(n, "id") {
        return id.to_owned();
    }
    let mut parts = Vec::new();
    let mut at = Some(n);
    while let Some(e) = at {
        parts.push(format!("{}{}", dom.tag(e), dom.index_in_parent(e)));
        at = dom.parent(e);
    }
    parts.reverse();
    parts.join("/")
}

/// Rows 9 to 11 of the calibre 9.21 baseline note, against kgcss 1.5.0's `Select` as calibre
/// 9.21's Stylizer runs it (how the file was made is in it): the `i` and `s` attribute flags
/// on every operator, `:nth-child(… of S)` and `:nth-last-child(… of S)` with their
/// specificity, and comments, processing instructions and text between elements for every
/// structural pseudo-class and combinator, the root among them. Each selector is also read as
/// a sheet's rule, and the port must write the text kgcss writes.
#[test]
fn kgcss_answers_for_flags_of_and_siblings() {
    let probe = read(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/it/data/css_select_kgcss_probe.json"),
    );
    let doms: BTreeMap<String, Dom> = probe["pages"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, body)| (name.clone(), page(body.as_str().unwrap())))
        .collect();
    let text_differs: BTreeMap<&str, &str> = KGCSS_TEXT_DIFFERS.into_iter().collect();
    let cases = probe["cases"].as_array().unwrap();
    let mut failed = Vec::new();
    for case in cases {
        let selector = case["selector"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let dom = &doms[case["page"].as_str().unwrap()];
        let want_spec: Vec<u32> = serde_json::from_value(case["specificity"].clone()).unwrap();
        let got = match parse_selector(text) {
            Parsed::Ok {
                selector: sel,
                specificity,
                ..
            } => {
                let names: Vec<String> = run(&sel, dom)
                    .into_iter()
                    .map(|n| probe_name(dom, n))
                    .collect();
                Some((names, specificity))
            }
            Parsed::Dropped => None,
        };
        let agrees = match (&got, case.get("matches")) {
            (Some((names, spec)), Some(want)) => {
                let want: Vec<String> = serde_json::from_value(want.clone()).unwrap();
                *names == want && *spec == (want_spec[0], want_spec[1], want_spec[2])
            }
            (None, None) => true,
            _ => false,
        };
        if !agrees {
            failed.push(format!("{text:?}: got {got:?}, want {case}"));
        }
        // kgcss keeps a rule whose selector `Select` refuses, and so does the port.
        if text_differs.contains_key(selector) {
            continue;
        }
        let sheet = parse_sheet(
            &format!("{selector} {{ orphans: 1 }}"),
            Origin::Book,
            "",
            0,
            &mut |_| None,
        )
        .unwrap();
        let written: Vec<&str> = sheet.rules.iter().map(|r| r.selector.as_str()).collect();
        if written != [text] {
            failed.push(format!("{selector:?}: written {written:?}, want {text:?}"));
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} differ:\n{}",
        failed.len(),
        cases.len(),
        failed.join("\n")
    );
    assert_eq!(cases.len(), 667);
}

/// Row 11 of the calibre 9.21 baseline note, as in `comments_in_tree`: kgcss counts elements
/// only, so a comment or processing instruction before an element leaves it the first child,
/// and the root is the first and only child of its parent (probed in calibre 9.21).
#[test]
fn comments_are_not_siblings() {
    let dom = page(
        "<div id=\"a\"><!-- c --><p id=\"a1\">1</p><?pi x?></div>\
         <div id=\"b\"><!-- c --><p id=\"b1\">1</p><!-- c --><p id=\"b2\">2</p></div>",
    );
    let names = |text: &str| -> Vec<String> {
        let (sel, ..) = ok(text);
        run(&sel, &dom)
            .into_iter()
            .map(|n| probe_name(&dom, n))
            .collect()
    };
    assert_eq!(names("p:first-child"), ["a1", "b1"]);
    assert_eq!(names("p:only-child"), ["a1"]);
    assert_eq!(names("p:nth-child(2)"), ["b2"]);
    assert_eq!(names("p:last-child"), ["a1", "b2"]);
    assert_eq!(
        names(":first-child"),
        [
            "html0",
            "html0/head0",
            "html0/head0/title0",
            "a",
            "a1",
            "b1"
        ]
    );
    assert_eq!(names(":root:only-child:nth-last-of-type(1)"), ["html0"]);
}

/// A hostile `:nth-child(… of S)` over 10,000 siblings with a comment between each two. An
/// element tested is charged for every test of its compound, an `of` test three steps, those a
/// failed test skips included; so one call costs at least that, and repeating a call stops at
/// the work limit after a bounded number of calls instead of running on. Both checks fail if
/// the `of` test were charged one step or none.
#[test]
fn nth_child_of_over_ten_thousand_siblings_stops_at_the_limit() {
    let dom = page(&format!(
        "<ul>{}</ul><p>x</p>",
        "<li class=\"k\">a</li><!-- c --><li>b</li><?pi x?>".repeat(5_000)
    ));
    let index = DocIndex::new(&dom);
    let (sel, ..) = ok("li:nth-child(2 of .k)");
    assert_eq!(select(&sel, &dom, &index).unwrap().len(), 1);
    // 10,000 elements, each charged 1 for `li` and 3 for the `of` test.
    assert!(index.work() >= 40_000, "{}", index.work());
    let before = index.work();
    let (sel, ..) = ok("li:nth-child(2 of :nth-child(odd of li:nth-last-child(n of *)))");
    assert_eq!(select(&sel, &dom, &index).unwrap().len(), 1);
    assert!(index.work() - before >= 40_000, "{}", index.work() - before);

    // No element passes the first test, so the 40 tests after it are charged but never run:
    // each call is cheap in time and charges 10,000 × (1 + 41 × 3) steps.
    let hostile = format!(
        "li:nth-child(2 of .zz){}",
        ":nth-child(2n+1 of .k, li:not(.k))".repeat(40)
    );
    let done = timed("hostile nth-child of", || {
        until_too_large(&dom, std::iter::repeat_n(hostile, 5_000))
    });
    const PER_CALL: u64 = 10_000 * (1 + 41 * 3);
    assert!(done as u64 <= MAX_SELECTOR_WORK / PER_CALL, "{done}");
}

/// The `i` and `s` flags on `class` and `id`, which are attributes like any other here (probed
/// in calibre 9.21, page `<p id="a" class="K">`, `<p id="B" class="j k">`, `<p id="c"
/// class="x">`).
#[test]
fn attribute_flags_on_class_and_id() {
    let dom = page(
        "<p id=\"a\" class=\"K\">x</p><p id=\"B\" class=\"j k\">y</p>\
         <p id=\"c\" class=\"x\">z</p>",
    );
    for (text, want) in [
        ("[class~=\"k\" i]", &["a", "B"][..]),
        ("[class~=\"k\"]", &["B"]),
        ("[id=\"A\" i]", &["a"]),
        ("[id=\"A\"]", &[]),
        ("[id=\"b\" i]", &["B"]),
        ("[class=\"k\" i]", &["a"]),
        ("[class|=\"K\" s]", &["a"]),
    ] {
        let (sel, _, spec) = ok(text);
        let got: Vec<String> = run(&sel, &dom)
            .into_iter()
            .map(|n| probe_name(&dom, n))
            .collect();
        assert_eq!(got, want, "{text}");
        assert_eq!(spec, (0, 1, 0), "{text}");
    }
}

/// The names of `selector`'s matches on `dom`, as [`probe_name`] gives them.
fn names_on(dom: &Dom, selector: &str) -> Vec<String> {
    let (sel, ..) = ok(selector);
    run(&sel, dom)
        .into_iter()
        .map(|n| probe_name(dom, n))
        .collect()
}

/// Classes and ids as kgcss reads them (probed in calibre 9.21, the Task 1e-1 report): the first attribute whose local name is `class` or `id`, in any case
/// and namespace, and classes split on ASCII white space only. Attribute selectors still take
/// any attribute of the name.
#[test]
fn classes_and_ids_as_kgcss_reads_them() {
    let dom = page(
        "<div id=\"d\" xmlns:x=\"urn:x\"><p id=\"a\" class=\"a b\">1</p>\
         <p id=\"b\" class=\"a&#160;c\">2</p><p id=\"c\" Class=\"up\">3</p>\
         <p id=\"e\" CLASS=\"x\" class=\"y\">4</p><p id=\"f\" class=\"t&#9;u&#10;v&#13;z\">5</p>\
         <p id=\"g\" class=\"m&#x2003;n&#x85;o&#x2028;q\">6</p><p id=\"h\" ID=\"hid\">7</p>\
         <p id=\"i\" x:class=\"nc\">8</p><p x:id=\"nid\" id=\"j\">9</p>\
         <p id=\"k\" x:class=\"q\" class=\"r\">10</p></div>",
    );
    for (text, want) in [
        (".a", &["a"][..]),
        (".c", &[]),
        (".up", &["c"]),
        (".UP", &["c"]),
        (".x", &["e"]),
        (".y", &[]),
        (".v", &["f"]),
        (".z", &["f"]),
        (".m", &[]),
        (".n", &[]),
        (".o", &[]),
        (".nc", &["i"]),
        (".q", &["k"]),
        (".r", &[]),
        ("#h", &["h"]),
        ("#hid", &[]),
        ("#nid", &["j"]),
        ("[class~=c]", &[]),
        ("[class~=v]", &["f"]),
        ("[class~=n]", &[]),
        ("[class=y]", &["e"]),
        ("[CLASS=x]", &["e"]),
        ("[ID=hid]", &["h"]),
        ("[class=up]", &["c"]),
    ] {
        assert_eq!(names_on(&dom, text), want, "{text}");
    }
}

/// Escapes as kgcss reads them (probed in calibre 9.21, the Task 1e-1 report): zero, a surrogate
/// and a code point past U+10FFFF are U+FFFD; the sheet keeps an escape as written, so `.\31 x`
/// is class `1x`.
#[test]
fn escapes_as_kgcss_reads_them() {
    let dom = page("<p id=\"r\" class=\"1x\" title=\"\u{fffd}\">x</p><p id=\"s\">y</p>");
    for text in [
        "[title=\"\\0\"]",
        "[title=\"\\D800\"]",
        "[title=\"\\110000\"]",
        "[title=\\D800]",
    ] {
        assert_eq!(names_on(&dom, text), ["r"], "{text}");
    }
    let sheet = parse_sheet(".\\31 x { a: 1 }", Origin::Book, "", 0, &mut |_| None).unwrap();
    let written = &sheet.rules[0].selector;
    assert_eq!(written, ".\\31 x");
    assert_eq!(names_on(&dom, written), ["r"]);
}

/// Comments in selectors as kgcss reads them (probed in calibre 9.21, the Task 1e-1 report): a
/// comment parts tokens and is not white space.
#[test]
fn comments_as_kgcss_reads_them() {
    let dom = page("<div id=\"d1\" class=\"a\"><p id=\"p1\" class=\"a b\" title=\"x\">x</p></div>");
    for (text, want) in [
        ("p:nth-child(1/**/)", &["p1"][..]),
        ("p/**/.a", &["p1"]),
        (".a /**/ .b", &["p1"]),
        ("[title /**/=/**/ x /**/]", &["p1"]),
        ("#p1/**/.a", &["p1"]),
        ("p:nth-child(/**/ odd /**/)", &["p1"]),
        ("x|p/**/.a", &["p1"]),
        (":not(/**/ .b /**/) > p", &["p1"]),
    ] {
        assert_eq!(names_on(&dom, text), want, "{text}");
    }
    assert!(matches!(
        parse_selector("p:nth-child(2/**/n+1)"),
        Parsed::Dropped
    ));
}

/// `:lang()` as kgcss reads it (probed in calibre 9.21, the Task 1e-1 report): `xml:lang`
/// before `lang` wherever each is written, the first `lang` in any case, an empty value giving
/// no language to the element and those inside it; ranges by RFC 4647's extended filtering.
#[test]
fn lang_as_kgcss_reads_it() {
    let dom = page(
        "<div id=\"d\" lang=\"de-AT-1901\"><p id=\"e0\" lang=\"\">a</p>\
         <p id=\"x1\" xml:lang=\"fr\">b</p><p id=\"b1\" lang=\"en\" xml:lang=\"fr\">c</p>\
         <p id=\"b2\" xml:lang=\"fr\" lang=\"en\">d</p><p id=\"u1\" lang=\"EN-us\">e</p>\
         <p id=\"k1\" lang=\"x-klingon-foo\">f</p><p id=\"s1\" lang=\"de-x-foo\">g</p>\
         <p id=\"s2\" lang=\"de-Latn-AT\">h</p><p id=\"z1\" lang=\"zh-Hant-TW\">i</p>\
         <p id=\"i1\" lang=\"i-klingon\">j</p><p id=\"w1\" lang=\" en\">k</p>\
         <p id=\"w2\" lang=\"en_US\">l</p><p id=\"e1\" xml:lang=\"\">m</p>\
         <p id=\"n1\">n<span id=\"sp\">o</span></p><p id=\"c1\" lang=\"de-a-b\">p</p>\
         <p id=\"up\" LANG=\"it\">q</p><p id=\"st\" lang=\"*\">r</p>\
         <p id=\"dd\" lang=\"de--AT\">s</p><p id=\"mx\" Lang=\"de\" lang=\"it\">t</p>\
         <div id=\"j0\" xml:lang=\"\" lang=\"de\"><p id=\"j1\">u</p></div></div>",
    );
    let all_de = ["d", "s1", "s2", "n1", "sp", "c1", "dd", "mx"];
    for (text, want) in [
        (":lang(de)", &all_de[..]),
        (":lang(DE)", &all_de),
        ("p:lang(\"de\")", &["s1", "s2", "n1", "c1", "dd", "mx"]),
        (":lang(de-at)", &["d", "s2", "n1", "sp", "dd"]),
        (":lang(de-1901)", &["d", "n1", "sp"]),
        (":lang(de-AT-1901)", &["d", "n1", "sp"]),
        (":lang(de-1901-AT)", &[]),
        (":lang(de-a)", &["c1"]),
        (":lang(de-b)", &[]),
        (":lang(de-)", &[]),
        (":lang(de--AT)", &[]),
        (":lang(\"\")", &[]),
        (":lang(\"*-AT\")", &["d", "s2", "n1", "sp", "dd"]),
        (":lang(\\*-AT)", &["d", "s2", "n1", "sp", "dd"]),
        (":lang(\"de-*-AT\")", &["d", "s2", "n1", "sp", "dd"]),
        (":lang(\"*-x\")", &["s1"]),
        (":lang(fr)", &["x1", "b1", "b2"]),
        (":lang(en)", &["u1"]),
        (":lang(en_us)", &["w2"]),
        (":lang(\" en\")", &["w1"]),
        (":lang(x-klingon)", &["k1"]),
        (":lang(i)", &["i1"]),
        (":lang(de-foo)", &[]),
        (":lang(de-x-foo)", &["s1"]),
        (":lang(zh-TW)", &["z1"]),
        (":lang(it)", &["up"]),
        (":lang(de-AT-x)", &[]),
        (":lang(fr, en)", &["x1", "b1", "b2", "u1"]),
        (":lang( it ,\"de-b\", it)", &["up"]),
    ] {
        assert_eq!(names_on(&dom, text), want, "{text}");
    }
    // Every element with a language: not `e0`, `e1`, `j0` and `j1` inside it.
    assert_eq!(names_on(&dom, ":lang(\"*\")").len(), 19);
}

/// A `:lang()` test is charged, before it is worked out, for the subtags of its ranges and for
/// every range times the subtags of the tag: a selector of 10,000 ranges against a tag of 20,001
/// subtags passes the work limit on its first element, without walking the tag 10,000 times;
/// a range of 32,000 `*` subtags is charged for each element it is tested on.
#[test]
fn lang_ranges_are_charged_before_the_walk() {
    let tag = vec!["s"; 20_001].join("-");
    let dom = page(&format!("<p lang=\"{tag}\">x</p>"));
    let index = DocIndex::new(&dom);
    let (sel, ..) = ok(":lang(s-q, s-q)");
    assert!(select(&sel, &dom, &index).unwrap().is_empty());
    assert!(index.work() >= 2 * 20_001, "{}", index.work());
    let ranges = vec!["s-q"; 10_000].join(",");
    let (sel, ..) = ok(&format!(":lang({ranges})"));
    let index = DocIndex::new(&dom);
    let got = timed("10,000 ranges", || select(&sel, &dom, &index));
    assert_eq!(got, Err(TooLarge));
    // 64 KB of `*-` before `zz`: 32,001 subtags walked for each element's own language.
    let range = format!("\"{}zz\"", "*-".repeat(32_000));
    let (sel, ..) = ok(&format!(":lang({range})"));
    let dom = page(&"<p lang=\"de\">x</p>".repeat(300));
    let index = DocIndex::new(&dom);
    let got = timed("32,000 stars on 300 elements", || {
        select(&sel, &dom, &index)
    });
    assert!(got.unwrap().is_empty());
    assert!(index.work() >= 300 * 32_001, "{}", index.work());
    // So the same selector on 20,000 such elements passes the limit.
    const { assert!(20_000 * 32_001 > MAX_SELECTOR_WORK) };
}

#[test]
fn specificity_cases() {
    // From kgcss 1.5.0 inside calibre 9.21 (`Selector.specificity`).
    for (text, want) in [
        ("*", (0, 0, 0)),
        ("svg|svg", (0, 0, 1)),
        (":where(#a)", (0, 0, 0)),
        (":not(#x)", (1, 0, 0)),
        (":not(p, #a)", (1, 0, 0)),
        (":not(:not(#a))", (1, 0, 0)),
        (":not(p .a)", (0, 1, 1)),
        (":is(#a, p)", (1, 0, 0)),
        (":is(a b c d, .x)", (0, 1, 0)),
        (":is(.a .b .c, .d #e)", (1, 1, 0)),
        (":has(> p .a)", (0, 1, 1)),
        (":has(.a, p p p)", (0, 1, 0)),
        ("p:not(.a):not(.b)", (0, 2, 1)),
        (":nth-child(2n+1)", (0, 1, 0)),
        ("p:lang(fr)", (0, 1, 1)),
        ("p:hover", (0, 1, 1)),
        ("p::first-letter", (0, 0, 2)),
        ("p:first-line", (0, 0, 2)),
        (":before", (0, 0, 1)),
        // A branch with a pseudo-element does not read, and is not counted.
        (":is(p::before, li)", (0, 0, 1)),
        ("p::before:hover", (0, 1, 2)),
        (":where(p::before)", (0, 0, 0)),
        (":is(p:hover, li)", (0, 1, 1)),
        (":first-child:root", (0, 2, 0)),
        // The pseudo-class as one class plus the most specific selector of the `of` list.
        ("li:nth-child(2n+1 of li)", (0, 1, 2)),
        (":nth-last-child(1 of span)", (0, 1, 1)),
        (":nth-child(2 of li span)", (0, 1, 2)),
        (":nth-last-child(2 of #a, .b c)", (1, 1, 0)),
        (":nth-child(1 of :where(#a))", (0, 1, 0)),
        (":nth-last-child(1 of :is(#a, p))", (1, 1, 0)),
        // `:matches()` is `:is()`.
        (":matches(p)", (0, 0, 1)),
        ("a > b + c ~ d", (0, 0, 4)),
    ] {
        assert_eq!(ok(text).2, want, "{text}");
    }
}

#[test]
fn hover_rule_reports_pseudo_and_matches_all_p() {
    let dom = page("<p>a</p><div><p>b</p></div><span>c</span>");
    let (sel, pseudo, spec) = ok("p:hover");
    assert_eq!(pseudo, Some("hover"));
    assert_eq!(spec, (0, 1, 1));
    let all_p: Vec<_> = dom.descendants().filter(|&n| dom.tag(n) == "p").collect();
    assert_eq!(run(&sel, &dom), all_p);
    // The first of INAPPROPRIATE_PSEUDO_CLASSES in the selector as kgcss reads it, nested ones
    // included (calibre 9.21's `inappropriate_pseudo`); an attribute value is not one.
    assert_eq!(ok("a:not(:hover)").1, Some("hover"));
    assert_eq!(ok(":not(:hover):focus").1, Some("hover"));
    assert_eq!(ok("a:focus > b:hover").1, Some("focus"));
    assert_eq!(ok("p::before:hover").1, Some("before"));
    assert_eq!(ok("p:first-line:hover").1, Some("first-line"));
    assert_eq!(ok(":is(:focus, :hover):active").1, Some("focus"));
    assert_eq!(ok(":is(#1x, :hover)").1, Some("hover"));
    assert_eq!(ok("P:HOVER").1, Some("hover"));
    assert_eq!(ok("[title=\":visited\"]").1, None);
    assert_eq!(ok(".x:focus-within").1, Some("focus-within"));
    assert_eq!(ok("p:first-child").1, None);
}

#[test]
fn marker_rule_is_dropped() {
    for text in [
        "li::marker",
        "p::selection",
        "p::foo(2)",
        "p:foo",
        "p:foo(x)",
        ":not(::before)",
        ":has(:has(b))",
        "p:lang(en fr)",
        "p:lang(en,)",
        "p:lang()",
        "p:lang(1)",
        "p:descendant(x)",
        "p:first_child",
        "p:root()",
        "p::before.a",
        "p::before > li",
        ":not(p::before)",
        "#1x",
        "[title!=x]",
        "[*|=b]",
        // kgcss refuses a pseudo-element outside INAPPROPRIATE_PSEUDO_CLASSES.
        "p::first-child",
        "::root",
        "p::empty",
        "",
        "p >",
    ] {
        assert!(matches!(parse_selector(text), Parsed::Dropped), "{text:?}");
    }
}

/// 254 nested divs under `<body>` (the deepest tree `dom::parse` keeps), the innermost holding
/// `wide` paragraphs with a span each: about 2 × `wide` elements.
fn deep_and_wide(wide: usize) -> Dom {
    let leaves = "<p class=\"k\"><span>x</span></p>".repeat(wide);
    page(&format!(
        "{}{leaves}{}<p>tail</p>",
        "<div>".repeat(253),
        "</div>".repeat(253)
    ))
}

#[test]
fn has_over_a_deep_tree_finishes() {
    let dom = deep_and_wide(50_000);
    assert!(dom.descendants().count() > 100_000);
    for (text, want) in [
        ("div:has(p)", 253),
        ("div:has(> p span)", 1),
        ("div:has(div div div p > span)", 250),
        ("p:has(~ p)", 49_999),
        ("div:has(+ p)", 1),
        (":has(span:not(:has(i)))", 0),
    ] {
        let got = match parse_selector(text) {
            Parsed::Ok { selector, .. } => timed(text, || run(&selector, &dom)).len(),
            Parsed::Dropped => 0,
        };
        assert_eq!(got, want, "{text}");
    }
    for text in [
        "div div div div div div p span",
        "body div > div div > div p > span",
        "div ~ p",
        "p + p + p + p",
        "div:not(:has(p)) span",
        ":is(div div p, span) span",
    ] {
        let (sel, ..) = ok(text);
        timed(text, || run(&sel, &dom));
    }
}

#[test]
fn nth_over_a_hundred_thousand_siblings_finishes() {
    let dom = page(&format!(
        "<ul>{}</ul>",
        "<li class=\"k\">a</li><li>b</li>".repeat(50_000)
    ));
    for (text, want) in [
        ("li:nth-child(2n+1)", 50_000),
        ("li:nth-last-child(3)", 1),
        ("li:nth-of-type(odd)", 50_000),
        ("li:nth-last-of-type(-n+10)", 10),
        ("li:last-of-type", 1),
        ("li:only-of-type", 0),
        ("li:first-child", 1),
        ("li:nth-child(2 of .k)", 1),
        ("li:nth-last-child(odd of .k)", 25_000),
        ("li:nth-child(n of :nth-child(n of .k))", 50_000),
        ("li + li ~ li", 99_998),
        ("li.x ~ li", 0),
        ("li:not(li.x ~ li)", 100_000),
        ("li:not(:nth-child(n of li.x))", 100_000),
    ] {
        let (sel, ..) = ok(text);
        assert_eq!(timed(text, || run(&sel, &dom)).len(), want, "{text}");
    }
}

#[test]
fn deep_nesting_is_dropped_without_overflow() {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let dom = page("<p>a</p><i>b</i>");
            // kgcss refuses a list nested past 32 levels; inside `:is()` and `:where()` that is
            // a branch left out, so the selector reads and matches nothing.
            for f in ["not", "is", "where", "has"] {
                // 5,000 levels: under `MAX_SELECTOR_BYTES` for every function.
                let text = format!("{}p{}", format!(":{f}(").repeat(5_000), ")".repeat(5_000));
                match timed(f, || parse_selector(&text)) {
                    Parsed::Ok { selector, .. } => {
                        assert!(f == "is" || f == "where", "{f}");
                        assert!(run(&selector, &dom).is_empty(), "{f}");
                    }
                    Parsed::Dropped => assert!(f == "not" || f == "has", "{f}"),
                }
            }
            let text = format!("{}p{}", ":is(".repeat(10_000), ")".repeat(9_999));
            assert!(matches!(parse_selector(&text), Parsed::Dropped));
            let text = format!(
                "li:nth-child({}1 of p{})",
                "1 of :nth-child(".repeat(5_000),
                ")".repeat(5_000)
            );
            assert!(matches!(parse_selector(&text), Parsed::Dropped));
            // 32 levels, the depth kgcss reads, match; 33 do not.
            let text = format!("{}p{}", ":not(:not(".repeat(16), "))".repeat(16));
            let (sel, ..) = ok(&text);
            assert_eq!(run(&sel, &dom).len(), 1);
            let text = format!(":not({}p{})", ":not(:not(".repeat(16), "))".repeat(16));
            assert!(matches!(parse_selector(&text), Parsed::Dropped));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn thousand_part_selector_is_dropped() {
    let parts = |n: usize| vec!["p"; n].join(" ");
    assert!(matches!(parse_selector(&parts(1_000)), Parsed::Dropped));
    assert!(matches!(parse_selector(&parts(257)), Parsed::Dropped));
    // Parts inside :is() count too.
    let text = format!(":is({}) p", parts(256));
    assert!(matches!(parse_selector(&text), Parsed::Dropped));
    let (sel, _, spec) = ok(&parts(256));
    assert_eq!(spec, (0, 0, 256));
    let dom = page(&format!("{}x{}", "<p>".repeat(200), "</p>".repeat(200)));
    assert!(timed("256 parts", || run(&sel, &dom)).is_empty());
    let (sel, ..) = ok(&parts(200));
    assert_eq!(run(&sel, &dom).len(), 1);
    // Parts of one compound count as well: Calibre stops with a RecursionError past about
    // 400 of them (probed with calibre-debug).
    assert!(matches!(
        parse_selector(&format!("p{}", ".a".repeat(256))),
        Parsed::Dropped
    ));
    let (sel, ..) = ok(&format!("p{}", ".a".repeat(255)));
    let dom = page(&"<p class=\"a\">x</p>".repeat(50_000));
    assert_eq!(timed("255 classes", || run(&sel, &dom)).len(), 50_000);
}

#[test]
fn selectors_matching_everything_finish() {
    let dom = deep_and_wide(50_000);
    let all = dom.descendants().count();
    for text in [
        "*",
        ":hover",
        "*:not(:has(b))",
        ":is(*, p, div)",
        "* *",
        ":lang(en)",
    ] {
        let (sel, ..) = ok(text);
        let got = timed(text, || run(&sel, &dom)).len();
        if text == ":lang(en)" {
            assert_eq!(got, 0, "no lang attribute");
        } else {
            assert!(got >= all - 1, "{text}: {got} of {all}");
        }
    }
}

/// 1,000 chapters of 100 elements: a `div` (classes `chapter` and `c<i>`, id `ch<i>`, and
/// `data-v<i % 100>`), an `h2`, and 49 paragraphs (class `p<j>`) holding a `span` each.
fn chapters() -> Dom {
    let mut body = String::new();
    for i in 0..1_000 {
        body.push_str(&format!(
            "<div class=\"chapter c{i}\" id=\"ch{i}\" data-v{}=\"x\"><h2>T</h2>",
            i % 100
        ));
        for j in 0..49 {
            body.push_str(&format!("<p class=\"p{j}\"><span>x</span></p>"));
        }
        body.push_str("</div>");
    }
    page(&body)
}

/// Selector `i` of the kinds books use: a class, a name and class, `a b`, `a > b`, `[attr]`.
fn realistic(i: usize) -> String {
    match i % 5 {
        0 => format!(".c{i}"),
        1 => format!("p.p{}", i % 50),
        2 => format!("div.c{i} span"),
        3 => format!("#ch{i} > h2"),
        _ => format!("[data-v{}]", i % 200),
    }
}

/// Matches `n` realistic selectors against [`chapters`] over one index: the matches, and the
/// work charged.
fn match_realistic(n: usize) -> (usize, u64) {
    let dom = chapters();
    assert!(dom.descendants().count() > 100_000);
    let sels: Vec<Selector> = (0..n).map(|i| ok(&realistic(i)).0).collect();
    let index = DocIndex::new(&dom);
    let found = timed("realistic selectors", || {
        sels.iter()
            .map(|sel| select(sel, &dom, &index).unwrap().len())
            .sum()
    });
    (found, index.work())
}

/// The work of matching every rule of a file: Calibre's user-agent rules and `rules`.
fn rules_work(dom: &Dom, rules: &[String]) -> u64 {
    let ua = read(&fixtures::kfxgen("cascade/ua_rules.json"));
    let ua = ua["rules"].as_array().unwrap().iter();
    let index = DocIndex::new(dom);
    for text in ua
        .map(|r| r[1].as_str().unwrap().to_owned())
        .chain(rules.iter().cloned())
    {
        if let Parsed::Ok { selector, .. } = parse_selector(&text) {
            select(&selector, dom, &index).unwrap();
        }
    }
    index.work()
}

/// A book of 20,000 elements as converters write them: chapters of headings, paragraphs of
/// generated classes holding emphasis, links and notes, lists, tables and quotations.
fn big_book() -> Dom {
    let mut body = String::new();
    for ch in 0..115 {
        body.push_str(&format!(
            "<div xmlns:epub=\"http://www.idpf.org/2007/ops\" class=\"chapter\" id=\"c{ch}\">\
             <h1 class=\"calibre{}\">Title</h1>",
            ch % 3
        ));
        for i in 0..40 {
            body.push_str(&format!(
                "<p class=\"calibre{}\">Text <em>a</em> <span class=\"s{}\">b</span> \
                 <a href=\"#n{i}\" epub:type=\"noteref\">1</a></p>",
                i % 30,
                i % 7
            ));
        }
        body.push_str("<blockquote><p class=\"q\">x</p></blockquote>");
        body.push_str("<ul><li>a</li><li>b</li><li><p>c</p></li></ul>");
        body.push_str("<table><tr><td>a</td><td>b</td></tr></table>");
        body.push_str("<aside epub:type=\"footnote\" id=\"n1\"><p>note</p></aside></div>");
    }
    let dom = page(&body);
    assert!((19_000..21_000).contains(&dom.descendants().count()));
    dom
}

/// 2,000 rules of the kinds books hold.
fn big_book_rules() -> Vec<String> {
    (0..2_000)
        .map(|i| match i % 20 {
            0 => format!(".calibre{}", i % 40),
            1 => format!("p.calibre{}", i % 40),
            2 => "p".to_owned(),
            3 => format!("span.s{}", i % 9),
            4 => ".chapter p".to_owned(),
            5 => "div > p".to_owned(),
            6 => "h1 + p".to_owned(),
            7 => "p + p".to_owned(),
            8 => "blockquote p".to_owned(),
            9 => "a:hover".to_owned(),
            10 => "li > p".to_owned(),
            11 => "[type~=footnote]".to_owned(),
            12 => "p:first-child".to_owned(),
            13 => "table td".to_owned(),
            14 => "p:first-letter".to_owned(),
            15 => format!("#c{} h1", i % 120),
            16 => ".chapter > h1 ~ p".to_owned(),
            17 => "em, i".to_owned(),
            18 => "a[href]".to_owned(),
            _ => "*".to_owned(),
        })
        .collect()
}

#[test]
fn real_books_stay_far_below_the_work_limit() {
    let mut largest = (0, String::new());
    for book in BOOKS {
        let dir = fixtures::kfxgen(&format!("cascade/{book}"));
        for entry in std::fs::read_dir(dir.join("rules")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let rules: Vec<String> = read(&path)["rules"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r[1].as_str().unwrap().to_owned())
                .collect();
            let dom =
                dom::parse(&std::fs::read(dir.join(format!("dom/{name}.xhtml"))).unwrap()).unwrap();
            let work = rules_work(&dom, &rules);
            if work > largest.0 {
                largest = (work, format!("{book}/{name}"));
            }
        }
    }
    let dom = big_book();
    let big = timed("2,000 rules", || rules_work(&dom, &big_book_rules()));
    eprintln!(
        "largest fixture file {}: {} steps; 2,000 rules × 20,000 elements: {big} steps",
        largest.1, largest.0
    );
    assert!(largest.0 < MAX_SELECTOR_WORK / 1_000, "{largest:?}");
    // About 12 million steps, 12% of the limit (a fifth here since the Task 8 review halved
    // the limit from 200 million).
    assert!(big < MAX_SELECTOR_WORK / 5, "{big}");
}

#[test]
fn five_thousand_realistic_selectors_use_the_index() {
    // A pass over every element for each selector would be 500 million tests, past the limit.
    let (found, work) = match_realistic(5_000);
    // .c<i> and div.c<i> span: 200 and 200 × 49 for i < 1,000; #ch<i> > h2: 200; p.p<k>:
    // 1,000 × 1,000; [data-v<k>]: 25 per k < 100 that is 4 mod 5, on 10 divs each.
    assert_eq!(found, 200 + 1_000_000 + 9_800 + 200 + 20 * 25 * 10);
    // p.p<k> is 1,000 selectors over 1,000 elements, two tests each.
    assert!(work < 3_000_000, "{work}");
}

/// Release build: `cargo test --release -p deckle-kfxgen --test it -- --ignored fifty_thousand`.
#[test]
#[ignore = "about a second in a release build, much longer in a debug one"]
fn fifty_thousand_realistic_selectors_finish() {
    let (found, work) = match_realistic(50_000);
    assert_eq!(found, 200 + 10_000_000 + 9_800 + 200 + 20 * 250 * 10);
    assert!(work < MAX_SELECTOR_WORK / 4, "{work}");
}

/// Matches `sels` over one index of `dom` until one gives [`TooLarge`]: how many matched
/// before it.
fn until_too_large(dom: &Dom, sels: impl Iterator<Item = String>) -> usize {
    let index = DocIndex::new(dom);
    let mut done = 0;
    for text in sels {
        let (sel, ..) = ok(&text);
        match select(&sel, dom, &index) {
            Ok(_) => done += 1,
            Err(TooLarge) => {
                // And every call after it.
                assert_eq!(select(&ok("p").0, dom, &index), Err(TooLarge));
                return done;
            }
        }
    }
    panic!("never too large: {} steps", index.work());
}

#[test]
fn worst_case_selectors_are_charged() {
    // 256 steps an element for 255 classes; every element a step for each of 256 compounds.
    let dom = page(&"<p class=\"a\">x</p>".repeat(10_000));
    let index = DocIndex::new(&dom);
    let (sel, ..) = ok(&format!("p{}", ".a".repeat(255)));
    assert_eq!(select(&sel, &dom, &index).unwrap().len(), 10_000);
    assert!(index.work() >= 256 * 10_000, "{}", index.work());
    let dom = deep_and_wide(2_000);
    let index = DocIndex::new(&dom);
    let (sel, ..) = ok(&vec!["*"; 256].join(" "));
    // The paragraphs and spans, 256 and 257 levels down.
    assert_eq!(select(&sel, &dom, &index).unwrap().len(), 4_000);
    assert!(index.work() > 250 * 4_000, "{}", index.work());
    // So at most this many such selectors run on a document of 100,000 elements.
    const { assert!(MAX_SELECTOR_WORK / (256 * 100_000) < 10) };
}

/// Release build: `cargo test --release -p deckle-kfxgen --test it -- --ignored worst_case`.
#[test]
#[ignore = "about two seconds in a release build, much longer in a debug one"]
fn worst_case_selectors_are_refused() {
    // 255 classes on 100,000 elements, and 256 compounds each over the deep tree's 100,000:
    // about 25 million steps a selector.
    let dom = page(&"<p class=\"a\">x</p>".repeat(100_000));
    let classes = format!("p{}", ".a".repeat(255));
    let done = timed("255 classes", || {
        until_too_large(&dom, std::iter::repeat_n(classes, 50_000))
    });
    assert!(done < 50, "{done}");
    let dom = deep_and_wide(50_000);
    let stars = vec!["*"; 256].join(" ");
    let done = timed("256 compounds", || {
        until_too_large(&dom, std::iter::repeat_n(stars, 50_000))
    });
    assert!(done < 50, "{done}");
}

/// How long each kind of work takes per step, to size [`MAX_SELECTOR_WORK`]: run in a release
/// build with `cargo test --release -p deckle-kfxgen --test it -- --ignored --nocapture
/// selector_work_rates`.
#[test]
#[ignore = "a measurement, for a release build"]
fn selector_work_rates() {
    let classes = page(&"<p class=\"a\" title=\"Ab\">x</p>".repeat(100_000));
    let deep = deep_and_wide(50_000);
    let long = page(&format!("<p title=\"{}\">x</p>", "Ab".repeat(1_000)).repeat(10_000));
    let cases: [(&str, &Dom, String); 8] = [
        ("255 classes", &classes, format!("p{}", ".a".repeat(255))),
        (
            "255 attribute tests",
            &classes,
            format!("p{}", "[title=Ab]".repeat(255)),
        ),
        (
            "127 :not()",
            &classes,
            format!("p{}", ":not(.b)".repeat(127)),
        ),
        ("256 compounds", &deep, vec!["*"; 256].join(" ")),
        ("256 child compounds", &deep, vec!["*"; 256].join(" > ")),
        (
            "127 :has()",
            &deep,
            format!("*{}", ":has(span)".repeat(127)),
        ),
        ("*= i on long values", &long, "[title*=b i]".repeat(100)),
        (
            "127 :nth-child(of)",
            &classes,
            format!("p{}", ":nth-child(2n+1 of .a)".repeat(127)),
        ),
    ];
    for (what, dom, text) in cases {
        let (sel, ..) = ok(&text);
        let index = DocIndex::new(dom);
        let start = Instant::now();
        let mut runs = 0;
        while select(&sel, dom, &index).is_ok() {
            runs += 1;
        }
        let took = start.elapsed();
        eprintln!(
            "{what}: {runs} selectors, {} steps a selector, {took:?} to the limit, {:.2} ns a step",
            index.work() / (runs + 1),
            took.as_nanos() as f64 / index.work() as f64
        );
    }
}

#[test]
fn long_selector_is_dropped_unread() {
    let text = format!(".{}", "a".repeat(1 << 20));
    assert!(matches!(
        timed("1 MB", || parse_selector(&text)),
        Parsed::Dropped
    ));
    let text = format!(".{}", "a".repeat(64 * 1024 - 1));
    assert!(matches!(parse_selector(&text), Parsed::Ok { .. }));
    let text = format!(".{}", "a".repeat(64 * 1024));
    assert!(matches!(parse_selector(&text), Parsed::Dropped));
}

#[test]
fn long_attribute_values_are_read_once() {
    // A value of 30,000 bytes, in the selector, is looked at when the selector is read, not
    // again for each element.
    let dom = page(&"<p title=\"a b\" lang=\"x\">x</p>".repeat(100_000));
    let big = "x".repeat(30_000);
    let spaced = format!("{big} {big}");
    for (text, want) in [
        (format!("[title~=\"{spaced}\"]"), 0),
        (format!("[title~=\"{big}\"]"), 0),
        (format!("[title~=\"{big}\" i]"), 0),
        (format!("[title=\"{big}\" i]"), 0),
        (format!("[title*=\"{big}\" i]"), 0),
        (format!("[title^=\"{big}\" i]"), 0),
        ("[title~=\"A\" i]".to_owned(), 100_000),
        ("[title~=\"a b\"]".to_owned(), 0),
        ("[title~=\"\"]".to_owned(), 0),
        ("[title=\"A B\" i]".to_owned(), 100_000),
        ("[title|=\"A\" i]".to_owned(), 0),
        ("[title$=\" B\" i]".to_owned(), 100_000),
        ("[title*=\"A \" i]".to_owned(), 100_000),
    ] {
        let (sel, ..) = ok(&text);
        assert_eq!(
            timed("long value", || run(&sel, &dom)).len(),
            want,
            "{}",
            &text[..text.len().min(40)]
        );
    }
}

#[test]
fn lang_with_many_subtags_finishes() {
    // A tag of 2,001 subtags on 20,001 elements: each test walks the subtags once, in order.
    let lang = (0..2_000)
        .map(|i| format!("s{i}"))
        .collect::<Vec<_>>()
        .join("-");
    let dom = page(&format!(
        "<div lang=\"de-{lang}\">{}</div>",
        "<p>x</p>".repeat(20_000)
    ));
    for (text, want) in [
        (":lang(de-s5-s1999)", 20_001),
        (":lang(de-s1999-s5)", 0),
        (":lang(de)", 20_001),
        (":lang(s5)", 0),
    ] {
        let (sel, ..) = ok(text);
        assert_eq!(timed(text, || run(&sel, &dom)).len(), want, "{text}");
    }
}
