// SPDX-License-Identifier: GPL-3.0-only
//! `deep_nesting` (kfxgen `3641f3d`), which the walks over every source set aside
//! ([`crate::support::SET_ASIDE`]): the comparisons they make, on a thread with a large stack,
//! of the book as Calibre hands it to kfxgen (the cascade, resolver, inline, block, per-file
//! loop, model and KFX ones; not `css_sheet.rs`'s of each stylesheet). Its 300-level file is cut
//! at 256 levels by Calibre's parser and refused by the port's reader, so the book read here has
//! that file cut where Calibre cuts it ([`as_calibre_cuts_it`]).

use std::path::{Path, PathBuf};

use deckle_kfx::epub_zip::EpubReader;
use deckle_kfx::fixtures;
use deckle_kfxgen::book::{Book, read_book};
use deckle_kfxgen::convert::{ConvertOptions, TextBudget, convert, flatten_deep_nesting};
use deckle_kfxgen::dom::Dom;
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;

use crate::convert_blocks::compare_blocks;
use crate::convert_book::{Kfx, args_diff, book_of_pages, check_kfx};
use crate::convert_chapters::compare_per_file_loop;
use crate::convert_inline::{InlineCounts, compare_inline};
use crate::convert_resolver::{ResolverCounts, compare_resolver, page};
use crate::support::{Dump, Tally, allowed, check_book};

/// The stack the tests here run on: a debug build's reader recurses about 10 KB a level in
/// roxmltree, past a test thread's 2 MiB at about 133 levels.
const STACK: usize = 64 << 20;

/// `f()` on a thread of [`STACK`] bytes.
pub(crate) fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The opening `<div>`s of `d300.xhtml` Calibre keeps: 256 levels with `<html>` as 1.
const KEPT_DIVS: usize = 254;

/// A copy of `deep_nesting.epub` in `dir` whose `d300.xhtml` ends where Calibre's tree of it
/// ends (`cascade/deep_nesting/dom/001.xhtml`): after the 254th `<div>`, which is empty, every
/// `<div>` closed and the body with it; the words below and after them gone.
pub(crate) fn as_calibre_cuts_it(dir: &Path) -> PathBuf {
    let source = fixtures::kfxgen("sources/deep_nesting.epub");
    let mut zip = EpubReader::open(&source).unwrap();
    let mut names = zip.names();
    names.sort_by_key(|n| n != "mimetype");
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for name in names {
        let mut bytes = zip.read_bytes(&name).unwrap();
        if name == "OEBPS/d300.xhtml" {
            let page = String::from_utf8(bytes).unwrap();
            let cut = page.match_indices("<div>").nth(KEPT_DIVS).unwrap().0;
            bytes = format!(
                "{}{}</body></html>\n",
                &page[..cut],
                "</div>".repeat(KEPT_DIVS)
            )
            .into_bytes();
        }
        files.push((name, bytes));
    }
    let entries: Vec<(&str, &[u8], u64)> = (files.iter())
        .map(|(n, b)| (n.as_str(), b.as_slice(), b.len() as u64))
        .collect();
    let path = dir.join("deep_nesting.epub");
    std::fs::write(&path, fixtures::stored_zip(&entries)).unwrap();
    path
}

/// The port's reader refuses the 300-level file, where Calibre cuts it at 256 levels.
#[test]
fn the_300_level_file_is_refused() {
    let got = on_big_stack(|| {
        read_book(&fixtures::kfxgen("sources/deep_nesting.epub"))
            .err()
            .map(|e| e.to_string())
    });
    assert_eq!(
        got.as_deref(),
        Some("OEBPS/d300.xhtml: this file is nested more than 256 levels deep")
    );
}

/// `convert` of the book as Calibre hands it to kfxgen gives kfxgen's model, and the generator
/// kfxgen's KFX from it, byte for byte.
#[test]
fn the_model_and_kfx_are_kfxgens() {
    let failures = on_big_stack(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = as_calibre_cuts_it(dir.path());
        let got = convert(&path, &ConvertOptions::default()).unwrap();
        let models = fixtures::kfxgen("models/deep_nesting");
        let want = load_model(&models).unwrap();
        let mut failures = args_diff(&got.model.args, &want.args, &path);
        // kfxgen's warnings, its counts worked out by hand from the two files.
        for warned in [
            "  OEBPS/d201.xhtml: nested 203 levels deep; 99 plain wrappers past 100 levels \
             unwrapped, their own styles lost",
            "  OEBPS/d300.xhtml: nested 255 levels deep; 154 plain wrappers past 100 levels \
             unwrapped, their own styles lost",
        ] {
            if !got.warnings.iter().any(|w| w == warned) {
                failures.push(format!("no warning {warned:?} in {:?}", got.warnings));
            }
        }
        match check_kfx(&got.model, &want, &models) {
            Ok(Kfx::Identical) => {}
            other => failures.push(format!("KFX: {other:?}")),
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The book as Calibre hands it to kfxgen, read.
fn cut_book() -> Book {
    let dir = tempfile::tempdir().unwrap();
    read_book(&as_calibre_cuts_it(dir.path())).unwrap()
}

/// The book view, element tree, declared styles and computed values against the cascade dump,
/// as `book.rs` compares every other book's.
#[test]
fn the_cascade_matches_the_dump() {
    let tally = on_big_stack(|| {
        let mut tally = Tally::default();
        check_book(&cut_book(), &Dump::fixture("deep_nesting"), &mut tally);
        tally
    });
    tally.assert_clean(&allowed());
    assert_eq!((tally.files, tally.elements), (3, 488));
}

/// Every element's resolved style and block style, before kfxgen's unwrapping, against the
/// resolver dump.
#[test]
fn the_resolver_matches_the_dump() {
    let (failures, counts) = on_big_stack(|| {
        let mut failures = Vec::new();
        let mut counts = ResolverCounts::default();
        compare_resolver("deep_nesting", &cut_book(), &mut counts, &mut failures);
        (failures, counts)
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((counts.files, counts.elements), (3, 488));
}

/// Each paragraph's runs, walked in the unwrapped tree, against the inline dump.
#[test]
fn the_runs_match_the_dump() {
    let (failures, counts) = on_big_stack(|| {
        let mut failures = Vec::new();
        let mut counts = InlineCounts::default();
        compare_inline("deep_nesting", &mut cut_book(), &mut counts, &mut failures);
        (failures, counts)
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((counts.files, counts.calls), (3, 9));
}

/// Each file's blocks, walked in the unwrapped tree, against the block dump.
#[test]
fn the_blocks_match_the_dump() {
    let failures = on_big_stack(|| {
        let mut failures = Vec::new();
        compare_blocks("deep_nesting", &mut cut_book(), &mut failures);
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The per-file loop, unwrapping as it goes, against what kfxgen handed assembly.
#[test]
fn the_per_file_loop_matches_the_dump() {
    let (failures, second) = on_big_stack(|| {
        let mut failures = Vec::new();
        let second = compare_per_file_loop("deep_nesting", &mut cut_book(), &mut failures);
        (failures, second)
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(second, 0);
}

/// The bodies of [`the_tree_left_is_kfxgens`]: kfxgen 3641f3d's own unit test's shapes under
/// 230 `<div>`s, and chains of other kinds.
fn shapes() -> Vec<(&'static str, String)> {
    const D: usize = 230;
    let chain = |body: &str, n: usize, open: &str| {
        format!("{}{body}{}", open.repeat(n), "</div>".repeat(n))
    };
    let mut cases: Vec<(&str, String)> = [
        ("divs", "<div>Alpha</div><div>Beta</div>"),
        ("list", "<ul><li>One</li><li>Two</li></ul>"),
        ("definitions", "<dl><dt>Term</dt><dd>Meaning</dd></dl>"),
        (
            "cells",
            "<table><tr><td>CellA</td><td>CellB</td></tr></table>",
        ),
        ("rule", "<p>Before</p><hr/><p>After</p><br/>"),
        (
            "inline-beside",
            "<div><span>InA</span></div><span>InC</span>",
        ),
        (
            "inline-in-wrapper",
            "<div><div><span>InA</span></div><span>InC</span></div>",
        ),
        ("words-beside", "<div><p>Inner</p></div>Loose words"),
        (
            "display-none",
            r#"<div class="h"><p>HIDDENONE</p></div><p>Shown.</p>"#,
        ),
        (
            "hidden-chain",
            r#"<div class="h"><div><p>HIDDENTWO</p></div></div><p>Shown.</p>"#,
        ),
        (
            "script",
            "<script>var SCRIPTWORD = 1;</script><p>Shown.</p>",
        ),
        ("ruby", "<p><ruby>Kan<rt>kan</rt>ji<rt>ji</rt></ruby></p>"),
        ("empty", "<div></div><p>Shown.</p>"),
        (
            "inline-words-beside",
            "<div><span>InA</span></div>Loose words",
        ),
        (
            "hidden-alone",
            r#"<div><div class="h"><p>HIDDENTHREE</p></div></div><p>Shown.</p>"#,
        ),
        ("chain", "<p>DEEPWORD here.</p>"),
        (
            "id",
            r##"<div id="target"><p>P <a href="#x">link</a></p></div>"##,
        ),
    ]
    .into_iter()
    .map(|(name, body)| (name, chain(body, D, "<div>")))
    .collect();
    let words: String = (0..D)
        .map(|i| match i % 50 {
            0 => format!("<div>a{i} "),
            _ => "<div>".to_owned(),
        })
        .chain(["<p>mid</p>".to_owned()])
        .chain((0..D).rev().map(|i| match i % 50 {
            0 => format!("</div>z{i} "),
            _ => "</div>".to_owned(),
        }))
        .collect();
    let math = format!(
        r#"<p><math xmlns="http://www.w3.org/1998/Math/MathML">{}<mn>1</mn>{}</math></p>"#,
        "<mrow>".repeat(240),
        "</mrow>".repeat(240)
    );
    cases.extend([
        (
            "spaces",
            format!("{}<p>W</p>{}", " <div> \n".repeat(D), " </div>\n".repeat(D)),
        ),
        (
            "comments",
            format!(
                "{}<p>W</p>{}",
                "<div><!--c-->".repeat(D),
                "</div>".repeat(D)
            ),
        ),
        ("words", words),
        (
            "within",
            chain(
                r#"<div>Alpha</div><div class="h">Hidden</div><p id="x">W.</p>"#,
                190,
                "<div>",
            ),
        ),
        ("math", math),
        (
            "lists",
            format!("{}W.{}", "<ul><li>".repeat(120), "</li></ul>".repeat(120)),
        ),
        ("borders", chain("<p>W.</p>", D, r#"<div class="b">"#)),
        (
            "margin",
            format!(
                r#"{}<div class="m">{}<p>W.</p>{}"#,
                "<div>".repeat(150),
                "<div>".repeat(79),
                "</div>".repeat(230)
            ),
        ),
        (
            "nothing",
            format!(
                "{}<ol>{}<li>W</li>{}</ol>{}",
                "<div>".repeat(99),
                "<li><ol>".repeat(60),
                "</ol></li>".repeat(60),
                "</div>".repeat(99)
            ),
        ),
        (
            "spans",
            format!("<p>{}W{}</p>", "<span>".repeat(D), "</span>".repeat(D)),
        ),
        (
            "fill",
            chain(r#"<div class="f"><p>W.</p></div>"#, D, "<div>"),
        ),
        (
            "padding",
            chain(r#"<div class="pd"><p>W.</p></div>"#, D, "<div>"),
        ),
        // Deepest at 200 levels (`<html>` at 0), left alone; at 201, unwrapped.
        ("depth200", chain("<p>W</p>", 198, "<div>")),
        ("depth201", chain("<p>W</p>", 199, "<div>")),
        (
            "hidden-attr",
            chain(
                r#"<div><div hidden=""><p>HIDDENFOUR</p></div></div><p>Shown.</p>"#,
                D,
                "<div>",
            ),
        ),
        (
            "landmarks",
            chain(
                r#"<div><div xmlns:epub="http://www.idpf.org/2007/ops" epub:type="landmarks"><p>HIDDENFIVE</p></div></div><p>Shown.</p>"#,
                D,
                "<div>",
            ),
        ),
    ]);
    cases
}

/// A shape's name, kfxgen's warning (depth, unwrapped), and the length and hash of its tree.
type Kfxgens = (&'static str, Option<(usize, usize)>, usize, u64);

/// What kfxgen 3641f3d's `_flatten_deep_nesting`, run by name on each of [`shapes`] with a
/// resolver giving `.h` `display: none`, `.m` a margin, `.b` a border, `.f` a fill and `.pd` a
/// padding (in `padding-sides` only, as kfxgen's resolver gives it), warned (depth,
/// unwrapped) and left: the body written as tags, ids, text and tails, runs of `<div>` and
/// `</div>` counted, its length and FNV-1a hash.
const KFXGENS: [Kfxgens; 33] = [
    ("divs", Some((232, 131)), 52, 0xf20531d4d766d4d4),
    ("list", Some((233, 131)), 63, 0x752ebb553b55980a),
    ("definitions", Some((233, 131)), 68, 0xfe6234d77484296f),
    ("cells", Some((234, 131)), 82, 0xa98c1d7fa50ef35e),
    ("rule", Some((232, 131)), 73, 0xfe7bf872d7575250),
    ("inline-beside", Some((233, 131)), 69, 0xea6392a8fd4517c4),
    (
        "inline-in-wrapper",
        Some((234, 132)),
        69,
        0xea6392a8fd4517c4,
    ),
    ("words-beside", Some((233, 130)), 61, 0x78802dbb252589ca),
    ("display-none", Some((233, 131)), 66, 0xa21efb31ad6a8427),
    ("hidden-chain", Some((234, 132)), 66, 0x6251cba5b33c5c51),
    ("script", Some((232, 131)), 79, 0x302686516c958f75),
    ("ruby", Some((234, 131)), 78, 0x51b427e3cf163fe5),
    ("empty", Some((232, 131)), 50, 0x1172a6e622ea09c8),
    (
        "inline-words-beside",
        Some((233, 130)),
        65,
        0x5166a5700158e6de,
    ),
    ("hidden-alone", Some((234, 131)), 70, 0xd2fb0758b2df22d2),
    ("chain", Some((232, 131)), 51, 0x5ffde76453ad37ce),
    ("id", Some((234, 132)), 64, 0x402c7cc6e4484552),
    ("spaces", Some((232, 131)), 2260, 0x4a54d0acb8a7258b),
    ("comments", Some((232, 131)), 2135, 0x38cce4db187a88d1),
    ("words", Some((232, 122)), 149, 0x0bf9ecf68e7b80e2),
    ("within", None, 71, 0x6363dab796e58fe6),
    ("math", None, 3163, 0x11f64013679aed28),
    ("lists", None, 2175, 0xf7ebe30991309293),
    ("borders", None, 41, 0xfeec24627a060947),
    ("margin", Some((232, 130)), 41, 0xf8c8d46fe61a108b),
    ("nothing", None, 1129, 0x2da893c9b392956c),
    ("spans", Some((232, 131)), 1308, 0x0bdd9c1c1edc344f),
    ("fill", Some((233, 131)), 41, 0xf8c8d46fe61a108b),
    ("padding", Some((233, 132)), 39, 0x5748ff487e4cb5ed),
    ("depth200", None, 40, 0x9c64920c0f51c61d),
    ("depth201", Some((201, 100)), 38, 0x915c14333d028429),
    ("hidden-attr", Some((234, 131)), 69, 0x8927c9ada3454182),
    ("landmarks", Some((234, 131)), 69, 0xe6b3ac8d96659b2a),
];

/// `<body>` of `dom` as the Python above writes it: `<tag#id>`, text, children, `</tag>`,
/// tail; a comment `<!---->` and its tail; runs of `<div>` and `</div>` counted.
fn written(dom: &Dom) -> String {
    let body = dom.descendants().find(|&n| dom.tag(n) == "body").unwrap();
    let mut out = String::new();
    let mut stack = vec![(body, true)];
    while let Some((n, enter)) = stack.pop() {
        if dom.is_comment(n) {
            out += "<!---->";
            out += dom.tail(n);
        } else if enter {
            let id = dom.attr(n, "id").map_or(String::new(), |i| format!("#{i}"));
            out += &format!("<{}{id}>{}", dom.tag(n), dom.text(n));
            stack.push((n, false));
            stack.extend(dom.children(n).iter().rev().map(|&c| (c, true)));
        } else {
            out += &format!("</{}>{}", dom.tag(n), dom.tail(n));
        }
    }
    let runs = |s: &str, tag: &str| {
        let re = regex::Regex::new(&format!("(?:{}){{2,}}", regex::escape(tag))).unwrap();
        re.replace_all(s, |m: &regex::Captures| {
            format!("{tag}*{}", m[0].len() / tag.len())
        })
        .into_owned()
    };
    runs(&runs(&out, "<div>"), "</div>")
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The port's unwrapping of each of [`shapes`] leaves the tree kfxgen's leaves, and warns as
/// kfxgen warns.
#[test]
fn the_tree_left_is_kfxgens() {
    let failures = on_big_stack(|| {
        let mut failures = Vec::new();
        let css = ".h { display: none } .m { margin-left: 3em } .b { border: 1px solid #000 } \
                   .f { background-color: #eee } .pd { padding-left: 2em }";
        let shapes = shapes();
        assert_eq!(shapes.len(), KFXGENS.len());
        for ((name, body), (want_name, warned, len, hash)) in shapes.into_iter().zip(KFXGENS) {
            assert_eq!(name, want_name);
            let mut file = page(&body, css);
            let got = flatten_deep_nesting(&mut file, &TextBudget::new()).unwrap();
            let tree = written(&file.dom);
            if (got, tree.len(), fnv(&tree)) != (warned, len, hash) {
                failures.push(format!("{name}: {got:?} {} {tree}", tree.len()));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A file of `levels` levels with `<html>` as 1, as the reader counts them: `<div>`s round a
/// paragraph, in a book of its own at `dir`.
pub(crate) fn nested_book(dir: &Path, levels: usize) -> PathBuf {
    let divs = levels - 3;
    let body = format!(
        "{}<p>DEEPWORD</p>{}",
        "<div>".repeat(divs),
        "</div>".repeat(divs)
    );
    let path = dir.join(format!("{levels}.epub"));
    book_of_pages(&path, &[("a.xhtml", &body)], &[("A", "a.xhtml")]);
    path
}

/// The deepest file the reader reads, 257 levels: past 256 its XML parse refuses the file and
/// it is read as HTML, whose limit counts from `<html>`'s children. It is unwrapped and
/// converts with its words, and kfxgen's warning; 256 levels too (read as XML); one level
/// deeper than 257 is refused.
#[test]
fn a_file_at_the_readers_limit_converts() {
    let (got, refused) = on_big_stack(|| {
        let dir = tempfile::tempdir().unwrap();
        let got: Vec<(String, Vec<String>)> = [256, 257]
            .into_iter()
            .map(|levels| {
                let got =
                    convert(&nested_book(dir.path(), levels), &ConvertOptions::default()).unwrap();
                (
                    format!("{:?}", got.model.args.get("chapters")),
                    got.warnings,
                )
            })
            .collect();
        let refused = convert(&nested_book(dir.path(), 258), &ConvertOptions::default())
            .err()
            .map(|e| e.to_string());
        (got, refused)
    });
    for ((text, warnings), (deepest, unwrapped)) in got.iter().zip([(255, 154), (256, 155)]) {
        assert!(text.contains("DEEPWORD"), "{text}");
        assert_eq!(
            warnings,
            &[format!(
                "  a.xhtml: nested {deepest} levels deep; {unwrapped} plain wrappers past 100 \
                 levels unwrapped, their own styles lost"
            )]
        );
    }
    assert_eq!(
        refused.as_deref(),
        Some("a.xhtml: this file is nested more than 256 levels deep")
    );
}

/// A book read twice to print its contents listing (`the_second_pass_numbers_on_and_warns_once`'s
/// shape) with a file 201 levels deep: the first pass unwraps it and warns, the second finds
/// nothing more to unwrap. kfxgen's log keeps the first pass's warning; so does the port, once.
#[test]
fn a_second_pass_keeps_the_unwrapping_warning() {
    let got = on_big_stack(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        let deep = format!(
            "{}<p>DEEPWORD</p>{}",
            "<div>".repeat(199),
            "</div>".repeat(199)
        );
        let files = [
            (
                "opening.xhtml",
                r#"<h1>Listing Rerun</h1><p>By Fixture Author</p><div class="toc"><p><a href="c1.xhtml">Chapter One</a></p><p><a href="c2.xhtml">Chapter Two</a></p></div>"#,
            ),
            ("c1.xhtml", "<h1>Chapter One</h1><p>The first chapter.</p>"),
            ("c2.xhtml", "<h1>Chapter Two</h1><p>The second chapter.</p>"),
            ("deep.xhtml", deep.as_str()),
        ];
        let points = [
            ("Opening", "opening.xhtml"),
            ("Chapter One", "c1.xhtml"),
            ("Chapter Two", "c2.xhtml"),
        ];
        book_of_pages(&path, &files, &points);
        convert(&path, &ConvertOptions::default()).unwrap()
    });
    let Some(PyValue::List(chapters)) = got.model.args.get("chapters") else {
        panic!("no chapters");
    };
    // The listing is printed: the second pass made the model.
    let opening = chapters[0].get("text").and_then(PyValue::as_str).unwrap();
    assert!(opening.contains("Chapter One"), "{opening:?}");
    assert!(format!("{chapters:?}").contains("DEEPWORD"));
    let unwrapped = (got.warnings.iter())
        .filter(|w| {
            *w == "  deep.xhtml: nested 201 levels deep; 100 plain wrappers past 100 levels \
                   unwrapped, their own styles lost"
        })
        .count();
    assert_eq!(unwrapped, 1, "{:?}", got.warnings);
}

/// A release build converts the deepest files the reader reads (256 levels as XML, 257 as
/// HTML) on a thread of 2 MiB, a test thread's: no recursion of the port's grows with the
/// nesting past what that holds. A debug build's reader needs more (see [`STACK`]), so it
/// runs this on a large stack instead.
#[test]
#[ignore = "release build: cargo test --release -- --ignored"]
fn a_file_at_the_readers_limit_converts_on_a_2_mib_thread() {
    let stack = if cfg!(debug_assertions) {
        STACK
    } else {
        2 << 20
    };
    let got = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            [256, 257].map(|levels| {
                let path = nested_book(dir.path(), levels);
                convert(&path, &ConvertOptions::default()).map(|_| ())
            })
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(got.iter().all(Result::is_ok), "{got:?}");
}

/// 50,000 wrappers side by side past 100 levels in a file 232 deep: kfxgen reads their
/// parent's words and counts its elements once for each (50,000 squared), the port once. Each
/// element looked at costs a unit of the file's budget, its parent's children once more.
#[test]
fn wrappers_side_by_side_take_linear_time() {
    let (got, charged, took) = on_big_stack(|| {
        let body = format!(
            "{}{}{}<p>W</p>{}",
            "<div>".repeat(100),
            "<div><b/></div>".repeat(50_000),
            "<div>".repeat(130),
            "</div>".repeat(230)
        );
        let mut file = page(&body, "");
        let budget = TextBudget::new();
        let start = std::time::Instant::now();
        let got = flatten_deep_nesting(&mut file, &budget).unwrap();
        (got, budget.charged(), start.elapsed())
    });
    assert_eq!(got, Some((232, 130)));
    assert_eq!(charged, 150_784);
    assert!(took < crate::support::COST_LIMIT, "{took:?}");
}

/// Each unwrap is charged the nodes it moves and the siblings it renumbers: a chain of 131
/// wrappers unwrapped into a parent holding `comments` comments costs 133 units a comment,
/// so 3,753 comments fit the file's budget and 3,754 pass it, where kfxgen makes the book.
#[test]
fn unwrapping_among_many_comments_is_charged() {
    let got = on_big_stack(|| {
        [3_753, 3_754].map(|comments| {
            let body = format!(
                "{}{}{}<p>W</p>{}",
                "<div>".repeat(99),
                "<!--c-->".repeat(comments),
                "<div>".repeat(131),
                "</div>".repeat(230)
            );
            let mut file = page(&body, "");
            let budget = TextBudget::new();
            let got = flatten_deep_nesting(&mut file, &budget).map_err(|e| format!("{e:?}"));
            (got, budget.charged())
        })
    });
    assert_eq!(got[0], (Ok(Some((232, 131))), 499_937));
    assert!(
        got[1].0.as_ref().is_err_and(|e| e.contains("500000")),
        "{got:?}"
    );
}

/// kfxgen's `own_look` reads a wrapper's border and fill outside its `try`, so a colour its
/// `css_rgb` raises on would leave the file out. No book reaches it through Calibre: only a
/// channel of more than 4,300 digits, nearly all leading zeros, raises there, and Calibre fails
/// the whole conversion on such a channel (this one, 4,302 digits) and writes the zeros of a
/// shorter one away (`rgb(0001, 0, 0)` reaches kfxgen as `rgb(1, 0, 0)`). The port reads it as
/// `rgb(1, 0, 0)`: a fill, so the `<span>` is kept.
#[test]
fn a_fill_kfxgen_would_raise_on_is_read_as_calibre_passes_it() {
    let (got, tree) = on_big_stack(|| {
        let body = format!(
            r#"<p>{}<span class="z">{}W{}</p>"#,
            "<span>".repeat(149),
            "<span>".repeat(80),
            "</span>".repeat(230)
        );
        let css = format!(
            ".z {{ background-color: rgb({}1, 0, 0) }}",
            "0".repeat(4301)
        );
        let mut file = page(&body, &css);
        let got = flatten_deep_nesting(&mut file, &TextBudget::new());
        (got.map_err(|e| format!("{e:?}")), written(&file.dom))
    });
    assert_eq!(got, Ok(Some((232, 130))));
    assert_eq!(
        tree,
        format!(
            "<body><p>{}<span>W{}</p></body>",
            "<span>".repeat(99),
            "</span>".repeat(100)
        )
    );
}

/// 253 nested `<div>`s drawn inline, each holding a word of its own so that none is unwrapped,
/// round "x" and empty `<span>`s: each `<div>` looks through all below it, charged to the
/// file's budget (DIVERGENCES.md, "The block walk"). 1,824 spans convert; 1,825 are refused,
/// where kfxgen makes its one paragraph. Each span's border and padding, read since kfxgen
/// cbdec7b (#859), are charged too.
#[test]
fn nested_divs_drawn_inline_round_many_spans_are_refused_past_the_budget() {
    let got = on_big_stack(|| {
        let dir = tempfile::tempdir().unwrap();
        [1_824, 1_825].map(|spans| {
            let body = format!(
                "<head><title>T</title><style>.w {{ display: inline }}</style></head>\
                 <body>{}x{}{}</body>",
                r#"<div class="w">y"#.repeat(253),
                "<span></span>".repeat(spans),
                "</div>".repeat(253)
            );
            let path = dir.path().join(format!("{spans}.epub"));
            book_of_pages(&path, &[("a.xhtml", &body)], &[("A", "a.xhtml")]);
            (convert(&path, &ConvertOptions::default()))
                .map(|got| got.warnings)
                .map_err(|e| e.to_string())
        })
    });
    assert_eq!(got[0], Ok(Vec::new()));
    assert_eq!(
        got[1],
        Err(
            "a.xhtml: converting this file copies or reads more than 32000000 bytes of its \
             text and styles"
                .into()
        )
    );
}
