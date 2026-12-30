// SPDX-License-Identifier: GPL-3.0-only
//! An inline element set `inline-block` at half the line's width or more (kfxgen cbdec7b,
//! #855): the cases of kfxgen's `tests/unit/test_wide_inline_blocks.py` at cbdec7b, each
//! named as kfxgen names it, on the port's own resolver (kfxgen's tests give a resolver of
//! their own; the CSS here gives the same values).

use std::collections::HashSet;
use std::time::Instant;

use deckle_kfxgen::book::File;
use deckle_kfxgen::convert::{
    Error, ExtractOptions, ItemError, Resolver, Serials, TextBudget, Walk, blocks_before_spacing,
    rename_by_display,
};
use deckle_kfxgen::css::DEFAULT_PROFILE;
use deckle_kfxgen::dom::{Dom, NodeId};
use deckle_kfxgen::pyvalue::PyValue;
use deckle_limits::MAX_BOOK_BLOCKS;

use crate::convert_blocks::before_spacing;
use crate::convert_resolver::{empty_page, file_of, page};
use crate::support::COST_LIMIT;

/// kfxgen's `LV`: Linux Voice's code line.
const LV: &str = "display: inline-block; width: 96%; background-color: rgb(220, 220, 255); \
                  padding-left: 5px; padding-right: 5px";

/// `LV`'s fill, as the box writes it.
const FILL: i64 = 0xFFDC_DCFF;

/// kfxgen's `_css(**widths)`: `.p` a block, `.lv` the code line, and each `(class, width)`
/// an inline-block of that width.
fn css(widths: &[(&str, &str)]) -> String {
    let mut out = format!(".p {{ display: block }} .lv {{ {LV} }}");
    for (class, width) in widths {
        out.push_str(&format!(
            " .{class} {{ display: inline-block; width: {width} }}"
        ));
    }
    out
}

/// kfxgen's `_lines(tag, cls, n)`.
fn lines(tag: &str, class: &str, n: usize) -> String {
    (1..=n)
        .map(|i| format!("<{tag} class=\"{class}\">x = {i}</{tag}>"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn code_lines(n: usize) -> String {
    lines("code", "lv", n)
}

/// A block's type, words (trimmed) and box fill.
type Shape = (Option<String>, String, Option<i64>);

/// kfxgen's `_shape(body, css)`: (type, words, fill) per block.
fn shape(body: &str, css: &str) -> Vec<Shape> {
    before_spacing(body, css)
        .iter()
        .map(|b| {
            let b = b.to_py();
            let kind = b.get("type").and_then(PyValue::as_str).map(str::to_owned);
            let text = b.get("text").and_then(PyValue::as_str).unwrap_or("");
            let fill = (b.get("box"))
                .and_then(|x| x.get("background"))
                .and_then(PyValue::as_int);
            (kind, text.trim().to_owned(), fill)
        })
        .collect()
}

fn plain(text: &str) -> Shape {
    (None, text.to_owned(), None)
}

fn filled(text: &str) -> Shape {
    (Some("box".to_owned()), text.to_owned(), Some(FILL))
}

fn words(shape: &[Shape]) -> Vec<&str> {
    shape.iter().map(|s| s.1.as_str()).collect()
}

/// A block's first: its own, or a box's first block.
fn inner(b: &PyValue) -> PyValue {
    match b.get("blocks") {
        Some(PyValue::List(kids)) if !kids.is_empty() => kids[0].clone(),
        _ => b.clone(),
    }
}

/// `(words, drop cap)` per block, a box's from its first block; `trim` as kfxgen's `.strip()`.
fn drops_in(body: &str, css: &str, trim: bool) -> Vec<(String, Option<i64>)> {
    before_spacing(body, css)
        .iter()
        .map(|b| {
            let inner = inner(&b.to_py());
            let text = inner.get("text").and_then(PyValue::as_str).unwrap_or("");
            let drop = (inner.get("block_style"))
                .and_then(|s| s.get("drop_cap"))
                .and_then(PyValue::as_int);
            let text = if trim { text.trim() } else { text };
            (text.to_owned(), drop)
        })
        .collect()
}

/// kfxgen's `_drops(body, holder_css, more)`: `.dc` (`holder`, else a block) opening on a
/// floated 3em first letter, and `more` CSS.
fn drops(body: &str, holder: &str, more: &str) -> Vec<(String, Option<i64>)> {
    let holder = if holder.is_empty() {
        "display: block"
    } else {
        holder
    };
    let css = format!(
        "{} .dc {{ {holder} }} .dc::first-letter {{ float: left; font-size: 3em }} {more}",
        css(&[])
    );
    drops_in(body, &css, true)
}

fn dropped(rows: &[(&str, Option<i64>)]) -> Vec<(String, Option<i64>)> {
    rows.iter().map(|&(t, d)| (t.to_owned(), d)).collect()
}

#[test]
fn each_code_line_is_a_filled_box_of_its_own() {
    let body = format!(
        "<p class=\"p\">a</p><p class=\"p\">{}</p><p class=\"p\">b</p>",
        code_lines(2)
    );
    assert_eq!(
        shape(&body, &css(&[])),
        [plain("a"), filled("x = 1"), filled("x = 2"), plain("b")]
    );
}

#[test]
fn any_inline_tag_so_set_is_a_block() {
    for tag in ["code", "span", "kbd"] {
        let body = format!("<p class=\"p\">{}</p>", lines(tag, "lv", 2));
        assert_eq!(words(&shape(&body, &css(&[]))), ["x = 1", "x = 2"], "{tag}");
    }
}

#[test]
fn a_single_line_is_a_box() {
    let body = format!("<p class=\"p\">{}</p>", code_lines(1));
    assert_eq!(shape(&body, &css(&[])), [filled("x = 1")]);
}

#[test]
fn half_the_line_or_more_is_a_block() {
    for width in ["50%", "60%", "96%", "100%"] {
        let body = format!("<p class=\"p\">{}</p>", lines("code", "w", 2));
        assert_eq!(
            shape(&body, &css(&[("w", width)])),
            [plain("x = 1"), plain("x = 2")],
            "{width}"
        );
    }
}

#[test]
fn narrower_or_not_a_share_of_the_line_stays_in_the_words() {
    let body = format!("<p class=\"p\">{}</p>", lines("code", "w", 2));
    for width in ["40%", "49.9%", "20em", "300px", "auto"] {
        assert_eq!(
            shape(&body, &css(&[("w", width)])),
            [plain("x = 1 x = 2")],
            "{width}"
        );
    }
    let no_width = format!("{} .w {{ display: inline-block }}", css(&[]));
    assert_eq!(shape(&body, &no_width), [plain("x = 1 x = 2")]);
}

#[test]
fn display_inline_with_a_width_stays_in_the_words() {
    let body = format!("<p class=\"p\">{}</p>", lines("code", "w", 2));
    let inline = format!("{} .w {{ display: inline; width: 96% }}", css(&[]));
    assert_eq!(shape(&body, &inline), [plain("x = 1 x = 2")]);
}

#[test]
fn words_round_the_lines_are_paragraphs_of_their_own() {
    let body = format!(
        "<p class=\"p\">type {} then press Enter.</p>",
        code_lines(2)
    );
    assert_eq!(
        shape(&body, &css(&[])),
        [
            plain("type"),
            filled("x = 1"),
            filled("x = 2"),
            plain("then press Enter.")
        ]
    );
}

#[test]
fn in_a_div_or_blockquote() {
    for holder in ["div", "blockquote"] {
        let body = format!("<{holder}>{}</{holder}>", code_lines(2));
        assert_eq!(
            shape(&body, &css(&[])),
            [filled("x = 1"), filled("x = 2")],
            "{holder}"
        );
    }
}

#[test]
fn a_link_so_set_is_left_alone() {
    let body =
        "<p class=\"p\"><a class=\"w\" href=\"#x\">one</a> <a class=\"w\" href=\"#y\">two</a></p>";
    assert_eq!(words(&shape(body, &css(&[("w", "96%")]))), ["one two"]);
}

#[test]
fn a_floated_one_is_left_alone() {
    let body = format!("<p class=\"p\">{}</p>", lines("code", "w", 2));
    let floated = format!(
        "{} .w {{ display: inline-block; width: 96%; float: left }}",
        css(&[])
    );
    assert_eq!(words(&shape(&body, &floated)), ["x = 1 x = 2"]);
}

/// kfxgen's `test_a_block_tag_keeps_its_own_handling` asks `_line_share` alone: none for a
/// `<div>` or `<p>`. Through the walk, kfxgen at cbdec7b (run on this page with its tests'
/// resolver) splits them as it does a `<span>`: `_inline_blocks_as_spans` has named them
/// `span` before `_line_share` reads the tag.
#[test]
fn a_block_tag_drawn_inline_is_read_as_the_span_it_is_walked_as() {
    let css = format!("{} .w {{ display: inline-block; width: 96% }}", css(&[]));
    for tag in ["div", "p", "span"] {
        let body = format!("<div>a <{tag} class=\"w\">x</{tag}> b</div>");
        assert_eq!(words(&shape(&body, &css)), ["a", "x", "b"], "{tag}");
    }
}

#[test]
fn narrower_than_93_between_words_stays_in_the_words() {
    for width in ["50%", "80%", "92%"] {
        for holder in ["p", "blockquote"] {
            let body = format!("<{holder}>a <code class=\"w\">x = 1</code> b</{holder}>");
            assert_eq!(
                shape(&body, &css(&[("w", width)])),
                [plain("a x = 1 b")],
                "{width} {holder}"
            );
        }
    }
}

#[test]
fn words_on_either_side_keep_it_in_the_words() {
    for body in [
        "a <code class=\"w\">x = 1</code>",
        "<code class=\"w\">x = 1</code> b",
        "x<code class=\"w\">x = 1</code>",
        "a <b>bold</b> <code class=\"w\">x = 1</code>",
        "<br/>a <code class=\"w\">x = 1</code>",
        "<code class=\"w\">x = 1</code><b></b> b",
    ] {
        let got = shape(&format!("<p>{body}</p>"), &css(&[("w", "80%")]));
        assert_eq!(got.len(), 1, "{body}: {got:?}");
    }
}

#[test]
fn at_93_or_more_words_beside_it_dont_keep_it() {
    let got = shape(
        "<p>a <code class=\"w\">x = 1</code> b</p>",
        &css(&[("w", "93%")]),
    );
    assert_eq!(words(&got), ["a", "x = 1", "b"]);
}

#[test]
fn a_line_break_or_block_ends_the_words_beside_it() {
    let css = format!("{} .w {{ {LV}; width: 50% }}", css(&[]));
    for body in [
        "<code class=\"w\">x = 1</code><br/>b",
        "a<br/><code class=\"w\">x = 1</code>",
        "<div class=\"p\">a</div><code class=\"w\">x = 1</code>",
    ] {
        let got = shape(&format!("<div>{body}</div>"), &css);
        assert!(got.contains(&filled("x = 1")), "{body}: {got:?}");
    }
}

#[test]
fn a_named_anchor_so_set_stays_in_the_words() {
    let body = "<p class=\"p\">a <a class=\"w\" id=\"n\">one</a> b</p>";
    assert_eq!(words(&shape(body, &css(&[("w", "96%")]))), ["a one b"]);
}

#[test]
fn vertical_text_is_left_alone() {
    let css = format!("{} .v {{ writing-mode: vertical-rl }}", css(&[]));
    let html = format!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title></head>\
         <body class=\"v\"><p class=\"p\">{}</p></body></html>",
        code_lines(2)
    );
    let file = file_of(deckle_kfxgen::dom::parse(html.as_bytes()).unwrap(), &css);
    let got = walked(&file).unwrap();
    let texts: Vec<_> = got
        .iter()
        .map(|b| {
            b.get("text")
                .and_then(PyValue::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect();
    assert_eq!(texts, ["x = 1 x = 2"]);
}

#[test]
fn after_an_initial_inside_the_first_box() {
    let cases = [
        ("pre-wrap", None),
        ("pre", None),
        ("pre-line", None),
        ("nowrap", None),
        ("normal", Some(1)),
        ("", Some(1)),
    ];
    for (space, later) in cases {
        let space_css = if space.is_empty() {
            String::new()
        } else {
            format!(" .lv {{ white-space: {space} }}")
        };
        let body = format!("<p class=\"dc\">{} b</p>", code_lines(3));
        assert_eq!(
            drops(&body, "", &space_css),
            dropped(&[
                ("x = 1", Some(1)),
                ("x = 2", later),
                ("x = 3", later),
                ("b", later)
            ]),
            "{space:?}"
        );
    }
}

#[test]
fn a_later_boxs_white_space_doesnt_matter() {
    for (first, second, later) in [("pre-wrap", "normal", None), ("normal", "pre", Some(1))] {
        let body = format!(
            "<p class=\"dc\"><code class=\"{first}\">x1</code><code class=\"{second}\">x2</code></p>"
        );
        let more = [first, second]
            .iter()
            .map(|c| format!(".{c} {{ display: inline-block; width: 96%; white-space: {c} }}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            drops(&body, "", &more),
            dropped(&[("x1", Some(1)), ("x2", later)]),
            "{first} {second}"
        );
    }
}

#[test]
fn the_first_letters_own_white_space_decides() {
    let more = ".no { display: inline-block; width: 96%; white-space: normal } \
                .pre-box { display: inline-block; width: 96%; white-space: pre-wrap } \
                .pre { display: inline-block; width: 96%; white-space: pre-wrap } \
                .no-text { white-space: normal }";
    let cases = [
        (
            "<code class=\"no\"><b class=\"pre\">x1</b></code>",
            ["x1", "x2"],
        ),
        (
            "<code class=\"no\"><i/><!-- c --><b class=\"pre\">x1</b></code>",
            ["x1", "x2"],
        ),
        (
            "<code class=\"pre-box\"><b class=\"no-text\">x1</b></code>",
            ["x1", "x2"],
        ),
        (
            "<code class=\"pre\"><i class=\"no-text\"/>x1</code>",
            ["x1", "x2"],
        ),
        ("<code class=\"pre\"><!-- c -->x1</code>", ["x1", "x2"]),
        ("\u{a0}<code class=\"pre\">x1</code>", ["x1", "x2"]),
        ("<b class=\"pre\">Once</b> ", ["Once", "x2"]),
        (
            "<i class=\"no-text\"/><b class=\"no-text\">Once</b> ",
            ["Once", "x2"],
        ),
    ];
    for (body, [first, second]) in cases {
        let later = if body.contains("class=\"pre\">") {
            None
        } else {
            Some(1)
        };
        let page = format!("<p class=\"dc\">{body}<code class=\"no\">x2</code></p>");
        assert_eq!(
            drops(&page, "", more),
            dropped(&[(first, Some(1)), (second, later)]),
            "{body}"
        );
    }
}

#[test]
fn the_paragraphs_own_words_first_have_its_white_space() {
    let body = format!(
        "<p class=\"dc\">Once <i class=\"i\">a</i> {}</p>",
        code_lines(1)
    );
    assert_eq!(
        drops(
            &body,
            "display: block; white-space: pre-wrap",
            ".i { white-space: normal }"
        ),
        dropped(&[("Once a", Some(1)), ("x = 1", None)])
    );
}

#[test]
fn after_a_span_initial_inside_the_first_box() {
    for (space, later) in [("pre-wrap", None), ("normal", Some(1))] {
        let css = format!(
            "{} .lv {{ white-space: {space} }} \
             .cap {{ float: left; font-size: 3em; white-space: {space} }}",
            css(&[])
        );
        let body = format!(
            "<p class=\"p\"><code class=\"lv\"><span class=\"cap\">O</span>nce</code>{} b</p>",
            code_lines(1)
        );
        assert_eq!(
            drops_in(&body, &css, true),
            dropped(&[("Once", Some(1)), ("x = 1", later), ("b", later)]),
            "{space}"
        );
    }
}

#[test]
fn a_box_among_words_drops_its_initial_as_they_do() {
    let body = format!("<p class=\"dc\">Once a {} b</p>", code_lines(1));
    assert_eq!(
        drops(&body, "", ""),
        dropped(&[("Once a", Some(1)), ("x = 1", Some(1)), ("b", Some(1))])
    );
}

#[test]
fn lines_alone_side_by_side_are_each_a_block() {
    for width in ["50%", "80%"] {
        let css = format!("{} .w {{ {LV}; width: {width} }}", css(&[]));
        let body = format!("<p class=\"p\">{}</p>", lines("span", "w", 2));
        assert_eq!(
            shape(&body, &css),
            [filled("x = 1"), filled("x = 2")],
            "{width}"
        );
    }
}

#[test]
fn only_a_paragraph_drops_its_boxes_initials() {
    for holder in ["div", "blockquote"] {
        let body = format!("<{holder} class=\"dc\">{}</{holder}>", code_lines(2));
        assert_eq!(
            drops(&body, "", ""),
            dropped(&[("x = 1", None), ("x = 2", None)]),
            "{holder}"
        );
    }
}

#[test]
fn a_block_picture_span_drops_no_initial() {
    let body = "<p class=\"dc\">Once a <span class=\"pic\">cap <img src=\"i.png\"/></span> b</p>";
    let got = drops(body, "", ".pic { display: block }");
    let pic: Vec<_> = got.iter().filter(|(t, _)| t.contains("cap")).collect();
    assert!(
        !pic.is_empty() && pic.iter().all(|(_, d)| d.is_none()),
        "{got:?}"
    );
}

#[test]
fn a_comment_before_a_box_keeps_the_file() {
    for body in [
        "<p class=\"p\"><!-- c --><code class=\"lv\">x = 1</code><!-- c --></p>",
        "<p class=\"p\">a <!-- c --><code class=\"lv\">x = 1</code></p>",
    ] {
        let got = shape(body, &css(&[]));
        assert!(got.contains(&filled("x = 1")), "{body}: {got:?}");
    }
}

#[test]
fn a_comment_before_a_picture_span_keeps_the_file() {
    let css = format!("{} .pic {{ display: block }}", css(&[]));
    let body = "<p class=\"p\">a <!-- c --><span class=\"pic\"><img src=\"i.png\"/></span> b</p>";
    let got = shape(body, &css);
    let texts = words(&got);
    assert_eq!(
        texts.iter().step_by(2).copied().collect::<Vec<_>>(),
        ["a", "b"],
        "{got:?}"
    );
}

#[test]
fn a_picture_beside_a_box_keeps_it_in_the_paragraph() {
    let css = format!("{} .w {{ {LV}; width: 80% }}", css(&[]));
    for picture in [
        "<img src=\"i.png\"/>",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>",
        "<span><img src=\"i.png\"/></span>",
    ] {
        let got = shape(
            &format!("<p class=\"p\">{picture}<code class=\"w\">x = 1</code></p>"),
            &css,
        );
        assert!(got.len() == 1 && got[0].0.is_none(), "{picture}: {got:?}");
        assert!(got[0].1.ends_with("x = 1"), "{picture}: {got:?}");
    }
}

#[test]
fn words_inside_an_element_beside_it_keep_it_in_the_words() {
    for body in [
        "<code class=\"w\">x = 1</code> <em>words after</em>",
        "<em>words before</em> <code class=\"w\">x = 1</code>",
    ] {
        let got = shape(&format!("<p>{body}</p>"), &css(&[("w", "80%")]));
        assert_eq!(got.len(), 1, "{body}: {got:?}");
    }
}

#[test]
fn a_box_in_a_drop_cap_paragraph_holding_a_block_drops_nothing() {
    let body = format!(
        "<p class=\"dc\">Lead <div class=\"p\">block</div>{}</p>",
        code_lines(1)
    );
    assert_eq!(
        drops(&body, "", ""),
        dropped(&[("Lead", None), ("block", None), ("x = 1", None)])
    );
}

const CAP_CSS: &str = ".cap { float: left; font-size: 3em } .right { float: right; font-size: 3em } \
                       .pic { display: block }";

fn cap_css() -> String {
    format!(
        "{} {CAP_CSS} .pw {{ {LV}; white-space: pre-wrap }}",
        css(&[])
    )
}

#[test]
fn a_lone_span_initial_goes_into_the_first_box() {
    let body = format!(
        "<p class=\"p\"><span class=\"cap\">O</span>{}</p>",
        code_lines(2)
    );
    assert_eq!(
        drops_in(&body, &cap_css(), false),
        dropped(&[("Ox = 1", Some(1)), ("x = 2", Some(1))])
    );
}

/// The tree as text: each node's tag (a comment's `!`), attributes, text and tail, in order.
fn tree(dom: &Dom, n: NodeId, out: &mut String) {
    if dom.is_comment(n) {
        out.push_str("<!>");
    } else {
        out.push('<');
        out.push_str(dom.tag(n));
        for (_, name, value) in dom.attrs(n) {
            out.push_str(&format!(" {name:?}={value:?}"));
        }
        out.push('>');
    }
    out.push_str(&format!("{:?}", dom.text(n)));
    for &c in dom.children(n) {
        tree(dom, c, out);
    }
    out.push_str(&format!("</>{:?}", dom.tail(n)));
}

fn tree_of(dom: &Dom) -> String {
    let mut out = String::new();
    tree(dom, dom.root(), &mut out);
    out
}

/// The blocks of `file`, before spacing.
fn walked(file: &File) -> Result<Vec<PyValue>, ItemError> {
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
    let got = blocks_before_spacing(&mut Walk::new(file, &resolver, &mut serials), &opts)?;
    Ok(got.blocks.iter().map(|b| b.to_py()).collect())
}

#[test]
fn the_page_is_put_back() {
    const CAP: &str = "<span class=\"cap\">O</span>";
    const BOX: &str = "<code class=\"lv\">nce</code>";
    let cases: Vec<(String, Option<&str>)> = vec![
        (format!("<p class=\"p\">{CAP}{BOX} b</p>"), Some("Once")),
        (format!("<p class=\"p\"> {CAP} {BOX} b</p>"), Some("O nce")),
        (
            "<p class=\"p\"><span class=\"cap\">A</span>\n<code class=\"lv\">long</code></p>"
                .into(),
            Some("A long"),
        ),
        (
            format!("<p class=\"p\">{CAP}<!-- c -->{BOX}</p>"),
            Some("Once"),
        ),
        (
            format!("<p class=\"p\">{CAP}\n<!-- c -->\n{BOX}</p>"),
            Some("O nce"),
        ),
        (
            format!("<p class=\"p\">{CAP}<!-- c -->\n{BOX}</p>"),
            Some("O nce"),
        ),
        (
            format!("<p class=\"p\">{CAP}\n  <code class=\"pw\">nce</code></p>"),
            Some("O nce"),
        ),
        (
            format!("<p class=\"p\"><a id=\"a\"></a>{CAP}{BOX}</p>"),
            Some("Once"),
        ),
        (
            format!("<p class=\"p\">{CAP}<a id=\"a\"></a>{BOX}</p>"),
            Some("Once"),
        ),
        (
            format!("<p class=\"p\">{CAP}<span>\u{a0}</span>{BOX}</p>"),
            Some("O nce"),
        ),
        (
            format!("<p class=\"p\"><!-- c -->{CAP}<?pi x?>{BOX}</p>"),
            Some("Once"),
        ),
        (
            format!("<p class=\"p\">\n <!-- c -->\n{CAP}{BOX}</p>"),
            Some("Once"),
        ),
        (
            format!("<p class=\"p\">{CAP}<code class=\"lv\"><b>nce</b> x</code></p>"),
            Some("Once x"),
        ),
        (format!("<p class=\"p\">a {CAP}{BOX}</p>"), None),
        (
            format!("<p class=\"p\">{CAP}n<code class=\"lv\">ce</code></p>"),
            None,
        ),
        (
            format!("<p class=\"p\">{CAP}<!-- c -->n<code class=\"lv\">ce</code></p>"),
            None,
        ),
        (
            format!("<p class=\"p\"><img src=\"i.png\"/>{CAP}{BOX}</p>"),
            None,
        ),
        (format!("<p class=\"p\">{CAP}<br/>{BOX}</p>"), None),
        (
            format!("<p class=\"p\">{CAP}<b>n</b><code class=\"lv\">ce</code></p>"),
            None,
        ),
        (format!("<p class=\"p\"><span>O</span>{BOX}</p>"), None),
        (
            format!("<p class=\"p\"><span class=\"right\">O</span>{BOX}</p>"),
            None,
        ),
        (format!("<div>{CAP}{BOX}</div>"), None),
        (
            format!("<p class=\"p\"><span class=\"cap\"><img src=\"i.png\"/></span>{BOX}</p>"),
            None,
        ),
        (
            format!("<p class=\"p\">{CAP}<span class=\"pic\"><img src=\"i.png\"/></span></p>"),
            None,
        ),
    ];
    for (body, moved) in cases {
        let file = page(&body, &cap_css());
        let before = tree_of(&file.dom);
        let blocks = walked(&file).unwrap();
        assert_eq!(tree_of(&file.dom), before, "{body}");
        let found: Vec<(String, PyValue)> = blocks
            .iter()
            .map(|b| {
                let inner = inner(b);
                let text = inner.get("text").and_then(PyValue::as_str).unwrap_or("");
                (text.trim().to_owned(), inner)
            })
            .collect();
        let texts: Vec<&str> = found.iter().map(|(t, _)| t.as_str()).collect();
        match moved {
            Some(moved) => {
                let first = found.iter().find(|(t, _)| t == moved);
                let drop = first
                    .and_then(|(_, b)| b.get("block_style"))
                    .and_then(|s| s.get("drop_cap"))
                    .and_then(PyValue::as_int);
                assert_eq!(drop, Some(1), "{body}: {texts:?}");
            }
            None => {
                let dom = &file.dom;
                let code = dom.descendants().find(|&n| dom.tag(n) == "code");
                if let Some(code) = code {
                    assert!(texts.contains(&dom.text(code)), "{body}: {texts:?}");
                }
            }
        }
    }
}

#[test]
fn a_div_opening_on_a_floated_span_drops_no_initial() {
    let body = format!(
        "<div><span class=\"cap\">O</span>nce a {}</div>",
        code_lines(1)
    );
    let got = drops_in(&body, &cap_css(), false);
    assert_eq!(got, dropped(&[("Once a", None), ("x = 1", None)]));
}

/// One `<p>` holding a span of `width`, `n` empty inline-blocks and another span of `width`.
fn many_siblings(n: usize, width: &str) -> File {
    let (mut dom, body) = empty_page();
    let p = dom.append_child(body, "p");
    let first = dom.append_child(p, "span");
    dom.set_attr(first, "class", Some("h"));
    dom.set_text(first, "first");
    for _ in 0..n {
        let ib = dom.append_child(p, "span");
        dom.set_attr(ib, "class", Some("ib"));
    }
    let last = dom.append_child(p, "span");
    dom.set_attr(last, "class", Some("h"));
    dom.set_text(last, "last");
    let css =
        format!(".h {{ display: inline-block; width: {width} }} .ib {{ display: inline-block }}");
    file_of(dom, &css)
}

/// The units `rename_by_display` charges on `file`, or its error, within `COST_LIMIT`.
fn rename_charge(file: &File) -> Result<usize, ItemError> {
    let budget = TextBudget::new();
    let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
    let mut serials = Serials::default();
    let walk = Walk::new(file, &resolver, &mut serials);
    let start = Instant::now();
    let got = rename_by_display(&walk).map(drop);
    let took = start.elapsed();
    assert!(took < COST_LIMIT, "{took:?}");
    got.map(|()| budget.charged())
}

/// What the look for words beside the wide spans charges on `make(width)`: the charge at
/// 60%, less the charge at 40%, where nothing looks.
fn look_charge(make: impl Fn(&str) -> File) -> Result<usize, ItemError> {
    let narrow = rename_charge(&make("40%"))?;
    Ok(rename_charge(&make("60%"))? - narrow)
}

/// Two 60% spans round `n` empty inline-blocks: each looks through all of them for words
/// beside it, a unit for each as a possible edge and one for its content, so the look
/// charges `4n` units and grows with `n` and no faster. The fixture `wide_inline_blocks`
/// holds a page of 300 such siblings, converted as kfxgen converts it.
#[test]
fn the_look_for_words_beside_a_wide_span_is_charged() {
    let look = |n: usize| look_charge(|w| many_siblings(n, w)).unwrap();
    let (none, half, all) = (look(0), look(1_000), look(2_000));
    assert!(half - none >= 4 * 1_000, "{half} - {none}");
    assert_eq!(all - none, 2 * (half - none));
}

/// `levels` levels below a `<p>`, each holding an empty span of `width`, `many` empty spans
/// below the first level, and the next level: a `<div>` drawn inline with a border of its own
/// (so it is not walked as a span, and is no edge of the words beside) when `in_divs`, else a
/// `<span>`. In `<div>`s each wide span is a child of a paragraph and looks through every level
/// below it for words beside it, as kfxgen does, as none has any; in spans only the first is.
fn nested_wide(levels: usize, many: usize, width: &str, in_divs: bool) -> File {
    let (mut dom, body) = empty_page();
    let mut n = dom.append_child(body, "p");
    for level in 0..levels {
        let wide = dom.append_child(n, "span");
        dom.set_attr(wide, "class", Some("w"));
        if level > 0 {
            for _ in 0..many {
                dom.append_child(n, "span");
            }
        }
        if in_divs {
            n = dom.append_child(n, "div");
            dom.set_attr(n, "class", Some("i"));
        } else {
            n = dom.append_child(n, "span");
        }
    }
    file_of(
        dom,
        &format!(
            ".w {{ display: inline-block; width: {width} }} \
             .i {{ display: inline; border-left: 1px solid }}"
        ),
    )
}

/// The look below nested wide spans that are children of a paragraph reads each level below
/// once for each wide span above it: the charge grows with the square of the depth, and is
/// charged, a unit for each element read. Past the file's budget the look stops the file. Wide
/// spans nested in spans are looked at only at the top: kfxgen looks below each, but renames
/// none of those below, which the port passes over.
#[test]
fn the_look_below_nested_wide_spans_is_charged() {
    let levels = deckle_limits::MAX_DEPTH - 4;
    let look = |many: usize, in_divs| look_charge(|w| nested_wide(levels, many, w, in_divs));
    let more = look(8, true).unwrap();
    let fewer = look(4, true).unwrap();
    // The wide span at level i reads the `many` empty spans of each level below it.
    let read = (1..levels).map(|level| level * 4).sum::<usize>();
    assert!(more - fewer >= read, "{more} - {fewer} < {read}");
    let got = rename_charge(&nested_wide(levels, 40, "60%", true));
    assert!(
        matches!(got, Err(ItemError::Error(Error::Book(_)))),
        "{got:?}"
    );
    let more = look(8, false).unwrap();
    let fewer = look(4, false).unwrap();
    assert!(more - fewer < 8 * levels, "{more} - {fewer}");
}

/// `wide_inline_blocks` lists its other pages on its first, so kfxgen converts it a second
/// time with the listing kept, and an initial moved into a box on the first pass must be back
/// in its paragraph for the second (kfxgen's `_initial_into_box` puts it back): converted
/// twice in one process, each run gives kfxgen's model.
#[test]
fn the_book_converted_again_with_an_initial_moved_is_kfxgens_each_time() {
    let path = deckle_kfx::fixtures::kfxgen("sources/wide_inline_blocks.epub");
    let want =
        deckle_kfxgen::load::load_model(&deckle_kfx::fixtures::kfxgen("models/wide_inline_blocks"))
            .unwrap();
    for run in 0..2 {
        let got = deckle_kfxgen::convert::convert(
            &path,
            &deckle_kfxgen::convert::ConvertOptions::default(),
        )
        .unwrap();
        let diff = crate::convert_book::args_diff(&got.model.args, &want.args, &path);
        assert!(diff.is_empty(), "run {run}: {diff:?}");
    }
}
