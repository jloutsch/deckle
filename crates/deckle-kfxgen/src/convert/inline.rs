// SPDX-License-Identifier: GPL-3.0-only
//! A block's inline content as text segments with run flags: kfxgen's `_walk_inline` and its
//! helpers (`converter.py`, at kfxgen `d43b54f`): `_nest_shift`, `_whole_baseline_dropped`,
//! `_white_space_flags`, `_css_emphasis`, `_is_link_flag`, `_near_black`, `_last_shown`,
//! `_text_before`, `_is_all_its_link_shows`, `_draws_as_block`, `_turned_parts`,
//! `_ruby_parts`, `_own_anchor_ids`, `_subtree_anchor_ids`, `_epub_types`, `_is_non_rendered`,
//! `_is_hidden` and `_epub_switch_branch`; and `_with_span_margins` (kfxgen `6b1512e`). The
//! segments go to `normalize_runs_with_anchors`.
//!
//! The model is the contract: segments, their flags and the serials of rubies, tate-chu-yoko,
//! turned text and directions are kfxgen's, in its order.
//!
//! Hostile input: kfxgen recurses once per nested element; the walk here keeps its own stack
//! of open elements ([`Job`]s) and stops with [`Error::TooLarge`] past [`MAX_DEPTH`] levels,
//! which no tree `read_book` gives reaches (it refuses a file nested deeper). The helpers that
//! look around an element (what a sibling shows last, the text before a link, whether an
//! element is hidden) are loops whose answers are kept per element, so a file costs one pass
//! of each. Each element's and each segment's flags are a copy (Python shares one set): the
//! text in them is charged to the file's [`TextBudget`](super::TextBudget), so a long link
//! target over many segments ends in refusing the file, not in work and memory without bound.
//! A `<math>` is refused, as the converter refuses every `<math>` (plan decision 2), unless the
//! walk is asked to write it as its text ([`Walk::math_as_text`]).

use std::borrow::Cow;
use std::cell::Cell;

use deckle_limits::MAX_DEPTH;

use super::bidi::{InlineBidi, inline_bidi};
use super::block_style::font_families;
use super::blocks::border_and_padding;
use super::font_table::{parse_style, parse_weight};
use super::href::{external_target, resolve_link_target};
use super::inline_style::{
    BASELINE_SHIFT, BIDI_FLAG, COLOUR_FLAG, FLAG_BOLD, FLAG_ITALIC, FLAG_NOT_BOLD, FLAG_NOT_ITALIC,
    FLAG_PRE, FLAG_PRE_LINE, FLAG_STRIKE, FLAG_SUB, FLAG_SUPER, FLAG_TEXT_BOTTOM, FLAG_TEXT_TOP,
    FLAG_UNDERLINE, Flag, Flags, HARD_BREAK, LANG_FLAG, LINE_START, LINK_COLOUR_FLAG, LINK_FLAG,
    MARGIN_LEFT_FLAG, MARGIN_RIGHT_FLAG, MONO_FLAG, NOTEREF_FLAG, Raised, SHIFT_FLAGS, SIZE_FLAG,
    SPACING_NORMAL, Segment, TYPOGRAPHY_FLAGS, css_font_size, css_link_colour, css_run_margin,
    css_typography, is_monospace, make_anchor_mark, make_bidi_flag, make_link_flag, make_mono_flag,
    make_ruby_flag, make_size_flag, make_tcy_flag, make_turn_flag, nested_shift,
    normalize_runs_with_anchors, parse_vertical_align, with_run_margin,
};
use super::pictures::{
    DATA_URI, DATA_URI_DRAWN, SVG_IMAGE_SIZE, img_float, img_inline_extras, img_size_hint,
    img_token, is_data_uri, resolve_img_src, svg_draws_shapes_only, svg_image_refs,
    svg_text_paragraphs,
};
use super::quotes::{QCss, QMarks, document_q_marks, plain_attr};
use super::resolver::{Resolved, Resolver, vertical_side};
use super::{Error, ItemError};
use crate::book::File;
use crate::css;
use crate::dom::{Dom, NodeId};
use crate::generate::images::IMG_TOKEN;
use crate::generate::py;
use crate::pyvalue::PyValue;

/// MathML's namespace.
pub(crate) const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

/// A MathML `<annotation>` or `<annotation-xml>`, in MathML's namespace or none: another form
/// of a formula (its TeX, say), which math written as its text leaves out.
fn is_math_annotation(dom: &Dom, n: NodeId) -> bool {
    !dom.is_comment(n)
        && matches!(
            dom.qualified(n),
            (None | Some(MATHML_NS), "annotation" | "annotation-xml")
        )
}

/// A `<math>` without `alttext` as text a reader can follow: a fraction as `1/2`, a power as
/// `c^2`, an index as `x_1`, a root as `√(x)`, other elements as their parts in order, and
/// annotations (its TeX, say) left out. Past [`MATH_DEPTH`] levels a part is its plain text.
fn math_text(dom: &Dom, n: NodeId, depth: usize) -> String {
    if depth > MATH_DEPTH {
        return dom.itertext_except(n, |d| is_math_annotation(dom, d));
    }
    let part = |c: NodeId| bracketed(words(&math_text(dom, c, depth + 1)));
    let kids: Vec<NodeId> = dom
        .child_elements(n)
        .filter(|&c| !is_math_annotation(dom, c))
        .collect();
    let local = match dom.qualified(n) {
        (None | Some(MATHML_NS), local) => local,
        _ => "",
    };
    match (local, kids.as_slice()) {
        ("mfrac", &[a, b]) => return format!("{}/{}", part(a), part(b)),
        ("msup", &[a, b]) => return format!("{}^{}", part(a), part(b)),
        ("msub", &[a, b]) => return format!("{}_{}", part(a), part(b)),
        ("msubsup", &[a, b, c]) => return format!("{}_{}^{}", part(a), part(b), part(c)),
        ("mroot", &[a, b]) => {
            return format!(
                "√[{}]({})",
                words(&math_text(dom, b, depth + 1)),
                words(&math_text(dom, a, depth + 1))
            );
        }
        _ => {}
    }
    // A row: its text, then each child's and the tail after it (a comment's tail only).
    let mut out = dom.text(n).to_owned();
    for &c in dom.children(n) {
        if !dom.is_comment(c) && !is_math_annotation(dom, c) {
            out.push_str(&math_text(dom, c, depth + 1));
        }
        out.push_str(dom.tail(c));
    }
    match local {
        "msqrt" => format!("√({})", words(&out)),
        _ => out,
    }
}

/// How deep [`math_text`] keeps a formula's shape: deeper parts are their plain text, so a
/// hostile book can't exhaust the stack.
const MATH_DEPTH: usize = 32;

/// `s` in brackets unless it is one number or one name.
fn bracketed(s: String) -> String {
    if s.chars().all(|c| c.is_alphanumeric() || c == '.') {
        s
    } else {
        format!("({s})")
    }
}

/// `BOLD_WEIGHT_THRESHOLD` (`font_table.py`).
const BOLD_WEIGHT: i64 = 600;
/// The namespace of `epub:` names.
const OPS_NS: &str = "http://www.idpf.org/2007/ops";
const V_AUTHOR: &str = "data-kfxgen-v-author";
const HORIZONTAL: &str = "data-kfxgen-horizontal";
const VERTICAL: &str = "data-kfxgen-vertical";
/// `_COLLAPSING`: the white space CSS collapses (a no-break space is not).
const COLLAPSING: [char; 5] = [' ', '\t', '\n', '\r', '\u{c}'];
/// The placeholder a tate-chu-yoko or a turned text stands on (U+FFFC).
const OBJECT: char = '\u{fffc}';

/// `_CELL_TAGS`.
fn is_cell(tag: &str) -> bool {
    matches!(tag, "td" | "th")
}

/// `_CELL_BLOCK_TAGS`.
fn is_cell_block(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "pre"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "section"
            | "article"
            | "figure"
    )
}

/// `_BODY_BLOCK_TAGS`.
pub(super) fn is_body_block(tag: &str) -> bool {
    matches!(
        tag,
        "img"
            | "svg"
            | "address"
            | "aside"
            | "center"
            | "details"
            | "fieldset"
            | "figcaption"
            | "footer"
            | "form"
            | "header"
            | "hgroup"
            | "hr"
            | "main"
            | "menu"
            | "nav"
            | "summary"
    )
}

/// `_TABLE_PART_TAGS`.
fn is_table_part(tag: &str) -> bool {
    matches!(
        tag,
        "tr" | "thead" | "tbody" | "tfoot" | "caption" | "col" | "colgroup"
    )
}

/// `_LINK_INLINE_TAGS`: the inline tags the text around a link is looked for through.
fn is_link_inline(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "big"
            | "cite"
            | "code"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "ins"
            | "kbd"
            | "label"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "tt"
            | "u"
            | "var"
    )
}

/// `_TURN_TAGS`: `_LINK_INLINE_TAGS` but `sub` and `sup`.
fn is_turn_tag(tag: &str) -> bool {
    is_link_inline(tag) && !matches!(tag, "sub" | "sup")
}

/// The serials kfxgen's process-wide counters give rubies (`_ruby_serials`), tate-chu-yoko
/// (`_tcy_serials`), turned text (`_turn_serials`) and inline directions (`_BIDI_SERIAL`):
/// each field is the next one of its kind. One for the whole book, in walk order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Serials {
    pub ruby: i64,
    pub tcy: i64,
    pub turn: i64,
    pub bidi: i64,
}

/// `next(counter)`.
fn next(counter: &mut i64) -> i64 {
    let n = *counter;
    *counter = counter.saturating_add(1);
    n
}

/// `_css_emphasis(css)`: (bold, italic, monospace families, font size, typography, colour as
/// given). The typography is `css_typography`'s, each value as its run flag carries it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Emphasis {
    pub(super) bold: bool,
    pub(super) italic: bool,
    mono: Option<Vec<String>>,
    pub(super) size: Option<PyValue>,
    pub(super) typography: [Option<PyValue>; 6],
    link_colour: Option<i64>,
}

/// A memo slot of a bool worked out once per element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bit {
    Unknown,
    No,
    Yes,
}

/// A memo slot of one step of `_is_all_its_link_shows` from an element: unknown, the one
/// element it shows when the text around it collapses, or none.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    Unknown,
    No,
    One(NodeId),
}

/// A memo slot of `_last_shown`/`_text_before`: unknown, "" (none), or the last character
/// of what was found (all its callers read).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    Unknown,
    Known(Option<char>),
}

/// `str(value or "")` of a resolved value.
pub(super) fn text_of(v: Option<&PyValue>) -> Cow<'_, str> {
    match v {
        Some(PyValue::Str(s)) => Cow::Borrowed(s),
        Some(PyValue::Float(f)) if *f != 0.0 => Cow::Owned(py::repr_float(*f)),
        Some(PyValue::Int(i)) if *i != 0 => Cow::Owned(i.to_string()),
        Some(PyValue::Bool(true)) => Cow::Borrowed("True"),
        _ => Cow::Borrowed(""),
    }
}

/// `str(css.get(key) or "").strip().lower()`, "" without a resolved style.
pub(super) fn keyword(css: Option<&Resolved>, key: &str) -> Result<String, ItemError> {
    let Some(css) = css else {
        return Ok(String::new());
    };
    Ok(py::strip(&text_of(css.get(key)?)).to_lowercase())
}

/// `_inline_layer(elem, css)` (kfxgen cbdec7b, #859): what an inline element writes as one run
/// over its whole text, its direction (`_inline_bidi`) and, when it is drawn `inline` or
/// `inline-block` and not floated, its border with the padding inside it. A vertical-rl
/// file's padding is in a block's slots there (`_vertical_box`); a run's goes back to its own
/// sides, unless the element is a vertical one in a horizontal block.
fn inline_layer(dom: &Dom, n: NodeId, css: Option<&Resolved>) -> Result<InlineBidi, ItemError> {
    let direction = keyword(css, "own-direction")?;
    let unicode_bidi = keyword(css, "own-unicode-bidi")?;
    let mut keys = inline_bidi(dom, n, &direction, &unicode_bidi);
    let Some(css) = css else {
        // `css or {}`: no border.
        return Ok(keys);
    };
    // `str(css.get(key) or default).strip().lower()`.
    let read = |key: &str, default: &str| -> Result<String, ItemError> {
        let v = text_of(css.get(key)?);
        let v = if v.is_empty() { default } else { v.as_ref() };
        Ok(py::strip(v).to_lowercase())
    };
    // calibre gives None when no rule sets `display`: a block tag's always does.
    if !matches!(
        read("display", "inline")?.as_str(),
        "inline" | "inline-block"
    ) || read("float", "none")? != "none"
    {
        return Ok(keys);
    }
    let (border, padding) = border_and_padding(Some(css))?;
    let PyValue::Dict(mut border) = border else {
        // None: no side is drawn.
        return Ok(keys);
    };
    let turned = dom.attr(n, V_AUTHOR).is_some() && dom.attr(n, VERTICAL).is_none();
    let mut padding: Vec<(PyValue, PyValue)> = padding
        .into_iter()
        .map(|(slot, v)| match slot.as_str() {
            Some(slot) if turned => (PyValue::Str(vertical_side(slot).to_owned()), v),
            _ => (slot, v),
        })
        .collect();
    // `tuple(sorted(d.items()))`: the sides are strings, each there once.
    let sorted = |pairs: &mut Vec<(PyValue, PyValue)>| {
        pairs.sort_by(|a, b| a.0.as_str().cmp(&b.0.as_str()));
    };
    sorted(&mut border);
    sorted(&mut padding);
    let tuple = |pairs: Vec<(PyValue, PyValue)>| {
        PyValue::Tuple(
            pairs
                .into_iter()
                .map(|(k, v)| PyValue::Tuple(vec![k, v]))
                .collect(),
        )
    };
    keys.border = Some(tuple(border));
    keys.padding = Some(tuple(padding));
    Ok(keys)
}

/// `" ".join(s.split())`.
pub(super) fn words(s: &str) -> String {
    s.split(py::is_space)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The last character of `s`, or None for "".
fn last(s: &str) -> Option<char> {
    s.chars().next_back()
}

/// `_is_link_flag`.
fn is_link_flag(f: &Flag) -> bool {
    matches!(f, Flag::Pair(k, _) if k == LINK_FLAG)
}

/// Whether `f` is a (kind, value) flag of `kind`: `flag_value((f,), kind) is not None` (no
/// flag the walk makes holds None).
fn is_kind(f: &Flag, kind: &str) -> bool {
    matches!(f, Flag::Pair(k, _) if k == kind)
}

/// `f in SHIFT_FLAGS or nested_shift(f)`.
fn is_shift(f: &Flag) -> bool {
    matches!(f, Flag::Str(s) if SHIFT_FLAGS.contains(&s.as_str())) || nested_shift(f).is_some()
}

/// `_near_black`: black, or near enough for Previewer to write no link colour on the page.
fn near_black(argb: Option<i64>) -> bool {
    argb.is_some_and(|c| [16, 8, 0].iter().all(|s| (c >> s) & 0xFF <= 0x1A))
}

/// `_draws_as_block(local, css)`: an inline element its CSS draws as a block.
pub(super) fn draws_as_block(local: &str, display: &str) -> bool {
    if is_cell_block(local) || is_cell(local) || is_body_block(local) {
        return false;
    }
    if is_table_part(local) || local == "table" {
        return false;
    }
    is_block_display(display)
}

/// `display in _BLOCK_DISPLAYS`.
pub(super) fn is_block_display(display: &str) -> bool {
    matches!(
        display,
        "block"
            | "list-item"
            | "table"
            | "table-row"
            | "table-caption"
            | "flex"
            | "grid"
            | "flow-root"
    )
}

/// The bytes of text a flag set holds, charged when a segment takes a copy of it.
fn flags_bytes(flags: &Flags) -> usize {
    fn value(v: &PyValue) -> usize {
        match v {
            PyValue::Str(s) => s.len(),
            PyValue::List(items) | PyValue::Tuple(items) | PyValue::Set(items) => {
                items.iter().map(value).fold(0, usize::saturating_add)
            }
            PyValue::Dict(pairs) => pairs
                .iter()
                .map(|(k, v)| value(k).saturating_add(value(v)))
                .fold(0, usize::saturating_add),
            _ => 0,
        }
    }
    flags
        .iter()
        .map(|f| match f {
            Flag::Str(s) => s.len(),
            Flag::Pair(k, v) => k.len().saturating_add(value(v)),
        })
        .fold(0, usize::saturating_add)
}

/// `_own_anchor_ids(elem)`: its `id`, and an `<a>`'s `name`, each when not empty.
pub(super) fn own_anchor_ids(dom: &Dom, n: NodeId) -> impl Iterator<Item = &str> {
    let id = if dom.is_comment(n) {
        None
    } else {
        dom.attr(n, "id")
    };
    let name = if !dom.is_comment(n) && dom.tag(n) == "a" {
        dom.attr(n, "name")
    } else {
        None
    };
    id.into_iter().chain(name).filter(|s| !s.is_empty())
}

/// `_epub_types(elem)`: its `epub:type` words, lower case.
pub(super) fn epub_types(dom: &Dom, n: NodeId) -> Vec<String> {
    let raw = dom
        .attr_ns(n, OPS_NS, "type")
        .filter(|t| !t.is_empty())
        .or_else(|| plain_attr(dom, n, "epub:type"))
        .unwrap_or("");
    raw.to_lowercase()
        .split(py::is_space)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `_is_non_rendered(elem)`: `hidden`, a `<template>` or `<iframe>`, or an `epub:type` of a
/// navigation kind.
pub(super) fn is_non_rendered(dom: &Dom, n: NodeId) -> bool {
    if dom.attr(n, "hidden").is_some() {
        return true;
    }
    if matches!(dom.tag(n), "template" | "iframe") {
        return true;
    }
    epub_types(dom, n)
        .iter()
        .any(|t| t == "page-list" || t == "landmarks")
}

/// `_epub_switch_branch(elem)`: for an `<epub:switch>`, the ids of it and its cases, and its
/// first `<epub:default>`.
pub(super) fn epub_switch_branch(dom: &Dom, n: NodeId) -> Option<(Vec<String>, Option<NodeId>)> {
    let named = |m: NodeId, local: &str, prefixed: &str| match dom.qualified(m) {
        (Some(ns), tag) => ns == OPS_NS && tag == local,
        (None, tag) => tag == prefixed,
    };
    if dom.is_comment(n) || !named(n, "switch", "epub:switch") {
        return None;
    }
    let mut ids: Vec<String> = own_anchor_ids(dom, n).map(str::to_owned).collect();
    let mut default = None;
    for &child in dom.children(n) {
        if dom.is_comment(child) {
            continue;
        }
        if named(child, "default", "epub:default") {
            default.get_or_insert(child);
        } else {
            ids.extend(subtree_anchor_ids(dom, child));
        }
    }
    Some((ids, default))
}

/// `_subtree_anchor_ids(elem)`: the anchor ids of `n` and every element under it.
pub(super) fn subtree_anchor_ids(dom: &Dom, n: NodeId) -> Vec<String> {
    dom.subtree(n)
        .flat_map(|m| own_anchor_ids(dom, m))
        .map(str::to_owned)
        .collect()
}

/// `_nest_shift(cur, inherited, own)`: the shift this element sets inside one it inherits,
/// as a nested one ("sub@2"), "=" after the depth when it keeps the parent's size.
fn nest_shift(mut cur: Flags, inherited: &Flags, own: &[&str]) -> Flags {
    let depth = inherited.iter().filter(|f| is_shift(f)).count();
    if depth == 0 || own.is_empty() {
        return cur;
    }
    // Superscript wins over another shift, as it does on one run.
    let Some(shift) = SHIFT_FLAGS
        .iter()
        .chain([&BASELINE_SHIFT])
        .find(|f| own.contains(f))
    else {
        return cur;
    };
    let size = inherited.value(SIZE_FLAG);
    let keeps = if size.is_some() && cur.value(SIZE_FLAG) == size {
        "="
    } else {
        ""
    };
    let nested = format!("{shift}@{}{keeps}", depth + 1);
    cur.retain(|f| !matches!(f, Flag::Str(s) if own.contains(&s.as_str()) && !inherited.has(s)));
    cur.insert(Flag::Str(nested));
    cur
}

/// `_whole_baseline_dropped(parts, depth)`: a shifted element's parts without its children's
/// baseline shift when every part with text has it.
fn whole_baseline_dropped(parts: &mut [Segment], depth: usize) {
    let baseline = |flags: &Flags| {
        flags
            .iter()
            .find(|f| {
                nested_shift(f).is_some_and(|(s, d, _)| {
                    s == BASELINE_SHIFT && usize::try_from(d).is_ok_and(|d| d == depth + 1)
                })
            })
            .cloned()
    };
    let mut any = false;
    for s in parts.iter().filter(|s| !s.text.is_empty()) {
        if baseline(&s.flags).is_none() {
            return;
        }
        any = true;
    }
    if !any {
        return;
    }
    for s in parts {
        if let Some(b) = baseline(&s.flags) {
            s.flags.retain(|f| *f != b);
        }
    }
}

/// An inline element's own left and right margin (#781).
type Margins = [Option<(String, &'static str)>; 2];

/// What `_with_span_margins` reads from an inline element's `css`: none in vertical text or
/// on a floated element (whose margin places the float).
fn run_margins(css: Option<&Resolved>) -> Result<Margins, ItemError> {
    let Some(css) = css else {
        return Ok([None, None]);
    };
    if text_of(css.get("writing-mode")?).starts_with("vertical")
        || matches!(keyword(Some(css), "float")?.as_str(), "left" | "right")
    {
        return Ok([None, None]);
    }
    let left = css_run_margin(&text_of(css.get("margin-left")?));
    let right = css_run_margin(&text_of(css.get("margin-right")?));
    Ok([left, right])
}

/// `_css_emphasis(css)`, None without a resolved style. kfxgen raises where
/// `css_typography` or `css_link_colour` does.
fn css_emphasis(css: Option<&Resolved>) -> Result<Option<Emphasis>, ItemError> {
    css.map(|css| emphasis_of(|k| css.get(k))).transpose()
}

/// What `css_typography` reads.
const TYPOGRAPHY_READS: [&str; 7] = [
    "font-variant",
    "text-transform",
    "letter-spacing",
    "color",
    "text-orientation",
    "text-emphasis-style",
    "background-behind",
];

/// `_css_emphasis(css)` of a dict, `get(key)` giving `css.get(key)` charged: an element's
/// resolved style, or a `::first-letter` dict (`_initial`).
pub(super) fn emphasis_of<'v>(
    get: impl Fn(&str) -> Result<Option<&'v PyValue>, css::Error>,
) -> Result<Emphasis, ItemError> {
    let weight = py::strip(&text_of(get("font-weight")?)).to_lowercase();
    let bold = weight == "bolder" || parse_weight(Some(&PyValue::Str(weight))) >= BOLD_WEIGHT;
    let families = font_families(get("font-family")?);
    let mono = is_monospace(&families).then_some(families);
    let italic = parse_style(get("font-style")?);
    let font_size = get("font-size")?;
    let size = css_font_size(|_| font_size).cloned();
    let mut read = Vec::with_capacity(TYPOGRAPHY_READS.len());
    for key in TYPOGRAPHY_READS {
        read.push((key, get(key)?));
    }
    let t = css_typography(|k| read.iter().find(|(r, _)| *r == k).and_then(|(_, v)| *v))?;
    let s = |v: &str| PyValue::Str(v.to_owned());
    let typography = [
        t.small_caps.map(s),
        t.transform.map(s),
        t.spacing
            .map(|(mag, unit)| PyValue::Tuple(vec![PyValue::Str(mag), s(unit)])),
        t.colour.map(PyValue::Int),
        t.orientation.map(s),
        t.emphasis.map(PyValue::Str),
    ];
    let colour = text_of(get("color")?);
    let link_colour = css_link_colour(if colour.is_empty() { "black" } else { &colour })?;
    Ok(Emphasis {
        bold,
        italic,
        mono,
        size,
        typography,
        link_colour,
    })
}

/// What an element's [`Job`] is doing.
enum Kind {
    /// Its children, then the `<q>`'s close mark if it is one.
    Normal(Option<String>),
    /// An `<epub:switch>`: its default, if it has one and it is not walked yet.
    Switch(Option<NodeId>),
    /// A `<ruby>`: its base so far is in the job's buffer (`_ruby_parts`).
    Ruby,
    /// A tate-chu-yoko: its text, and the flags of each piece of its content with words.
    Tcy { text: String, worded: Vec<Flags> },
    /// A turned text: its content goes to the job's buffer; the `<q>`'s close mark.
    Turned {
        mode: &'static str,
        close: Option<String>,
    },
}

/// What follows the child a [`Job`] just had walked.
enum After {
    Nothing,
    /// Its tail.
    Tail(NodeId),
    /// A space, then its tail (a block walked inline).
    Spaced(NodeId),
    /// Its parts' flags read for a tate-chu-yoko, and its tail's.
    Worded(NodeId),
}

/// One element of the walk whose children are being walked: one call of `_walk_inline`
/// open on kfxgen's stack.
struct Job {
    n: NodeId,
    kind: Kind,
    /// Its flags (`cur`), which its content and children take.
    cur: Flags,
    /// Its emphasis, its children's `parent_emphasis`.
    emphasis: Option<Emphasis>,
    own_shifts: Vec<&'static str>,
    depth: usize,
    /// The buffer its parts go to, and the one its children's go to.
    buf: usize,
    inner: usize,
    /// Where its parts start in `buf`.
    start: usize,
    /// Its next child to look at.
    next: usize,
    after: After,
    /// Drawn as a block; a table cell inside the block.
    line: bool,
    cell: bool,
    /// Its own left and right margin, for its first and last runs (#781), or what reading
    /// them raised, which kfxgen raises once the element is walked.
    margins: Margins,
}

/// What a child is walked with: `_walk_inline`'s arguments from its parent.
struct Opening<'f> {
    flags: &'f Flags,
    root: bool,
    parent_emphasis: Option<&'f Emphasis>,
    depth: usize,
    buf: usize,
}

/// The inline walk over one book file, for one pass of its extraction: `_walk_inline` with
/// the file's style resolver and its href as `base_href`. It keeps per-element answers
/// between calls, and the `<q>` marks of the file.
pub struct Walk<'a, 's> {
    file: &'a File,
    dom: &'a Dom,
    resolver: &'a Resolver<'a>,
    serials: &'s mut Serials,
    hidden: Vec<Bit>,
    last_shown: Vec<Last>,
    text_before: Vec<Last>,
    /// `_is_all_its_link_shows`: each element's one shown child (`Shows`), and whether every
    /// step from the link down to an element shows only it (`reach`).
    shows: Vec<Shows>,
    reach: Vec<Bit>,
    /// Elements and children the link check has looked at (`link_work`).
    link_work: u64,
    /// Elements whose `data-kfxgen-horizontal`/`-vertical` marks `_turned_parts` took off
    /// (it pops them from the tree).
    unturned: Vec<bool>,
    /// `_Q_DOCUMENT`'s marks for this file, once a `<q>` asks.
    quotes: Option<Result<QMarks, Raised>>,
    /// Write each `<math>` as its text, not refuse it (`ConvertOptions::unsupported_as_text`).
    math_as_text: bool,
    /// The `<math>`s written as text so far in this file.
    math_texts: Cell<usize>,
    /// Write an `<img>` with a `data:` source as its alt text, not refuse it.
    data_pictures_as_text: bool,
    /// The `<img>`s written as their alt text so far in this file.
    picture_texts: Cell<usize>,
}

impl<'a, 's> Walk<'a, 's> {
    pub fn new(file: &'a File, resolver: &'a Resolver<'a>, serials: &'s mut Serials) -> Self {
        let n = file.dom.node_count();
        Walk {
            file,
            dom: &file.dom,
            resolver,
            serials,
            hidden: vec![Bit::Unknown; n],
            last_shown: vec![Last::Unknown; n],
            text_before: vec![Last::Unknown; n],
            shows: vec![Shows::Unknown; n],
            reach: vec![Bit::Unknown; n],
            link_work: 0,
            unturned: vec![false; n],
            quotes: None,
            math_as_text: false,
            math_texts: Cell::new(0),
            data_pictures_as_text: false,
            picture_texts: Cell::new(0),
        }
    }

    /// Writes each `<img>` with a `data:` source as its alt text instead of refusing the file.
    /// An SVG `<image>` or a CSS background with one is refused still.
    #[must_use]
    pub fn data_pictures_as_text(mut self, on: bool) -> Self {
        self.data_pictures_as_text = on;
        self
    }

    /// Whether `img` is a `data:` picture this walk writes as its alt text.
    pub(super) fn is_data_picture_as_text(&self, img: NodeId) -> bool {
        self.data_pictures_as_text && is_data_uri(self.dom.attr(img, "src").unwrap_or(""))
    }

    /// How many `<img>`s this walk has written as their alt text.
    pub fn picture_texts(&self) -> usize {
        self.picture_texts.get()
    }

    /// Writes each `<math>` as its `alttext`, or its own text without it, instead of refusing
    /// the file.
    #[must_use]
    pub fn math_as_text(mut self, on: bool) -> Self {
        self.math_as_text = on;
        self
    }

    /// How many `<math>`s this walk has written as text.
    pub fn math_texts(&self) -> usize {
        self.math_texts.get()
    }

    /// Whether a `<math>` is written as text.
    pub(super) fn writes_math_as_text(&self) -> bool {
        self.math_as_text
    }

    /// How many elements and children the link check (`_is_all_its_link_shows`) has looked
    /// at so far, for tests that bound its work.
    pub fn link_work(&self) -> u64 {
        self.link_work
    }

    /// The book's serial counters.
    pub fn serials(&mut self) -> &mut Serials {
        self.serials
    }

    /// The book file this walk is over.
    pub(super) fn file(&self) -> &'a File {
        self.file
    }

    /// The file's style resolver.
    pub(super) fn resolver(&self) -> &'a Resolver<'a> {
        self.resolver
    }

    /// `_is_hidden(elem, style_resolver)`, kept per element.
    pub(super) fn hidden(&mut self, n: NodeId) -> Result<bool, ItemError> {
        self.is_hidden(n, None)
    }

    /// `_walk_inline(elem, style_resolver=…, base_href=…)`, as a block calls
    /// it: `n`'s inline content, `n` itself read as the block (its own shift, hiding,
    /// direction and drawn-as-block display are not its runs').
    ///
    /// kfxgen recurses once per nested element; here each element open is a [`Job`] on a
    /// stack, and the parts of a ruby's base, a tate-chu-yoko's or a turned text's content go
    /// to a buffer of their own until the element is done.
    ///
    /// Errors: [`ItemError::Raised`] where kfxgen raises (it leaves the spine item out);
    /// [`Error::Unsupported`] for a `<math>`; [`Error::TooLarge`] past [`MAX_DEPTH`] levels of
    /// nesting, or once the file's text budget is spent.
    ///
    /// No caller in kfxgen passes `split_tables`, so the port has no such argument and no
    /// table parts: a table in the content is walked as kfxgen walks it then.
    pub fn inline(&mut self, n: NodeId) -> Result<Vec<Segment>, ItemError> {
        self.walk_inline(n, &Flags::default(), true)
    }

    /// `_walk_inline(child, flags, style_resolver, is_root=False, base_href=…)`, as the block
    /// walk calls it for a container's inline child: no `parent_emphasis` (the walk reads the
    /// parent's own).
    pub(super) fn inline_child(
        &mut self,
        n: NodeId,
        flags: &Flags,
    ) -> Result<Vec<Segment>, ItemError> {
        self.walk_inline(n, flags, false)
    }

    fn walk_inline(
        &mut self,
        n: NodeId,
        flags: &Flags,
        root: bool,
    ) -> Result<Vec<Segment>, ItemError> {
        let mut bufs = vec![Vec::new()];
        let mut stack: Vec<Job> = Vec::new();
        let root = Opening {
            flags,
            root,
            parent_emphasis: None,
            depth: 0,
            buf: 0,
        };
        if let Some(job) = self.begin(n, root, &mut bufs)? {
            stack.push(job);
        }
        while let Some(top) = stack.last_mut() {
            crate::cancel::check()?;
            match self.step(top, &mut bufs)? {
                Some(child) => {
                    let top = &stack[stack.len() - 1];
                    let opening = Opening {
                        flags: &top.cur,
                        root: false,
                        parent_emphasis: top.emphasis.as_ref(),
                        depth: top.depth + 1,
                        buf: top.inner,
                    };
                    if let Some(job) = self.begin(child, opening, &mut bufs)? {
                        stack.push(job);
                    }
                }
                None => {
                    let Some(job) = stack.pop() else { break };
                    if let Some(again) = self.finish(job, &mut bufs)? {
                        stack.push(again);
                    }
                }
            }
        }
        Ok(bufs.swap_remove(0))
    }

    fn unsupported(&self, feature: &'static str) -> ItemError {
        ItemError::Error(Error::Unsupported {
            feature,
            file: self.file.href.clone(),
        })
    }

    /// A segment of `text` with a copy of `flags`, the copy charged.
    fn run(&self, text: impl Into<String>, flags: &Flags) -> Result<Segment, ItemError> {
        self.resolver.charge(flags_bytes(flags))?;
        Ok(Segment {
            text: text.into(),
            flags: flags.clone(),
        })
    }

    fn mark(id: &str) -> Segment {
        make_anchor_mark(id)
    }

    /// `_with_span_margins(parts, css)`: the element's left margin on its first part with
    /// words and its right margin on its last (a picture's token is none), each once however
    /// many runs it is split into. Each margin added is charged as the copy it is.
    fn with_span_margins(
        &self,
        parts: &mut [Segment],
        [left, right]: [Option<(String, &'static str)>; 2],
    ) -> Result<(), ItemError> {
        let worded = |s: &Segment| !py::strip(&s.text).is_empty() && !IMG_TOKEN.is_match(&s.text);
        for (kind, value, last) in [
            (MARGIN_LEFT_FLAG, left, false),
            (MARGIN_RIGHT_FLAG, right, true),
        ] {
            let Some((mag, unit)) = value else {
                continue;
            };
            // The search is kfxgen's, once for each span round the parts: a unit for each
            // part looked at, charged before it is looked at.
            let n = parts.len();
            let mut at = None;
            for k in 0..n {
                let i = if last { n - 1 - k } else { k };
                self.resolver.charge(css::TEXT_UNIT)?;
                if worded(&parts[i]) {
                    at = Some(i);
                    break;
                }
            }
            if let Some(i) = at {
                self.resolver.charge(mag.len())?;
                with_run_margin(&mut parts[i].flags, kind, &mag, unit)?;
            }
        }
        Ok(())
    }

    fn line_start() -> Segment {
        Segment {
            text: String::new(),
            flags: [Flag::Str(LINE_START.to_owned())].into_iter().collect(),
        }
    }

    fn space() -> Segment {
        Segment {
            text: " ".to_owned(),
            flags: Flags::default(),
        }
    }

    /// `_is_hidden(elem, style_resolver)`, given `n`'s resolved style when the caller has it.
    fn is_hidden(&mut self, n: NodeId, css: Option<Option<&Resolved>>) -> Result<bool, ItemError> {
        match self.hidden[n.index()] {
            Bit::Yes => return Ok(true),
            Bit::No => return Ok(false),
            Bit::Unknown => {}
        }
        let hidden = if is_non_rendered(self.dom, n) {
            true
        } else {
            let display = match css {
                Some(css) => keyword(css, "display")?,
                None => keyword(self.resolver.resolve(n)?.as_ref(), "display")?,
            };
            display == "none"
        };
        self.hidden[n.index()] = if hidden { Bit::Yes } else { Bit::No };
        Ok(hidden)
    }

    /// `_last_shown(elem, style_resolver)`'s last character: a space for a `<br>`, an object
    /// mark for a picture, else the last character of its last text; None for nothing. A loop
    /// down the last children, each answer kept.
    fn last_shown(&mut self, n: NodeId) -> Result<Option<char>, ItemError> {
        if let Last::Known(c) = self.last_shown[n.index()] {
            return Ok(c);
        }
        if let Some(a) = self.shown_directly(n)? {
            return Ok(a);
        }
        // The element being looked inside, with its children not yet looked at from the end,
        // and the elements it is inside, innermost last.
        let mut top = (n, self.dom.children(n).len());
        let mut below: Vec<(NodeId, usize)> = Vec::new();
        loop {
            let answer = if top.1 == 0 {
                Some(last(self.dom.text(top.0)))
            } else {
                top.1 -= 1;
                let child = self.dom.children(top.0)[top.1];
                if let Some(c) = last(self.dom.tail(child)) {
                    Some(Some(c))
                } else {
                    match self.last_shown[child.index()] {
                        Last::Known(Some(c)) => Some(Some(c)),
                        Last::Known(None) => None,
                        Last::Unknown => match self.shown_directly(child)? {
                            Some(Some(c)) => Some(Some(c)),
                            Some(None) => None,
                            None => {
                                below.push(top);
                                top = (child, self.dom.children(child).len());
                                None
                            }
                        },
                    }
                }
            };
            // An answer for `top` closes it.
            let Some(a) = answer else {
                continue;
            };
            self.last_shown[top.0.index()] = Last::Known(a);
            match below.pop() {
                // Nothing there: the parent looks before it.
                Some(parent) if a.is_none() => top = parent,
                // Found, or nothing in `n`: every open element has it.
                parent => {
                    for (e, _) in parent.iter().chain(&below) {
                        self.last_shown[e.index()] = Last::Known(a);
                    }
                    return Ok(a);
                }
            }
        }
    }

    /// `_last_shown(m)` when it needs no look inside `m` (a comment, hidden, a `<br>`, a
    /// picture), kept; None when it does.
    fn shown_directly(&mut self, m: NodeId) -> Result<Option<Option<char>>, ItemError> {
        let direct = if self.dom.is_comment(m) || self.is_hidden(m, None)? {
            Some(None)
        } else {
            match self.dom.tag(m) {
                "br" => Some(Some(' ')),
                "img" | "svg" | "math" | "object" | "video" => Some(Some(OBJECT)),
                _ => None,
            }
        };
        if let Some(a) = direct {
            self.last_shown[m.index()] = Last::Known(a);
        }
        Ok(direct)
    }

    /// `_text_before(node, style_resolver)`'s last character: the nearest text before `node`
    /// in its block, through the inline elements around it; None at the block's start. Each
    /// node passed on the way is given the answer.
    fn text_before(&mut self, node: NodeId) -> Result<Option<char>, ItemError> {
        let mut passed = Vec::new();
        let mut node = node;
        let answer = loop {
            if let Last::Known(c) = self.text_before[node.index()] {
                break c;
            }
            passed.push(node);
            if let Some(sib) = self.dom.prev_sibling(node) {
                if let Some(c) = last(self.dom.tail(sib)) {
                    break Some(c);
                }
                if let Some(c) = self.last_shown(sib)? {
                    break Some(c);
                }
                node = sib;
                continue;
            }
            let parent = self.dom.parent(node);
            if let Some(c) = parent.and_then(|p| last(self.dom.text(p))) {
                break Some(c);
            }
            match parent {
                Some(p) if is_link_inline(self.dom.tag(p)) => node = p,
                _ => break None,
            }
        };
        for n in passed {
            self.text_before[n.index()] = Last::Known(answer);
        }
        Ok(answer)
    }

    /// `_is_all_its_link_shows(elem, style_resolver)`: whether `elem` is all the link around
    /// it shows. kfxgen looks again at every element from the link down for each `elem`; the
    /// port keeps each element's step (`shows`) and whether an element is reached from its
    /// link (`reach`), so each element's children are looked at once per walk.
    fn is_all_its_link_shows(&mut self, elem: NodeId) -> Result<bool, ItemError> {
        let dom = self.dom;
        let Some(link) = dom
            .ancestors(elem)
            .find(|&a| !dom.is_comment(a) && dom.tag(a) == "a")
        else {
            return Ok(false);
        };
        for &k in dom.children(elem) {
            if !dom.is_comment(k) && !self.is_hidden(k, None)? {
                return Ok(false);
            }
        }
        let has_text = |s: &str| !py::strip(s).is_empty();
        if !has_text(dom.text(elem)) && !dom.children(elem).iter().any(|&k| has_text(dom.tail(k))) {
            return Ok(false);
        }
        let ahead = self.text_before(link)?;
        let lead_goes = ahead.is_none_or(|c| COLLAPSING.contains(&c));
        // The steps (parent, child) from `elem` up to the link or to an element whose answer
        // is known; then taken from the top down, as kfxgen does, until one fails. There is no
        // `<a>` between the link and `elem`, so each element on the way has this link, and
        // its step and answer hold for every `elem` below it.
        let mut steps = Vec::new();
        let below_link = || dom.ancestors(elem).take_while(|&a| a != link);
        let nodes = std::iter::once(elem).chain(below_link());
        let parents = below_link().chain(std::iter::once(link));
        let mut reached = true;
        for (node, parent) in nodes.zip(parents) {
            steps.push((parent, node));
            self.link_work += 1;
            if parent == link {
                break;
            }
            match self.reach[parent.index()] {
                Bit::Yes => break,
                Bit::No => {
                    reached = false;
                    break;
                }
                Bit::Unknown => {}
            }
        }
        for &(parent, child) in steps.iter().rev() {
            reached = reached && self.shows(parent, lead_goes)? == Some(child);
            self.reach[child.index()] = if reached { Bit::Yes } else { Bit::No };
        }
        Ok(reached)
    }

    /// One step of `_is_all_its_link_shows` from `node`: the one element it shows, hidden ones
    /// left out, when its text and its children's tails all collapse (empty, or only leading
    /// collapsing white space where `lead_goes`); else None. Kept per element.
    fn shows(&mut self, node: NodeId, lead_goes: bool) -> Result<Option<NodeId>, ItemError> {
        match self.shows[node.index()] {
            Shows::One(child) => return Ok(Some(child)),
            Shows::No => return Ok(None),
            Shows::Unknown => {}
        }
        let dom = self.dom;
        self.link_work += dom.children(node).len() as u64;
        // All children looked at, as kfxgen's list does, before the count.
        let (mut shown, mut count) = (None, 0);
        for &k in dom.children(node) {
            if !dom.is_comment(k) && !self.is_hidden(k, None)? {
                shown = Some(k);
                count += 1;
            }
        }
        let goes = |text: &str, leading: bool| {
            text.is_empty() || (text.trim_matches(COLLAPSING).is_empty() && leading && lead_goes)
        };
        let answer = shown.filter(|&child| {
            count == 1 && goes(dom.text(node), true) && {
                let mut after = false;
                dom.children(node).iter().all(|&k| {
                    after = after || k == child;
                    goes(dom.tail(k), !after)
                })
            }
        });
        self.shows[node.index()] = match answer {
            Some(child) => Shows::One(child),
            None => Shows::No,
        };
        Ok(answer)
    }

    /// `_white_space_flags(elem, style_resolver, inherited)`.
    pub(super) fn white_space_flags(
        &self,
        n: NodeId,
        css: Option<&Resolved>,
        inherited: &Flags,
    ) -> Result<Vec<&'static str>, ItemError> {
        let value = keyword(css, "white-space")?;
        Ok(match value.as_str() {
            "" if self.dom.tag(n) == "pre" => vec![FLAG_PRE],
            "" => [FLAG_PRE, FLAG_PRE_LINE]
                .into_iter()
                .filter(|f| inherited.has(f))
                .collect(),
            "pre" | "pre-wrap" | "break-spaces" => vec![FLAG_PRE],
            "pre-line" => vec![FLAG_PRE_LINE],
            _ => Vec::new(),
        })
    }

    /// `_q_marks(q, style_resolver)`: (open, close) for a `<q>`.
    fn q_marks(&mut self, q: NodeId) -> Result<(String, String), ItemError> {
        let marks = match &self.quotes {
            Some(marks) => marks,
            None => {
                let resolver = self.resolver;
                let dom = self.dom;
                let marks = document_q_marks(dom, |e| -> Result<_, ItemError> {
                    let css = match resolver.resolve(e)? {
                        Some(r) => match r.get("q-css")? {
                            Some(PyValue::Dict(pairs)) => {
                                let get = |k: &str| {
                                    pairs.iter().find_map(|(key, v)| match (key, v) {
                                        (PyValue::Str(key), PyValue::Str(v)) if key == k => {
                                            Some(v.clone())
                                        }
                                        _ => None,
                                    })
                                };
                                Some(QCss {
                                    quotes: get("quotes"),
                                    before: get("before"),
                                    after: get("after"),
                                })
                            }
                            _ => None,
                        },
                        None => None,
                    };
                    Ok((css, resolver.lang_of(e)?))
                });
                self.quotes.insert(match marks {
                    Ok(m) => Ok(m),
                    Err(ItemError::Raised(r)) => Err(r),
                    Err(e) => return Err(e),
                })
            }
        };
        match marks {
            Ok(m) => Ok(m.get(&q).cloned().unwrap_or_default()),
            Err(r) => Err(ItemError::Raised(r.clone())),
        }
    }

    /// The start of `_walk_inline(elem, flags, …)` for one element, up to its children: what
    /// it writes first goes to `bufs[at.buf]`, and its job is returned; None when it is done
    /// already (a comment, hidden, a `<br>`).
    fn begin(
        &mut self,
        n: NodeId,
        at: Opening<'_>,
        bufs: &mut Vec<Vec<Segment>>,
    ) -> Result<Option<Job>, ItemError> {
        let dom = self.dom;
        if dom.is_comment(n) {
            // Markup, not content; the caller keeps its tail.
            return Ok(None);
        }
        if at.depth > MAX_DEPTH {
            return Err(ItemError::Error(Error::TooLarge {
                what: format!(
                    "{}: an element nested more than {MAX_DEPTH} levels inside a paragraph",
                    self.file.href
                ),
            }));
        }
        let out = at.buf;
        let own_css = self.resolver.resolve(n)?;
        if !at.root && self.is_hidden(n, Some(own_css.as_ref()))? {
            // Its ids keep their place; the caller keeps its tail (#256).
            for id in subtree_anchor_ids(dom, n) {
                bufs[out].push(Self::mark(&id));
            }
            return Ok(None);
        }
        let local = dom.tag(n);
        if local == "br" {
            for id in own_anchor_ids(dom, n) {
                bufs[out].push(Self::mark(id));
            }
            let flags = at.flags.without(&[FLAG_PRE, FLAG_PRE_LINE]);
            bufs[out].push(self.run(HARD_BREAK, &flags)?);
            return Ok(None);
        }
        let mut job = Job {
            n,
            kind: Kind::Normal(None),
            cur: Flags::default(),
            emphasis: None,
            own_shifts: Vec::new(),
            depth: at.depth,
            buf: out,
            inner: out,
            start: bufs[out].len(),
            next: 0,
            after: After::Nothing,
            line: false,
            cell: false,
            margins: [None, None],
        };
        if let Some((ids, default)) = epub_switch_branch(dom, n) {
            for id in &ids {
                bufs[out].push(Self::mark(id));
            }
            // The default is walked as the switch's parent's content would be.
            self.resolver.charge(flags_bytes(at.flags))?;
            job.kind = Kind::Switch(default);
            job.cur = at.flags.clone();
            job.emphasis = at.parent_emphasis.cloned();
            return Ok(Some(job));
        }
        let (cur, emphasis, own_shifts) =
            self.element_flags(n, at.flags, at.root, own_css.as_ref(), at.parent_emphasis)?;
        // Every element takes a copy of the flags around it.
        self.resolver.charge(flags_bytes(&cur))?;
        job.cur = cur;
        job.emphasis = emphasis;
        job.own_shifts = own_shifts;
        // A <span> drawn as a block is a line of the paragraph (#233). kfxgen reads the
        // display only for an element that is not the block itself.
        let display = if at.root {
            String::new()
        } else {
            keyword(own_css.as_ref(), "display")?
        };
        job.line = draws_as_block(local, &display);
        job.cell = is_cell(local) && !at.root;
        if job.line {
            bufs[out].push(Self::line_start());
        }
        if job.cell {
            bufs[out].push(Self::space());
        }
        for id in own_anchor_ids(dom, n) {
            bufs[out].push(Self::mark(id));
        }
        if local == "ruby" {
            let text = dom.text(n);
            bufs.push(Vec::new());
            job.inner = bufs.len() - 1;
            if !text.is_empty() {
                let part = self.run(text, &job.cur)?;
                bufs[job.inner].push(part);
            }
            job.kind = Kind::Ruby;
            return Ok(Some(job));
        }
        if local == "math" {
            if !self.math_as_text {
                return Err(self.unsupported("math"));
            }
            // Its text as a run of the paragraph; its children are not walked.
            let alt = py::strip(dom.attr(n, "alttext").unwrap_or_default());
            let text = if alt.is_empty() {
                words(&math_text(dom, n, 0))
            } else {
                words(alt)
            };
            self.resolver.charge(text.len())?;
            if !text.is_empty() {
                bufs[out].push(self.run(text, &job.cur)?);
            }
            for id in subtree_anchor_ids(dom, n) {
                bufs[out].push(Self::mark(&id));
            }
            self.math_texts.set(self.math_texts.get().saturating_add(1));
            return Ok(None);
        }
        // 縦中横, in a vertical-rl file only (mark_vertical_margins marked it).
        if !at.root
            && dom.attr(n, V_AUTHOR).is_some()
            && keyword(own_css.as_ref(), "text-combine-upright")? == "all"
        {
            let text = dom.itertext(n);
            // Read once per tate-chu-yoko; one inside another reads it again.
            self.resolver.charge(text.len())?;
            let tcy = words(&text);
            if !tcy.is_empty() {
                let mut worded = Vec::new();
                if !py::strip(dom.text(n)).is_empty() {
                    worded.push(job.cur.clone());
                }
                bufs.push(Vec::new());
                job.inner = bufs.len() - 1;
                job.kind = Kind::Tcy { text: tcy, worded };
                return Ok(Some(job));
            }
        }
        // Read where kfxgen's walk goes on past a ruby, an equation and a tate-chu-yoko.
        if !at.root && !job.line && !is_cell(local) {
            job.margins = run_margins(own_css.as_ref())?;
        }
        let turn = if self.unturned[n.index()] {
            None
        } else if dom.attr(n, HORIZONTAL).is_some() {
            Some("horizontal")
        } else if dom.attr(n, VERTICAL).is_some() {
            Some("vertical")
        } else {
            None
        };
        if let Some(mode) = turn
            && !at.root
            && is_turn_tag(local)
            && !matches!(
                keyword(own_css.as_ref(), "display")?.as_str(),
                "block" | "list-item" | "table" | "flex" | "grid"
            )
            // Previewer doesn't turn one in a table cell (QA's Q765 Y04).
            && !dom
                .ancestors(n)
                .any(|a| !dom.is_comment(a) && is_cell(dom.tag(a)))
            && self.begin_turned(&mut job, mode, bufs)?
        {
            return Ok(Some(job));
        }
        self.begin_normal(&mut job, bufs)?;
        Ok(Some(job))
    }

    /// `_walk_inline` past its special cases: the `<q>`'s open mark and the element's own
    /// text; its children come next.
    fn begin_normal(&mut self, job: &mut Job, bufs: &mut [Vec<Segment>]) -> Result<(), ItemError> {
        let dom = self.dom;
        let quote = if dom.tag(job.n) == "q" {
            Some(self.q_marks(job.n)?)
        } else {
            None
        };
        if let Some((open, _)) = &quote {
            let part = self.run(open.as_str(), &job.cur)?;
            bufs[job.buf].push(part);
        }
        let mut text = dom.text(job.n);
        if dom.tag(job.n) == "pre" {
            // HTML ignores a newline straight after <pre>; the XML parser keeps it.
            text = text
                .strip_prefix("\r\n")
                .or_else(|| text.strip_prefix('\n'))
                .unwrap_or(text);
        }
        if !text.is_empty() {
            let part = self.run(text, &job.cur)?;
            bufs[job.buf].push(part);
        }
        job.kind = Kind::Normal(quote.map(|(_, close)| close));
        job.next = 0;
        job.after = After::Nothing;
        Ok(())
    }

    /// The start of `_turned_parts(elem, cur, …, mode)`: false when it holds a picture, a
    /// ruby or an equation (it stays in the line). Like kfxgen, it then takes the turn marks
    /// off every element inside it, for good, and walks its content into a buffer of its own.
    /// When it stays in the line its marks stay too, so each marked element inside it looks
    /// over its own subtree again, as in kfxgen: at most depth × nodes in all.
    fn begin_turned(
        &mut self,
        job: &mut Job,
        mode: &'static str,
        bufs: &mut Vec<Vec<Segment>>,
    ) -> Result<bool, ItemError> {
        let dom = self.dom;
        let n = job.n;
        let inside = || dom.subtree(n).skip(1).filter(|&d| !dom.is_comment(d));
        if inside().any(|d| matches!(dom.tag(d), "img" | "svg" | "math" | "ruby")) {
            return Ok(false);
        }
        for d in inside() {
            self.unturned[d.index()] = true;
        }
        let quote = if dom.tag(n) == "q" {
            Some(self.q_marks(n)?)
        } else {
            None
        };
        bufs.push(Vec::new());
        job.inner = bufs.len() - 1;
        if let Some((open, _)) = &quote {
            let part = self.run(open.as_str(), &job.cur)?;
            bufs[job.inner].push(part);
        }
        // kfxgen's None text and tails are left out; an empty one would add nothing.
        if !dom.text(n).is_empty() {
            let part = self.run(dom.text(n), &job.cur)?;
            bufs[job.inner].push(part);
        }
        job.kind = Kind::Turned {
            mode,
            close: quote.map(|(_, close)| close),
        };
        Ok(true)
    }

    /// The next child of `job` to walk; None when `job` has no more.
    /// What `job` writes between its children (tails, a picture's ids, a cell block's spaces,
    /// a ruby's readings) is written on the way.
    fn step(
        &mut self,
        job: &mut Job,
        bufs: &mut [Vec<Segment>],
    ) -> Result<Option<NodeId>, ItemError> {
        let dom = self.dom;
        let kids = dom.children(job.n);
        loop {
            // What follows the child just walked.
            match std::mem::replace(&mut job.after, After::Nothing) {
                After::Nothing => {}
                After::Tail(child) => self.tail(job, child, job.inner, bufs)?,
                After::Spaced(child) => {
                    bufs[job.inner].push(Self::space());
                    self.tail(job, child, job.inner, bufs)?;
                }
                After::Worded(child) => {
                    let Kind::Tcy { worded, .. } = &mut job.kind else {
                        // INFALLIBLE: `After::Worded` is queued only by a tate-chu-yoko job.
                        unreachable!("only a tate-chu-yoko reads its children's words");
                    };
                    for s in bufs[job.inner].drain(..) {
                        if !py::strip(&s.text).is_empty() {
                            worded.push(s.flags);
                        }
                    }
                    if !py::strip(dom.tail(child)).is_empty() {
                        worded.push(job.cur.clone());
                    }
                }
            }
            if let Kind::Switch(default) = &mut job.kind {
                return Ok(default.take());
            }
            let Some(&child) = kids.get(job.next) else {
                return Ok(None);
            };
            job.next += 1;
            let clocal = if dom.is_comment(child) {
                ""
            } else {
                dom.tag(child)
            };
            match &job.kind {
                // INFALLIBLE: a switch job returns before its children are walked.
                Kind::Switch(_) => unreachable!("answered above"),
                Kind::Ruby if clocal == "rt" => {
                    self.ruby_reading(job, child, bufs)?;
                    self.tail(job, child, job.inner, bufs)?;
                }
                Kind::Ruby if clocal == "rp" => self.tail(job, child, job.inner, bufs)?,
                Kind::Ruby | Kind::Turned { .. } => {
                    job.after = After::Tail(child);
                    return Ok(Some(child));
                }
                Kind::Tcy { .. } => {
                    job.after = After::Worded(child);
                    return Ok(Some(child));
                }
                Kind::Normal(_) => {
                    if matches!(clocal, "img" | "svg") && self.is_hidden(child, None)? {
                        // A hidden picture, as hidden text: only its ids (#428).
                        for id in subtree_anchor_ids(dom, child) {
                            bufs[job.buf].push(Self::mark(&id));
                        }
                    } else if clocal == "img" {
                        for id in own_anchor_ids(dom, child) {
                            bufs[job.buf].push(Self::mark(id));
                        }
                        let token = self.picture_token(child, Some(job.n))?;
                        // Only a link carries over: tapping the picture follows it (#355).
                        let link: Flags = job
                            .cur
                            .iter()
                            .filter(|f| is_link_flag(f))
                            .cloned()
                            .collect();
                        let part = self.run(token, &link)?;
                        bufs[job.buf].push(part);
                    } else if clocal == "svg" {
                        for id in own_anchor_ids(dom, child) {
                            bufs[job.buf].push(Self::mark(id));
                        }
                        self.svg_parts(child, &mut bufs[job.buf])?;
                    } else if is_cell_block(clocal) || clocal == "option" {
                        // A block walked inline: its edges are a word boundary (#279, #477).
                        bufs[job.buf].push(Self::space());
                        job.after = After::Spaced(child);
                        return Ok(Some(child));
                    } else {
                        job.after = After::Tail(child);
                        return Ok(Some(child));
                    }
                    self.tail(job, child, job.buf, bufs)?;
                }
            }
        }
    }

    /// The token of a visible `<img>` inside `parent`: its `src` resolved against the file, its
    /// alt, and the size, float and extras its markup and CSS give. The text it copies is
    /// charged. A `data:` source is refused before anything is copied.
    pub(super) fn picture_token(
        &self,
        img: NodeId,
        parent: Option<NodeId>,
    ) -> Result<String, ItemError> {
        self.token(img, Some(parent))
    }

    /// The token `_emit_fostered` builds for an `<img>` outside a table's cells: as
    /// [`Self::picture_token`], but its size hint as the markup gives it and no float
    /// (`_make_img_token(src, alt, _img_size_hint(...), None, extras)`).
    pub(super) fn picture_token_unfloated(&self, img: NodeId) -> Result<String, ItemError> {
        self.token(img, None)
    }

    /// The token of `img`, floated inside `float_in` when that is given.
    fn token(&self, img: NodeId, float_in: Option<Option<NodeId>>) -> Result<String, ItemError> {
        let dom = self.dom;
        let src = dom.attr(img, "src").unwrap_or("");
        let alt = dom.attr(img, "alt").unwrap_or("");
        if is_data_uri(src) {
            if !self.data_pictures_as_text {
                return Err(self.unsupported(DATA_URI));
            }
            // The alt as the text there, and not the source, which is not copied.
            self.resolver.charge(alt.len())?;
            self.picture_texts
                .set(self.picture_texts.get().saturating_add(1));
            return Ok(alt.to_owned());
        }
        self.resolver.charge(src.len().saturating_add(alt.len()))?;
        let href = resolve_img_src(&self.file.href, src);
        let css = self.resolver.resolve(img)?;
        let size = img_size_hint(dom, img, css.as_ref())?;
        let (side, size) = match float_in {
            Some(parent) => img_float(self.resolver, dom, img, css.as_ref(), parent, size)?,
            None => (None, size),
        };
        let extra = img_inline_extras(dom, img, css.as_ref())?;
        Ok(img_token(
            &href,
            alt,
            size.as_deref(),
            side,
            extra.as_deref(),
        ))
    }

    /// What a visible `<svg>` writes after its ids: a picture for each `<image>` it draws (the
    /// href as written), then each of its `<text>`s' words, with that text's ids, between
    /// spaces. One that draws shapes only is refused (kfxgen draws it as a picture, #709), and
    /// one with a `data:` picture, before anything is copied.
    fn svg_parts(&self, svg: NodeId, buf: &mut Vec<Segment>) -> Result<(), ItemError> {
        let dom = self.dom;
        if svg_draws_shapes_only(dom, svg) {
            return Err(self.unsupported("SVG pictures"));
        }
        let refs = svg_image_refs(dom, svg);
        if refs.iter().any(|href| is_data_uri(href)) {
            return Err(self.unsupported(DATA_URI_DRAWN));
        }
        for href in refs {
            self.resolver.charge(href.len())?;
            buf.push(Segment {
                text: img_token(href, "", Some(SVG_IMAGE_SIZE), None, None),
                flags: Flags::default(),
            });
        }
        for (text, node) in svg_text_paragraphs(dom, svg) {
            buf.push(Self::space());
            for id in subtree_anchor_ids(dom, node) {
                buf.push(Self::mark(&id));
            }
            buf.push(Segment {
                text: format!("{text} "),
                flags: Flags::default(),
            });
        }
        Ok(())
    }

    /// `if child.tail: parts.append((child.tail, cur))`: the tail sits inside `job`'s element,
    /// so it carries `cur` (#59).
    fn tail(
        &self,
        job: &Job,
        child: NodeId,
        to: usize,
        bufs: &mut [Vec<Segment>],
    ) -> Result<(), ItemError> {
        let tail = self.dom.tail(child);
        if !tail.is_empty() {
            let part = self.run(tail, &job.cur)?;
            bufs[to].push(part);
        }
        Ok(())
    }

    /// An `<rt>` in `_ruby_parts`: its reading on each run of the base before it, then the
    /// base and the `<rt>`'s ids written.
    fn ruby_reading(
        &mut self,
        job: &Job,
        rt: NodeId,
        bufs: &mut [Vec<Segment>],
    ) -> Result<(), ItemError> {
        let dom = self.dom;
        let reading = words(&dom.itertext(rt));
        let mut base = std::mem::take(&mut bufs[job.inner]);
        if !reading.is_empty() {
            let flag = make_ruby_flag(next(&mut self.serials.ruby), &reading);
            for s in &mut base {
                if !s.text.is_empty() {
                    self.resolver.charge(reading.len())?;
                    s.flags.insert(flag.clone());
                }
            }
        }
        bufs[job.buf].append(&mut base);
        for id in subtree_anchor_ids(dom, rt) {
            bufs[job.buf].push(Self::mark(&id));
        }
        Ok(())
    }

    /// The end of `_walk_inline` for `job`'s element once its children are walked. A turned
    /// text with no text in it is walked again as ordinary content: its job is returned.
    fn finish(
        &mut self,
        mut job: Job,
        bufs: &mut Vec<Vec<Segment>>,
    ) -> Result<Option<Job>, ItemError> {
        let dom = self.dom;
        let out = job.buf;
        match std::mem::replace(&mut job.kind, Kind::Normal(None)) {
            Kind::Switch(_) => {}
            Kind::Normal(close) => {
                if let Some(close) = close {
                    let part = self.run(close, &job.cur)?;
                    bufs[out].push(part);
                }
                if !job.own_shifts.is_empty() {
                    let shifts = job.cur.iter().filter(|f| is_shift(f)).count();
                    whole_baseline_dropped(&mut bufs[out][job.start..], shifts);
                }
                let margins = std::mem::take(&mut job.margins);
                self.with_span_margins(&mut bufs[out][job.start..], margins)?;
                // Close a cell with a boundary so the next one cannot fuse onto it (#128).
                if job.cell {
                    bufs[out].push(Self::space());
                }
                if job.line {
                    bufs[out].push(Self::line_start());
                }
            }
            Kind::Ruby => {
                let mut base = bufs.pop().unwrap_or_default();
                bufs[out].append(&mut base);
                if job.line {
                    bufs[out].push(Self::line_start());
                }
            }
            Kind::Tcy { text, worded } => {
                bufs.pop();
                // The style all its words share (QA's P748 X06, P748d D1).
                let mut own = match worded.split_first() {
                    Some((first, rest)) => {
                        let mut own = first.clone();
                        own.retain(|f| rest.iter().all(|w| w.contains(f)));
                        own
                    }
                    None => job.cur.clone(),
                };
                for d in dom.subtree(job.n).skip(1) {
                    for id in own_anchor_ids(dom, d) {
                        bufs[out].push(Self::mark(id));
                    }
                }
                own.insert(make_tcy_flag(next(&mut self.serials.tcy), &text));
                let part = self.run(OBJECT, &own)?;
                bufs[out].push(part);
            }
            Kind::Turned { mode, close } => {
                let mut inner = bufs.pop().unwrap_or_default();
                if let Some(close) = close {
                    inner.push(self.run(close, &job.cur)?);
                }
                let (mut text, spans, _) = normalize_runs_with_anchors(&inner);
                if py::strip(&text).is_empty() {
                    // It stays in the line, walked as ordinary content.
                    job.inner = out;
                    self.begin_normal(&mut job, bufs)?;
                    return Ok(Some(job));
                }
                let raw_last = inner.iter().rev().find_map(|s| last(&s.text));
                if raw_last.is_some_and(|c| COLLAPSING.contains(&c)) && !text.ends_with(' ') {
                    // Previewer keeps a space it ends with, inside it (QA's Q765 Y08, Y12).
                    text.push(' ');
                }
                for d in dom.subtree(job.n).skip(1) {
                    for id in own_anchor_ids(dom, d) {
                        bufs[out].push(Self::mark(id));
                    }
                }
                let flag = make_turn_flag(next(&mut self.serials.turn), mode, &text, &spans);
                let part = self.run(OBJECT, &[flag].into_iter().collect())?;
                bufs[out].push(part);
            }
        }
        Ok(None)
    }

    /// The flags `_walk_inline` gives `n`'s own content (`cur`), its emphasis (passed to its
    /// children as `parent_emphasis`) and the shifts it sets itself.
    fn element_flags(
        &mut self,
        n: NodeId,
        flags: &Flags,
        root: bool,
        own_css: Option<&Resolved>,
        parent_emphasis: Option<&Emphasis>,
    ) -> Result<(Flags, Option<Emphasis>, Vec<&'static str>), ItemError> {
        let dom = self.dom;
        let local = dom.tag(n);
        let mut cur = flags.without(&[FLAG_PRE, FLAG_PRE_LINE]);
        for f in self.white_space_flags(n, own_css, flags)? {
            cur.insert(Flag::Str(f.to_owned()));
        }
        let str_flag = |s: &str| Flag::Str(s.to_owned());
        if matches!(local, "em" | "i") {
            cur.insert(str_flag(FLAG_ITALIC));
        }
        if matches!(local, "strong" | "b") {
            cur.insert(str_flag(FLAG_BOLD));
        }
        // The shifts this element sets itself (#536).
        let mut own_shifts = Vec::new();
        if local == "sup" {
            cur.insert(str_flag(FLAG_SUPER));
            own_shifts.push(FLAG_SUPER);
        }
        if local == "sub" {
            cur.insert(str_flag(FLAG_SUB));
            own_shifts.push(FLAG_SUB);
        }
        let mut starts_link = false;
        if local == "a" {
            let href = dom.attr(n, "href").unwrap_or("");
            let target =
                resolve_link_target(href, &self.file.href).or_else(|| external_target(href));
            if let Some(target) = target {
                starts_link = true;
                // A link inside a link: the inner one wins, without the outer's noteref or
                // colour (#317, #728).
                cur.retain(|f| {
                    !is_link_flag(f)
                        && !matches!(f, Flag::Str(s) if s == NOTEREF_FLAG)
                        && !is_kind(f, LINK_COLOUR_FLAG)
                });
                cur.insert(make_link_flag(&target));
                if epub_types(dom, n).iter().any(|t| t == "noteref") {
                    cur.insert(str_flag(NOTEREF_FLAG));
                }
            }
        }
        let emphasis = css_emphasis(own_css)?;
        let lines: Vec<String> = match own_css {
            // CSS decides, tags included (#360 review).
            Some(css) if css.has("text-decoration") => text_of(css.get("text-decoration")?)
                .split(py::is_space)
                .filter(|w| !w.is_empty())
                .map(str::to_owned)
                .collect(),
            _ => {
                let mut lines = Vec::new();
                if matches!(local, "u" | "ins") {
                    lines.push("underline".to_owned());
                }
                if matches!(local, "s" | "strike" | "del") {
                    lines.push("line-through".to_owned());
                }
                lines
            }
        };
        if lines.iter().any(|l| l == "underline") {
            cur.insert(str_flag(FLAG_UNDERLINE));
        }
        if lines.iter().any(|l| l == "line-through") {
            cur.insert(str_flag(FLAG_STRIKE));
        }
        if !root {
            if let Some(css) = own_css {
                let align = text_of(css.get("vertical-align")?);
                let shift = parse_vertical_align(&align);
                match shift {
                    Some("super") => cur.insert(str_flag(FLAG_SUPER)),
                    Some("sub") => cur.insert(str_flag(FLAG_SUB)),
                    Some("text-top") => cur.insert(str_flag(FLAG_TEXT_TOP)),
                    Some("text-bottom") => cur.insert(str_flag(FLAG_TEXT_BOTTOM)),
                    _ => {}
                }
                match shift {
                    Some(s) if SHIFT_FLAGS.contains(&s) => own_shifts.push(s),
                    _ => {
                        if py::strip(&align).to_lowercase() == "baseline" {
                            // Inside a shift only (#638).
                            own_shifts.push(BASELINE_SHIFT);
                        }
                    }
                }
            }
            let computed;
            let parent_emphasis = match (parent_emphasis, dom.parent(n)) {
                (None, Some(p)) => {
                    computed = css_emphasis(self.resolver.resolve(p)?.as_ref())?;
                    computed.as_ref()
                }
                (pe, _) => pe,
            };
            if let (Some(e), Some(pe), Some(css)) = (&emphasis, parent_emphasis, own_css) {
                self.emphasis_flags(n, &mut cur, e, pe, css, starts_link)?;
            }
        }
        if matches!(local, "code" | "kbd" | "samp" | "tt")
            && !own_css.is_some_and(|c| c.has("font-family"))
        {
            cur.insert(make_mono_flag(&["monospace".to_owned()]));
        }
        if !root {
            let keys = inline_layer(dom, n, own_css)?;
            if keys.makes_a_run() {
                // Its own direction or border: a run over its whole text, its language in it
                // (#710's P02, #859's G08).
                let depth = 1 + cur.iter().filter(|f| is_kind(f, BIDI_FLAG)).count();
                let serial = next(&mut self.serials.bidi);
                cur.insert(make_bidi_flag(
                    serial,
                    i64::try_from(depth).unwrap_or(i64::MAX),
                    &keys.keys(),
                ));
            } else if let Some(lang) = keys.lang {
                // A language alone is a run style, as bold is.
                cur.retain(|f| !is_kind(f, LANG_FLAG));
                cur.insert(Flag::Pair(LANG_FLAG.to_owned(), PyValue::Str(lang)));
            }
        }
        let cur = nest_shift(cur, flags, &own_shifts);
        Ok((cur, emphasis, own_shifts))
    }

    /// The part of `_walk_inline` that compares an element's emphasis with its parent's:
    /// bold and italic starting or set back, monospace, size, typography and link colour.
    fn emphasis_flags(
        &mut self,
        n: NodeId,
        cur: &mut Flags,
        e: &Emphasis,
        pe: &Emphasis,
        css: &Resolved,
        starts_link: bool,
    ) -> Result<(), ItemError> {
        let str_flag = |s: &str| Flag::Str(s.to_owned());
        for (flag, not_flag, prop, now, before) in [
            (FLAG_BOLD, FLAG_NOT_BOLD, "font-weight", e.bold, pe.bold),
            (
                FLAG_ITALIC,
                FLAG_NOT_ITALIC,
                "font-style",
                e.italic,
                pe.italic,
            ),
        ] {
            if now && !before {
                cur.insert(str_flag(flag));
            } else if !now && (before || css.has(prop)) {
                // Normal here: under bold, or a <b>/<i> whose CSS says normal (#362).
                if cur.has(flag) {
                    cur.retain(|f| !matches!(f, Flag::Str(s) if s == flag));
                } else if before {
                    // The emphasis is the paragraph's own: say normal (#367 review).
                    cur.insert(str_flag(not_flag));
                }
            }
        }
        if e.mono != pe.mono {
            // Monospace starts, ends, or changes family (#242).
            cur.retain(|f| !is_kind(f, MONO_FLAG));
            if let Some(families) = &e.mono {
                cur.insert(make_mono_flag(families));
            }
        }
        if e.size != pe.size {
            // A size of its own, or back to its parent's (#241).
            cur.retain(|f| !is_kind(f, SIZE_FLAG));
            if let Some(size) = &e.size {
                cur.insert(make_size_flag(size.clone()));
            }
        }
        let spacing_normal = PyValue::Tuple(vec![
            PyValue::Str(SPACING_NORMAL.0.to_owned()),
            PyValue::Str(SPACING_NORMAL.1.to_owned()),
        ]);
        let unset = [
            Some(PyValue::Str("normal".to_owned())),
            Some(PyValue::Str("none".to_owned())),
            Some(spacing_normal),
            None,
            Some(PyValue::Str("mixed".to_owned())),
            Some(PyValue::Str("none".to_owned())),
        ];
        for (i, kind) in TYPOGRAPHY_FLAGS.into_iter().enumerate() {
            let (now, before) = (&e.typography[i], &pe.typography[i]);
            if kind == COLOUR_FLAG && cur.iter().any(is_link_flag) {
                // A link's own colour is the link's colour, `$576` (#728).
                if now.is_none() || e.link_colour == pe.link_colour {
                    continue;
                }
                let mut link_colour = e.link_colour;
                let behind = css.get("background-behind")?;
                if behind.is_none_or(|v| *v == PyValue::None) && near_black(link_colour) {
                    // On the page, black and near-black are no link colour.
                    link_colour = None;
                    if !self.is_all_its_link_shows(n)?
                        && cur.iter().any(|f| is_kind(f, LINK_COLOUR_FLAG))
                    {
                        // A black word inside a coloured link takes the link's colour.
                        continue;
                    }
                }
                if starts_link {
                    cur.retain(|f| !is_kind(f, kind));
                }
                cur.retain(|f| !is_kind(f, LINK_COLOUR_FLAG));
                let Some(now) = now else { continue };
                cur.insert(Flag::Pair(
                    LINK_COLOUR_FLAG.to_owned(),
                    PyValue::Tuple(vec![
                        link_colour.map_or(PyValue::None, PyValue::Int),
                        now.clone(),
                    ]),
                ));
                continue;
            }
            if now == before || (kind == COLOUR_FLAG && now.is_none()) {
                continue;
            }
            cur.retain(|f| !is_kind(f, kind));
            if let Some(value) = now.as_ref().or(unset[i].as_ref()) {
                cur.insert(Flag::Pair(kind.to_owned(), value.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::resolver::TextBudget;

    /// kfxgen cbdec7b's `test_its_padding_is_on_its_own_sides` (#859): an element of a
    /// vertical-rl file holds its padding in a block's slots (`_vertical_box`); its run's go
    /// back to their own sides (the left slot holds the top side's, the top slot the right
    /// side's), but not those of a vertical element in a horizontal block there.
    #[test]
    fn a_bordered_runs_padding_is_on_its_own_sides() {
        let s = |x: &str| PyValue::Str(x.to_owned());
        let side = || PyValue::Tuple(vec![s("solid"), PyValue::Float(0.72), s("rgb(0, 0, 0)")]);
        let budget = TextBudget::new();
        for (marks, want) in [
            ("", [("left", 2.0), ("top", 1.0)]),
            (
                r#" data-kfxgen-v-author="""#,
                [("right", 1.0), ("top", 2.0)],
            ),
            (
                r#" data-kfxgen-v-author="" data-kfxgen-vertical="1""#,
                [("left", 2.0), ("top", 1.0)],
            ),
        ] {
            let html = format!(
                "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><span{marks}>x</span></body></html>"
            );
            let dom = crate::dom::parse(html.as_bytes()).unwrap();
            let span = dom.descendants().find(|&n| dom.tag(n) == "span").unwrap();
            let css = Resolved::of(
                vec![
                    ("border-sides", PyValue::Tuple(vec![side(); 4])),
                    (
                        "padding-sides",
                        PyValue::Tuple(vec![s("1em"), s("0"), s("0"), s("2em")]),
                    ),
                    ("font-size", PyValue::Int(16)),
                ],
                &budget,
            );
            let keys = inline_layer(&dom, span, Some(&css)).unwrap();
            let Some(PyValue::Tuple(padding)) = keys.padding else {
                panic!("{marks}: no padding")
            };
            let got: Vec<(&str, f64)> = padding
                .iter()
                .filter_map(|p| match p.as_list()? {
                    [side, PyValue::Float(n)] if *n != 0.0 => Some((side.as_str()?, *n)),
                    _ => None,
                })
                .collect();
            assert_eq!(got, want, "{marks}");
        }
    }
}
