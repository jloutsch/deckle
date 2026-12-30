// SPDX-License-Identifier: GPL-3.0-only
//! The tree walk of `extract_blocks_from_html`: its closures `_walk`, `_walk_flow`,
//! `_walk_element`, `_walk_container` (with `_flush_inline` and `follow`), `_holds_blocks`,
//! `_is_block_at_body`, `_discard_listing`, `_emit_image_block`, `_emit_svg_blocks`,
//! `_walk_split_row`, `_inline_picture_parts`, and the module helpers they call
//! (`_is_nav_listing`, `_is_front_matter`, `_page_breaks`, `_clear_side`,
//! `_pictures_among_words`, `_lone_block_picture`, `_is_spacer`, `_anchors_follow_rows`,
//! `_row_align`, `_dedupe_keep_order`), at kfxgen `d43b54f`; among them, from `62ea586`, the blocks
//! drawn inline walked as spans (`_inline_blocks_as_spans`, `_styles_its_own_box`,
//! `_nonzero_length`, the wrapper `extract_blocks_from_html` that puts their tags back), and
//! from `987304d` the pictures in spans drawn as blocks walked as `<div>`s, splitting their
//! paragraph (`_picture_spans_as_blocks`, `_rename_by_display`, `_split_paragraph_piece`), and
//! from `cbdec7b` the inline-blocks that fill their line walked so too, a floated initial
//! moved into the first (`_line_share`, `_has_words_beside`, `_fills_its_line`,
//! `_initial_into_box`, `_opens_in_normal_space`, `_leaf_initial`, `_piece_initial`).
//! Lists are `lists.rs`, tables `tables.rs`.
//!
//! kfxgen recurses once per nested element (`_walk` → `_walk_flow` → `_walk_element` →
//! `_walk_container` → `_walk`, and `_discard_listing`); here each open call is a [`Frame`] on
//! a stack, and an element more than `MAX_DEPTH` below the `<body>` stops the file with
//! [`Error::TooLarge`]. `read_book` refuses any element deeper than `MAX_DEPTH` below the root,
//! so no tree it gives reaches that.

use std::collections::{HashMap, HashSet};

use deckle_limits::MAX_DEPTH;

use super::boxes::{Seen, box_padding};
use super::lists::Marker;
use super::lists::{Item, Lists, Native};
use super::rules::css_border;
use super::spacing::Noted;
use super::tables::{CellEnd, TableJob, Tables, add_ids, is_cell, is_non_text};
use super::{Block, BlockId, ExtractOptions, Field, dedupe, dict_set, s, strs, unsupported};
use crate::convert::block_bidi::{BlockBidi, start_end_align};
use crate::convert::block_style::compute_block_style;
use crate::convert::chapters::{file_writing_mode, too_many_blocks};
use crate::convert::initial::{initial, initial_into_box, with_initial};
use crate::convert::inline::{
    Walk, draws_as_block, epub_switch_branch, epub_types, is_block_display, is_body_block,
    is_non_rendered, keyword, own_anchor_ids, subtree_anchor_ids, text_of,
};
use crate::convert::inline_style::{
    FLAG_PRE, Flag, Flags, SIZE_FLAG, Segment, Span, make_anchor_mark, make_size_flag,
    normalize_runs_with_anchors, parse_css_length, span_margin_as_indent,
    without_negative_opening_margin,
};
use crate::convert::pictures::{
    DATA_URI_DRAWN, SVG_IMAGE_SIZE, css_background_image, displays_as_block, float_side,
    img_size_hint, img_token, is_data_uri, svg_draws_shapes_only, svg_image_refs,
    svg_text_paragraphs,
};
use crate::convert::resolver::{Resolved, Resolver};
use crate::convert::{Error, ItemError, Raised};
use crate::css::TEXT_UNIT;
use crate::dom::{Dom, NodeId, XHTML_NS};
use crate::generate::page_scale::em_percent;
use crate::generate::py;
use crate::pyvalue::{PyValue, truthy};

use crate::convert::inline::MATHML_NS;
const WEIGHT_NOT_A_NUMBER: Raised = Raised {
    exception: "ValueError",
    note: "_walk_split_row: int() of a cell's font-weight of digits int() does not read",
};
/// `_SOURCE_MARKED`, `_SOURCE_TOC`, `_SOURCE_FRONT`: kfxgen's marks of the book's own classes.
const SOURCE_MARKED: &str = "data-kfxgen-source";
const SOURCE_TOC: &str = "data-kfxgen-toc";
const SOURCE_FRONT: &str = "data-kfxgen-front";
pub(super) const HORIZONTAL: &str = "data-kfxgen-horizontal";
pub(super) const VERTICAL: &str = "data-kfxgen-vertical";

/// `block_tags`' local names (it holds each bare and in the XHTML namespace).
fn is_block_name(local: &str) -> bool {
    matches!(
        local,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "pre"
            | "li"
            | "ol"
            | "ul"
            | "dl"
            | "dt"
            | "dd"
            | "section"
            | "article"
            | "figure"
            | "table"
            | "caption"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "hr"
    ) || (is_body_block(local) && !matches!(local, "img" | "svg"))
}

/// `elem.tag in block_tags`: the qualified tag, so an element of another namespace is not one.
pub(super) fn is_block_tag(dom: &Dom, n: NodeId) -> bool {
    !dom.is_comment(n)
        && matches!(dom.namespace(n), None | Some(XHTML_NS))
        && is_block_name(dom.tag(n))
}

/// `_HEADING_TAGS`.
fn heading_level(local: &str) -> Option<i64> {
    Some(match local {
        "h1" => 1,
        "h2" => 2,
        "h3" => 3,
        "h4" => 4,
        "h5" => 5,
        "h6" => 6,
        _ => return None,
    })
}

/// `_FRONT_MATTER`.
fn is_front_matter_token(t: &str) -> bool {
    matches!(
        t,
        "dedication" | "epigraph" | "copyright" | "copyright-page" | "colophon"
    )
}

/// Whether `s` holds anything but Python's white space (`s.strip()` is not empty).
pub(super) fn has_words(s: &str) -> bool {
    !py::strip(s).is_empty()
}

/// What the walk leaves for the steps after it (spacing, trailing ids, anchor keys).
pub(super) struct Walked {
    pub(super) blocks: Vec<Block>,
    pub(super) pending_ids: Vec<String>,
    /// `rule_ids`: an `<hr>`'s own ids.
    pub(super) rule_ids: HashSet<String>,
    pub(super) listing_ids: HashSet<String>,
    pub(super) nav_listing_at: Vec<(usize, Vec<String>)>,
    pub(super) body: NodeId,
    pub(super) margins: HashMap<BlockId, [f64; 2]>,
    pub(super) paddings: HashMap<BlockId, [f64; 4]>,
    /// `tables_seen` and `notes_seen`: the first block of each table written otherwise than
    /// as one table block.
    pub(super) tables_seen: Vec<BlockId>,
    pub(super) notes_seen: Vec<BlockId>,
}

/// What `_walk_cell` sets aside before walking a cell and puts back after: the pending ids
/// (with how many of them are listed already), list markers, page break and clear.
pub(super) struct Aside {
    ids: Vec<String>,
    listed: usize,
    markers: Vec<Marker>,
    break_at: Option<usize>,
    clear_at: Option<(usize, &'static str)>,
}

/// `_walk_container(elem)` part-way through its children.
pub(super) struct Container {
    elem: NodeId,
    /// `is_block=_is_block_at_body`: the `<body>` holding loose text.
    at_body: bool,
    /// `ws`: the white-space flags its own text and tails take.
    ws: Flags,
    /// `among_words`: the pictures that run with its loose words.
    among: HashSet<NodeId>,
    /// `inline_parts`.
    parts: Vec<Segment>,
    /// Its next child, as an index into its children.
    next: usize,
    /// The child just walked as a block, whose tail comes next, and where its blocks began.
    walked: Option<NodeId>,
    walked_from: usize,
    /// `follow`: a row group whose empty anchors after a row name that row (#221).
    follow: bool,
    /// `row_block`, as its index in `blocks`, and the ids of the empty anchors after it not
    /// added to it yet (added together, in order, before anything else reads it).
    row: Option<usize>,
    row_ids: Vec<String>,
    depth: usize,
}

/// `_walk_split_row(row)` part-way through its cells.
pub(super) struct SplitRow {
    row: NodeId,
    /// The alignment its paragraphs take where they set none (`_row_align`).
    align: PyValue,
    start: usize,
    /// Its next child, as an index into its children.
    next: usize,
    /// The cell just walked and where its blocks began.
    cell: Option<(NodeId, usize)>,
    depth: usize,
}

/// One call of kfxgen's walk still open: what it does once the call it made returns.
pub(super) enum Frame {
    /// `_walk(elem)` after `_walk_flow(elem)`: front matter, a page break after it, and the
    /// break and clear noted, placed.
    WalkEnd {
        elem: NodeId,
        start: usize,
        after: bool,
    },
    /// `_walk_element`'s container branch after `_walk_container(elem)`.
    ContainerEnd {
        elem: NodeId,
        start: usize,
    },
    Container(Container),
    /// `_walk_list_item(li, native)` after `_walk_element(li)`.
    ListItemEnd {
        li: NodeId,
        list: NodeId,
        start: usize,
    },
    /// The `li` branch of `_walk_flow` after `_walk_element(li)`: an unused marker dropped.
    MarkerEnd {
        before: usize,
    },
    /// `_discard_listing(elem)` part-way through its children.
    Discard {
        elem: NodeId,
        next: usize,
        depth: usize,
    },
    /// `_walk_element`'s listing branch after `_discard_listing`.
    ListingEnd,
    /// The non-`li` branch of `_walk_flow` after `_walk_element(table)`: a table that made
    /// blocks but no table block is counted in `tables_seen` or `notes_seen`.
    TableSeen {
        elem: NodeId,
        start: usize,
    },
    /// A native table's block, after the fostered block or caption just walked.
    Table(Box<TableJob>),
    /// `_walk_cell(cell)` after its `_walk_element(cell)`, then the table it is building.
    CellEnd(Box<CellEnd>),
    SplitRow(SplitRow),
}

/// Memo slots per node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bit {
    Unknown,
    Yes,
    No,
}

#[cfg(test)]
thread_local! {
    /// Blocks [`Walker::new_block`] has made on this thread, for tests of the block limit.
    pub(crate) static BLOCKS_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) struct Walker<'o, 'w, 'a, 's> {
    pub(super) w: &'w mut Walk<'a, 's>,
    pub(super) dom: &'a Dom,
    pub(super) resolver: &'a Resolver<'a>,
    pub(super) opts: &'o ExtractOptions<'o>,
    /// Whether this file has contents targets ([`ExtractOptions::has_targets`], read once).
    pub(super) has_targets: bool,
    pub(super) blocks: Vec<Block>,
    next_id: usize,
    /// The native table cells made: each counts as a block against `blocks_left`.
    pub(super) cells: usize,
    pub(super) pending_ids: Vec<String>,
    /// `rule_ids`: an `<hr>`'s own ids, which name the rule.
    pub(super) rule_ids: HashSet<String>,
    listing_ids: HashSet<String>,
    /// How many of `pending_ids`, from the front, are in `listing_ids` already: kfxgen adds
    /// all of them after each listing, which is quadratic over many listings in a row.
    listed: usize,
    pub(super) nav_listing_at: Vec<(usize, Vec<String>)>,
    /// `break_at` and `clear_at`: indexes into `blocks`, kept as Python's plain integers (a
    /// later splice of `blocks` leaves them as they are, as kfxgen's does). Each holds at
    /// most one entry in kfxgen (it appends only to an empty list).
    break_at: Option<usize>,
    clear_at: Option<(usize, &'static str)>,
    pub(super) bidi: BlockBidi,
    /// Whether a node's subtree, itself included, holds an element of `block_tags`; a
    /// `<table>`; text or an element of `_NON_TEXT_TAGS` (its own tail counted, see
    /// [`Walker::shows`]).
    holds_block_tag: Vec<Bit>,
    holds_table: Vec<Bit>,
    shows: Vec<Bit>,
    pub(super) stack: Vec<Frame>,
    /// `margins` and `paddings`, and what working them out reads more than once.
    pub(super) noted: Noted,
    /// `pending_markers`, `list_ordinals`, `native_lists`, `cell_depth`.
    pub(super) lists: Lists,
    /// What `_make_box` has read in each block's text.
    pub(super) seen: HashMap<BlockId, Seen>,
    /// `leaf_cells`, `native_made`, `notes_tables`, `tables_seen`, `notes_seen`, and what the
    /// table code reads more than once.
    pub(super) tables: Tables,
    /// `split_paragraphs`: each paragraph split round its pictures ([`Renamed`]), and what its
    /// pieces of words carry from one to the next.
    split: HashMap<NodeId, Piece>,
}

/// A `split_paragraphs` entry past its paragraph: `[paragraph, words before its first picture
/// not yet flushed]`, and the third item `_piece_initial` appends at the first piece.
struct Piece {
    lead: bool,
    initial: PieceInitial,
}

/// A split `<p>`'s initial, as its first piece (of words, or a box) found it.
enum PieceInitial {
    /// No piece walked yet (the entry still of two items), or not a `<p>`.
    Unread,
    /// No drop cap, none with a size on its first run, or none repeated (`None`).
    Plain,
    /// `(drop, size)`: how many characters the drop cap takes, and the size of the run at 0.
    Drop(usize, PyValue),
}

/// The walk of one file: everything `extract_blocks_from_html` does before `_space_between`.
pub(super) fn walk(
    w: &mut Walk,
    opts: &ExtractOptions,
    spans: &InlineSpans,
    renamed: &Renamed,
) -> Result<Walked, ItemError> {
    let body = find_body(&w.file().dom);
    let mut walker = Walker::new(w, opts);
    walker.split = (renamed.split.iter())
        .map(|&(holder, lead)| {
            let initial = PieceInitial::Unread;
            (holder, Piece { lead, initial })
        })
        .collect();
    walker.walk_body(body, spans)?;
    // Each listing's index counts the space blocks before it, which `_space_between` takes
    // out.
    if !walker.nav_listing_at.is_empty() {
        let spaces: Vec<usize> = walker
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind() == Some("space"))
            .map(|(i, _)| i)
            .collect();
        for (at, _) in &mut walker.nav_listing_at {
            *at -= spaces.partition_point(|&i| i < *at);
        }
    }
    Ok(Walked {
        blocks: walker.blocks,
        pending_ids: walker.pending_ids,
        rule_ids: walker.rule_ids,
        listing_ids: walker.listing_ids,
        nav_listing_at: walker.nav_listing_at,
        body,
        margins: walker.noted.margins,
        paddings: walker.noted.paddings,
        tables_seen: walker.tables.seen,
        notes_seen: walker.tables.notes_seen,
    })
}

/// `element.find(".//{xhtml}body")`, then `.//body`, else the root: the first in document
/// order below the root.
fn find_body(dom: &Dom) -> NodeId {
    let root = dom.root();
    let below = || dom.descendants().filter(move |&n| n != root);
    below()
        .find(|&n| dom.qualified(n) == (Some(XHTML_NS), "body"))
        .or_else(|| below().find(|&n| dom.qualified(n) == (None, "body")))
        .unwrap_or(root)
}

/// The blocks drawn inline that one extraction walks as `<span>`s; dropped, it gives them
/// their own tags back (kfxgen's `extract_blocks_from_html`, in its `finally`).
pub struct InlineSpans<'a> {
    dom: &'a Dom,
    renamed: Vec<NodeId>,
}

impl Drop for InlineSpans<'_> {
    fn drop(&mut self) {
        for &n in &self.renamed {
            self.dom.walk_as_span(n, false);
        }
    }
}

/// `_INLINE_ABLE_TAGS`, by local name in any namespace.
fn is_inline_able(local: &str) -> bool {
    matches!(local, "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

/// `_nonzero_length(value)`: `re.match(r"\s*[-+]?(\d*\.?\d+)", str(value or ""))` and its
/// `float()` other than 0 (`\s` and `\d` as Python's, a digit of any script).
fn nonzero_length(v: Option<&PyValue>) -> bool {
    let value = text_of(v);
    let rest = value.trim_start_matches(py::is_space);
    let rest = rest.strip_prefix(['-', '+']).unwrap_or(rest);
    let digits = |s: &str| {
        s.char_indices()
            .find(|&(_, c)| py::digit_value(c).is_none())
            .map_or(s.len(), |(i, _)| i)
    };
    let whole = digits(rest);
    let after = &rest[whole..];
    let fraction = after.strip_prefix('.').map_or(0, digits);
    let number = if fraction > 0 {
        &rest[..whole + 1 + fraction]
    } else if whole > 0 {
        &rest[..whole]
    } else {
        return false;
    };
    py::py_float(number).is_some_and(|n| n != 0.0)
}

/// `_styles_its_own_box(css)`: side padding or margin, a border, a width, or an inline-block's
/// own text-align, which Previewer draws in a run of its own and kfxgen writes on no run.
fn styles_its_own_box(css: &Resolved, display: &str) -> Result<bool, ItemError> {
    let pads = box_padding(Some(css))?;
    let side = |key: &str| match &pads {
        PyValue::Dict(pairs) => truthy(
            pairs
                .iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v),
        ),
        _ => false,
    };
    // `str(css.get("width") or "auto")`: only a value that is there and not "auto" is a width.
    let width = text_of(css.get("width")?).into_owned();
    Ok(side("left")
        || side("right")
        || nonzero_length(css.get("margin-left")?)
        || nonzero_length(css.get("margin-right")?)
        || css_border(Some(css))?.is_some()
        || (!width.is_empty() && py::strip(&width).to_lowercase() != "auto")
        || (display == "inline-block" && has_words(&text_of(css.get("own-text-align")?))))
}

/// `_inline_blocks_as_spans(body, style_resolver, block_tags)`: each `<div>`, `<p>` or heading
/// below the file's body that its CSS draws `inline` or `inline-block`, holds no block, is no
/// spacer and draws no box of its own, named `span` until the returned value is dropped.
///
/// Innermost first, as kfxgen (`reversed(list(body.iterdescendants()))`), so an inline `<div>`
/// in another is a span by the time the outer one is looked through. Each element looked at
/// below a candidate, and what `_is_spacer` then reads, is charged to the file's text budget
/// before it is looked at: nested candidates look through the same elements once each.
/// Whether an element below is drawn as a block is worked out once: its tag is settled before
/// any candidate above it looks, so kfxgen's answer is the same each time it asks.
pub fn inline_blocks_as_spans<'a>(w: &Walk<'a, '_>) -> Result<InlineSpans<'a>, ItemError> {
    let dom = &w.file().dom;
    let resolver = w.resolver();
    let body = find_body(dom);
    let mut spans = InlineSpans {
        dom,
        renamed: Vec::new(),
    };
    let candidates: Vec<NodeId> = dom
        .subtree(body)
        .skip(1)
        .filter(|&n| !dom.is_comment(n) && is_inline_able(dom.tag(n)))
        .collect();
    let mut blocks: HashMap<NodeId, bool> = HashMap::new();
    'candidates: for elem in candidates.into_iter().rev() {
        crate::cancel::check()?;
        let Some(css) = resolver.resolve(elem)? else {
            continue;
        };
        let display = keyword(Some(&css), "display")?;
        if !matches!(display.as_str(), "inline" | "inline-block")
            || styles_its_own_box(&css, &display)?
        {
            continue;
        }
        for d in dom.subtree(elem).skip(1) {
            crate::cancel::check()?;
            resolver.charge(TEXT_UNIT)?;
            // A `<br>` is a line break in the words whatever display it has.
            if dom.is_comment(d) || dom.tag(d) == "br" {
                continue;
            }
            let block = match blocks.get(&d) {
                Some(&block) => block,
                None => {
                    let block = is_block_tag(dom, d)
                        || draws_as_block(
                            dom.tag(d),
                            &keyword(resolver.resolve(d)?.as_ref(), "display")?,
                        );
                    blocks.insert(d, block);
                    block
                }
            };
            if block {
                continue 'candidates;
            }
        }
        if is_spacer(dom, elem, |bytes| Ok(resolver.charge(bytes)?))? {
            continue;
        }
        dom.walk_as_span(elem, true);
        spans.renamed.push(elem);
    }
    Ok(spans)
}

/// The pictures in spans drawn as blocks and the inline-blocks that fill their line that one
/// extraction walks as `<div>`s, the floated initials it moves into them, and the paragraphs
/// it splits round them; dropped, it gives them their own tags and places back (kfxgen's
/// `extract_blocks_from_html`, in its `finally`), and the resolver forgets what it kept for
/// each initial moved, as it did when it moved them.
pub struct Renamed<'a> {
    dom: &'a Dom,
    resolver: &'a Resolver<'a>,
    /// The elements named `div` for now, in the order kfxgen renames them.
    divs: Vec<NodeId>,
    /// The initials moved into a box for now ([`initial_into_box`]).
    moved: Vec<NodeId>,
    /// `split_paragraphs`: each paragraph holding no block but its pictures, and whether words
    /// come before its first picture.
    split: Vec<(NodeId, bool)>,
}

impl Drop for Renamed<'_> {
    fn drop(&mut self) {
        for &n in &self.divs {
            self.dom.walk_as_div(n, false);
        }
        for &cap in self.moved.iter().rev() {
            self.dom.put_back(cap);
            for d in self.dom.subtree(cap) {
                self.resolver.forget(d);
            }
        }
    }
}

/// `_SPLIT_FOR_PICTURE_TAGS`, by local name in any namespace.
fn splits_for_picture(local: &str) -> bool {
    matches!(local, "p" | "div" | "blockquote")
}

/// `_rename_by_display(body, style_resolver, block_tags, renamed)`: the blocks drawn inline
/// named `span` ([`inline_blocks_as_spans`]), then the pictures in spans drawn as blocks and
/// the inline-blocks that fill their line named `div` ([`picture_spans_as_blocks`]), each
/// until its returned value is dropped.
pub fn rename_by_display<'a>(
    w: &Walk<'a, '_>,
) -> Result<(InlineSpans<'a>, Renamed<'a>), ItemError> {
    let spans = inline_blocks_as_spans(w)?;
    let dom = &w.file().dom;
    let renamed = picture_spans_as_blocks(dom, find_body(dom), w.resolver())?;
    Ok((spans, renamed))
}

/// `_picture_spans_as_blocks(body, style_resolver)` and the rest of `_rename_by_display`: each
/// element below `body` but an `<img>` that is no `<a href>`, is not floated, is a child of a
/// `<p>`, `<div>` or `<blockquote>`, and either its CSS draws as a block and it holds an
/// `<img>` (#851) or it is an inline-block that fills its line ([`fills_its_line`], #855),
/// named `div` until the returned value is dropped, so the walk splits the paragraph round it.
/// All are found first, then renamed, as kfxgen cbdec7b does: [`has_words_beside`] reads the
/// tags. Then each paragraph that holds no block but those: its lone floated initial moved
/// into the first ([`initial_into_box`]), and whether words come before the first.
///
/// Each element the search for an `<img>` below a candidate looks at, each sibling and each
/// node below it the look for words beside a line-wide box reads, each child of a paragraph
/// looked at for a block, and each node and the white space the look for words before its
/// first picture reads, is charged to the file's text budget: spans drawn as blocks nested
/// deep round many elements look through the same ones once each.
pub fn picture_spans_as_blocks<'a>(
    dom: &'a Dom,
    body: NodeId,
    resolver: &'a Resolver<'a>,
) -> Result<Renamed<'a>, ItemError> {
    let mut renamed = Renamed {
        dom,
        resolver,
        divs: Vec::new(),
        moved: Vec::new(),
        split: Vec::new(),
    };
    let below: Vec<NodeId> = dom
        .subtree(body)
        .skip(1)
        .filter(|&n| !dom.is_comment(n))
        .collect();
    // Whether the file is vertical-rl: kfxgen asks for each candidate; the answer is the same.
    let mut vertical = None;
    for elem in below {
        crate::cancel::check()?;
        let local = dom.tag(elem);
        // kfxgen resolves every element here, then tests the rest; the port tests first what
        // needs no style, and resolves only an element that can still be renamed. The fill
        // behind an element and its font size are the resolver's answers that hang on tags
        // or parents and are kept once asked; each is worked out up the ancestors to the
        // nearest one already answered. Every element renamed is resolved here, before any is
        // renamed, as in kfxgen (so a renamed span's own fill is not one a `<div>` draws), and
        // the one element moved, an initial, is resolved before `initial_into_box` moves it.
        // So the walk up from an element left out meets only tags and parents as they were,
        // up to one answered as kfxgen answered it, and gets kfxgen's answer whenever asked.
        if local == "img" || !draws_as_block(local, "block") {
            continue;
        }
        // A child of the paragraph itself: inside a link or an <em> the paragraph would still
        // be walked as words, round a <div>.
        if !dom
            .parent(elem)
            .is_some_and(|h| splits_for_picture(dom.tag(h)))
        {
            continue;
        }
        let mut holds_picture = None;
        if local == "a" {
            if dom.attr(elem, "href").is_some() {
                // A link: renamed, it was lost (QA's C21 on kfxgen #853).
                continue;
            }
            // An `<a>` never fills its line: it is renamed only round a picture.
            if !holds_img(dom, resolver, elem)? {
                continue;
            }
            holds_picture = Some(true);
        }
        let css = resolver.resolve(elem)?;
        let wide = fills_its_line(dom, resolver, elem, css.as_ref(), &mut vertical)?;
        if !(wide || draws_as_block(local, &keyword(css.as_ref(), "display")?)) {
            continue;
        }
        if float_side(css.as_ref())?.is_some() {
            continue;
        }
        if !wide {
            let holds = match holds_picture {
                Some(holds) => holds,
                None => holds_img(dom, resolver, elem)?,
            };
            if !holds {
                continue;
            }
        }
        renamed.divs.push(elem);
    }
    for &n in &renamed.divs {
        dom.walk_as_div(n, true);
    }
    let mut seen = HashSet::new();
    for i in 0..renamed.divs.len() {
        let div = renamed.divs[i];
        // INFALLIBLE: each was renamed only as a child of a paragraph.
        let Some(holder) = dom.parent(div) else {
            continue;
        };
        if !seen.insert(holder) {
            continue;
        }
        let mut holds_block = false;
        for &c in dom.children(holder) {
            resolver.charge(TEXT_UNIT)?;
            if !dom.walked_as_div(c) && is_block_tag(dom, c) {
                holds_block = true;
                break;
            }
        }
        if holds_block {
            continue;
        }
        if let Some(cap) = initial_into_box(dom, resolver, holder, div)? {
            renamed.moved.push(cap);
        }
        // Whether words come before the first picture: only those keep the first-line indent.
        let lead = words_before(dom, resolver, holder, div)?;
        renamed.split.push((holder, lead));
    }
    Ok(renamed)
}

/// Whether an `<img>` is below `elem` (`any(... for d in elem.iterdescendants())`), a unit
/// charged for each node looked at, up to the first.
fn holds_img(dom: &Dom, resolver: &Resolver, elem: NodeId) -> Result<bool, ItemError> {
    for d in dom.subtree(elem).skip(1) {
        crate::cancel::check()?;
        resolver.charge(TEXT_UNIT)?;
        if !dom.is_comment(d) && dom.tag(d) == "img" {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `_opens_in_normal_space(holder, style_resolver)`: whether the element holding a paragraph's
/// first letter has white-space normal (`white-space` read as kfxgen reads it, none as
/// normal). The letter is in the first text node, in document order, of
/// `.//text()[normalize-space(translate(., '\u00a0', ' '))]`: a character other than XPath's
/// white space (space, tab, carriage return, line feed) and the no-break space. A node's text
/// is its own; a tail is its parent's (lxml's `is_tail`). None found is normal. A unit for each
/// node looked at, and the white space read, are charged.
fn opens_in_normal_space(
    dom: &Dom,
    resolver: &Resolver,
    holder: NodeId,
) -> Result<bool, ItemError> {
    let letter = |s: &str| -> Result<bool, ItemError> {
        let space = s
            .char_indices()
            .find(|&(_, c)| !matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{a0}'))
            .map_or(s.len(), |(i, _)| i);
        resolver.charge(space)?;
        Ok(space < s.len())
    };
    // (node, entering): an element's text and children on entering, its tail on leaving.
    let mut stack = vec![(holder, true)];
    let mut owner = None;
    while let Some((m, entering)) = stack.pop() {
        crate::cancel::check()?;
        resolver.charge(TEXT_UNIT)?;
        if !entering || dom.is_comment(m) {
            if m != holder && letter(dom.tail(m))? {
                owner = dom.parent(m);
                break;
            }
            continue;
        }
        if letter(dom.text(m))? {
            owner = Some(m);
            break;
        }
        if m != holder {
            stack.push((m, false));
        }
        stack.extend(dom.children(m).iter().rev().map(|&c| (c, true)));
    }
    let Some(owner) = owner else {
        return Ok(true);
    };
    let space = match resolver.resolve(owner)? {
        Some(css) => text_of(css.get("white-space")?).into_owned(),
        None => String::new(),
    };
    Ok(space.is_empty() || py::strip(&space).to_lowercase() == "normal")
}

/// `_OWN_LINE_WIDTH`: the % width from which an inline-block takes a line of its own even with
/// words beside it (Previewer keeps 92% inline and splits 93%, QA's WE91-WE96 on kfxgen #858).
const OWN_LINE_WIDTH: f64 = 93.0;

/// `_line_share(local, css)`: the % of the line an element set `inline-block` takes, from its
/// % width (`parse_css_length`'s magnitude, read by `float()`); 0 for any other, for an `<a>`
/// and for a tag `_draws_as_block` refuses.
fn line_share(dom: &Dom, n: NodeId, css: Option<&Resolved>) -> Result<f64, ItemError> {
    if keyword(css, "display")? != "inline-block" {
        return Ok(0.0);
    }
    let local = dom.tag(n);
    if local == "a" || !draws_as_block(local, "block") {
        return Ok(0.0);
    }
    let width = match css {
        Some(css) => text_of(css.get("width")?).into_owned(),
        None => String::new(),
    };
    Ok(match parse_css_length(&width, false) {
        Some((mag, "$314")) => py::py_float(&mag).unwrap_or(0.0),
        _ => 0.0,
    })
}

/// `_fills_its_line(elem, local, css, style_resolver)`: whether an inline-block takes a line of
/// its own: half the line or more with no words beside it, or [`OWN_LINE_WIDTH`] or more; never
/// in a vertical-rl file (`_file_writing_mode` of its root, asked once and kept in `vertical`).
fn fills_its_line(
    dom: &Dom,
    resolver: &Resolver,
    n: NodeId,
    css: Option<&Resolved>,
    vertical: &mut Option<bool>,
) -> Result<bool, ItemError> {
    let share = line_share(dom, n, css)?;
    if share < 50.0 {
        return Ok(false);
    }
    let is_vertical = match *vertical {
        Some(v) => v,
        None => {
            let v = file_writing_mode(dom, resolver)? == "vertical-rl";
            *vertical = Some(v);
            v
        }
    };
    if is_vertical {
        return Ok(false);
    }
    Ok(share >= OWN_LINE_WIDTH || !has_words_beside(dom, resolver, n)?)
}

/// `_has_words_beside(box, style_resolver)`: whether words share `boxed`'s line in the source.
/// Its tail; then each following sibling up to an edge (a `<br>`, an element of
/// [`line_share`] 50 or more, or one drawn in a `_BLOCK_DISPLAYS` display), its words (or a
/// picture's stand-in, when it holds an `<img>` or `<svg>`) and tail; then each preceding
/// sibling's tail and, short of an edge, its words; with no edge before it, the parent's text.
/// kfxgen joins them all and strips the whole; the look here stops at the first that is not
/// white space, which gives the same answer. A unit for each sibling and each node below it
/// read, and the white space read, are charged.
fn has_words_beside(dom: &Dom, resolver: &Resolver, boxed: NodeId) -> Result<bool, ItemError> {
    let edge = |e: NodeId| -> Result<bool, ItemError> {
        resolver.charge(TEXT_UNIT)?;
        if dom.is_comment(e) {
            return Ok(false);
        }
        let css = resolver.resolve(e)?;
        Ok(dom.tag(e) == "br"
            || line_share(dom, e, css.as_ref())? >= 50.0
            || is_block_display(&keyword(css.as_ref(), "display")?))
    };
    // `content(e)`: its picture's stand-in, or its `itertext()` (none for a comment).
    let content = |e: NodeId| -> Result<bool, ItemError> {
        if dom.is_comment(e) {
            return Ok(false);
        }
        for d in dom.subtree(e) {
            crate::cancel::check()?;
            resolver.charge(TEXT_UNIT)?;
            if !dom.is_comment(d)
                && (matches!(dom.tag(d), "img" | "svg") || shows_words(resolver, dom.text(d))?)
            {
                return Ok(true);
            }
            if d != e && shows_words(resolver, dom.tail(d))? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if shows_words(resolver, dom.tail(boxed))? {
        return Ok(true);
    }
    let mut at = dom.next_sibling(boxed);
    while let Some(s) = at {
        if edge(s)? {
            break;
        }
        if content(s)? || shows_words(resolver, dom.tail(s))? {
            return Ok(true);
        }
        at = dom.next_sibling(s);
    }
    let mut at = dom.prev_sibling(boxed);
    while let Some(s) = at {
        if shows_words(resolver, dom.tail(s))? {
            return Ok(true);
        }
        if edge(s)? {
            return Ok(false);
        }
        if content(s)? {
            return Ok(true);
        }
        at = dom.prev_sibling(s);
    }
    // INFALLIBLE: a candidate is below the body.
    let parent = dom.parent(boxed).map_or("", |p| dom.text(p));
    shows_words(resolver, parent)
}

/// Whether `s` holds a character Python's `str.strip()` keeps; the white space before it, or
/// all of `s`, read and charged.
pub(in crate::convert) fn shows_words(resolver: &Resolver, s: &str) -> Result<bool, ItemError> {
    let space = s
        .char_indices()
        .find(|&(_, c)| !py::is_space(c))
        .map_or(s.len(), |(i, _)| i);
    resolver.charge(space)?;
    Ok(space < s.len())
}

/// `bool("".join(lead).strip())` of `_rename_by_display`'s `lead`: `holder`'s text, then the
/// text (`itertext()`) and tail of each child before `first`, in the tree as moved
/// ([`initial_into_box`]). A comment child adds its tail alone: its `itertext()` is none
/// (kfxgen cbdec7b, QA's R11 and M01-M03 on #858). Python's white space is a character at a
/// time, so the words of the pieces joined are the words of any one of them; the look stops
/// at the first. A unit for each node looked at, and the white space read, are charged.
fn words_before(
    dom: &Dom,
    resolver: &Resolver,
    holder: NodeId,
    first: NodeId,
) -> Result<bool, ItemError> {
    let words = |s: &str| shows_words(resolver, s);
    if words(dom.text(holder))? {
        return Ok(true);
    }
    for &c in dom.children(holder) {
        if c == first {
            break;
        }
        for d in dom.subtree(c) {
            crate::cancel::check()?;
            resolver.charge(TEXT_UNIT)?;
            if (!dom.is_comment(d) && words(dom.text(d))?) || (d != c && words(dom.tail(d))?) {
                return Ok(true);
            }
        }
        if words(dom.tail(c))? {
            return Ok(true);
        }
    }
    Ok(false)
}

impl<'o, 'w, 'a, 's> Walker<'o, 'w, 'a, 's> {
    /// A walk of `w`'s file that has made nothing yet.
    pub(super) fn new(w: &'w mut Walk<'a, 's>, opts: &'o ExtractOptions<'o>) -> Self {
        let dom = &w.file().dom;
        let resolver = w.resolver();
        Walker {
            w,
            dom,
            resolver,
            opts,
            has_targets: opts.has_targets(),
            blocks: Vec::new(),
            next_id: 0,
            cells: 0,
            pending_ids: Vec::new(),
            rule_ids: HashSet::new(),
            listing_ids: HashSet::new(),
            listed: 0,
            nav_listing_at: Vec::new(),
            break_at: None,
            clear_at: None,
            bidi: BlockBidi::new(dom),
            holds_block_tag: vec![Bit::Unknown; dom.node_count()],
            holds_table: vec![Bit::Unknown; dom.node_count()],
            shows: vec![Bit::Unknown; dom.node_count()],
            stack: Vec::new(),
            noted: Noted::new(dom),
            lists: Lists::default(),
            seen: HashMap::new(),
            tables: Tables::default(),
            split: HashMap::new(),
        }
    }

    pub(super) fn too_deep(&self) -> ItemError {
        ItemError::Error(Error::TooLarge {
            what: format!(
                "{}: an element nested more than {MAX_DEPTH} levels below the body",
                self.w.file().href
            ),
        })
    }

    pub(super) fn unsupported(&self, feature: &'static str) -> ItemError {
        unsupported(self.w, feature)
    }

    pub(super) fn new_block(&mut self, fields: Vec<(&'static str, Field)>) -> Block {
        let id = BlockId(self.next_id);
        self.next_id += 1;
        #[cfg(test)]
        BLOCKS_MADE.with(|n| n.set(n.get() + 1));
        Block { id, fields }
    }

    /// [`too_many_blocks`] once this file has made more blocks, a native table's cells counted
    /// as blocks, than its pass has left: checked at each element the walk enters, and before
    /// each block one element makes many of.
    fn check_blocks_left(&self) -> Result<(), ItemError> {
        if self.next_id.saturating_add(self.cells) > self.opts.blocks_left {
            return Err(ItemError::Error(too_many_blocks(self.opts.max_blocks)));
        }
        Ok(())
    }

    /// `ids = pending_ids[:]; pending_ids.clear()`.
    pub(super) fn take_pending(&mut self) -> Vec<String> {
        self.listed = 0;
        std::mem::take(&mut self.pending_ids)
    }

    /// `_walk_cell`'s `saved_ids, saved_markers = pending_ids[:], pending_markers[:]`,
    /// `saved_break, saved_clear = break_at[:], clear_at[:]`, then each cleared.
    pub(super) fn set_aside(&mut self) -> Aside {
        Aside {
            listed: std::mem::take(&mut self.listed),
            ids: std::mem::take(&mut self.pending_ids),
            markers: std::mem::take(&mut self.lists.pending),
            break_at: self.break_at.take(),
            clear_at: self.clear_at.take(),
        }
    }

    /// `_walk_cell`'s `pending_ids[:] = saved_ids` and the rest put back.
    pub(super) fn put_back(&mut self, aside: Aside) {
        self.pending_ids = aside.ids;
        self.listed = aside.listed;
        self.lists.pending = aside.markers;
        self.break_at = aside.break_at;
        self.clear_at = aside.clear_at;
    }

    pub(super) fn resolve(&self, n: NodeId) -> Result<Option<Resolved<'a>>, ItemError> {
        Ok(self.resolver.resolve(n)?)
    }

    /// The body: its loose text walked as a `<div>`'s, or each child walked. (kfxgen's branch
    /// for a page that is an SVG file is not reached: Calibre leaves such a spine item out.)
    fn walk_body(&mut self, body: NodeId, spans: &InlineSpans) -> Result<(), ItemError> {
        let dom = self.dom;
        // A block drawn inline straight under the body runs with its loose words (#780).
        let loose = has_words(dom.text(body))
            || dom.children(body).iter().any(|&c| has_words(dom.tail(c)))
            || spans.renamed.iter().any(|&e| dom.parent(e) == Some(body));
        if loose {
            let c = self.container(body, true, 0)?;
            self.stack.push(Frame::Container(c));
            return self.run();
        }
        for &child in dom.children(body) {
            self.enter(child, 1)?;
            self.run()?;
        }
        Ok(())
    }

    /// Resumes the open calls until none is left.
    fn run(&mut self) -> Result<(), ItemError> {
        while let Some(frame) = self.stack.pop() {
            match frame {
                Frame::WalkEnd { elem, start, after } => self.walk_end(elem, start, after)?,
                Frame::ContainerEnd { elem, start } => self.container_end(elem, start)?,
                Frame::Container(c) => self.container_step(c)?,
                Frame::ListItemEnd { li, list, start } => self.list_item_end(li, list, start)?,
                Frame::MarkerEnd { before } => self.marker_end(before),
                Frame::Discard { elem, next, depth } => {
                    if let Some(&child) = self.dom.children(elem).get(next) {
                        self.stack.push(Frame::Discard {
                            elem,
                            next: next + 1,
                            depth,
                        });
                        self.discard(child, depth + 1)?;
                    }
                }
                Frame::ListingEnd => {
                    // `listing_ids.update(pending_ids)`: those not added after an earlier
                    // listing.
                    let from = self.listed.min(self.pending_ids.len());
                    self.listing_ids
                        .extend(self.pending_ids[from..].iter().cloned());
                    self.listed = self.pending_ids.len();
                }
                Frame::TableSeen { elem, start } => self.table_seen(elem, start),
                Frame::Table(job) => self.table_run(job)?,
                Frame::CellEnd(end) => self.cell_end(*end)?,
                Frame::SplitRow(r) => self.split_row_step(r)?,
            }
        }
        Ok(())
    }

    /// `_walk(elem)` up to its `_walk_flow`; the rest is its [`Frame::WalkEnd`].
    pub(super) fn enter(&mut self, elem: NodeId, depth: usize) -> Result<(), ItemError> {
        if depth > MAX_DEPTH {
            return Err(self.too_deep());
        }
        let css = if self.dom.is_comment(elem) {
            None
        } else {
            self.resolve(elem)?
        };
        let (before, after) = page_breaks(css.as_ref())?;
        if before && self.break_at.is_none() {
            self.break_at = Some(self.blocks.len());
        }
        // A <br> is inline and never walked here.
        if let Some(side) = clear_side(css.as_ref())?
            && self.clear_at.is_none()
        {
            self.clear_at = Some((self.blocks.len(), side));
        }
        drop(css);
        self.stack.push(Frame::WalkEnd {
            elem,
            start: self.blocks.len(),
            after,
        });
        self.walk_flow(elem, depth)
    }

    fn walk_end(&mut self, elem: NodeId, start: usize, after: bool) -> Result<(), ItemError> {
        if !self.dom.is_comment(elem) && is_front_matter(self.dom, elem) {
            // Kept if a contents rebuild replaces its chapter (#393).
            for b in self.blocks.iter_mut().skip(start) {
                b.set("front_matter", PyValue::Bool(true));
            }
        }
        if after && self.break_at.is_none() {
            self.break_at = Some(self.blocks.len());
        }
        if let Some(at) = self.break_at
            && let Some(b) = self
                .blocks
                .iter_mut()
                .skip(at)
                .find(|b| b.kind() != Some("space"))
        {
            b.set("break_before", PyValue::Bool(true));
            self.break_at = None;
        }
        if let Some((at, side)) = self.clear_at
            && let Some(b) = self
                .blocks
                .iter_mut()
                .skip(at)
                .find(|b| b.kind() != Some("space"))
        {
            if !b.contains("clear") {
                b.set("clear", s(side));
            }
            self.clear_at = None;
        }
        Ok(())
    }

    /// `_walk_flow(elem)`.
    fn walk_flow(&mut self, elem: NodeId, depth: usize) -> Result<(), ItemError> {
        if !self.dom.is_comment(elem) && self.dom.tag(elem) == "li" && !self.w.hidden(elem)? {
            match self.list_item(elem)? {
                Item::Native { list } => self.stack.push(Frame::ListItemEnd {
                    li: elem,
                    list,
                    start: self.blocks.len(),
                }),
                Item::Marked { before } => self.stack.push(Frame::MarkerEnd { before }),
                Item::Unmarked => {}
            }
            return self.walk_element(elem, depth);
        }
        if !self.dom.is_comment(elem) && self.dom.tag(elem) == "table" {
            self.stack.push(Frame::TableSeen {
                elem,
                start: self.blocks.len(),
            });
        }
        self.walk_element(elem, depth)
    }

    /// `_walk_element(elem)`, up to its container branch's `_walk_container`.
    pub(super) fn walk_element(&mut self, elem: NodeId, depth: usize) -> Result<(), ItemError> {
        crate::cancel::check()?;
        self.check_blocks_left()?;
        let dom = self.dom;
        if dom.is_comment(elem) {
            // Markup between blocks, not a paragraph (#252).
            return Ok(());
        }
        if self.w.hidden(elem)? {
            // Its ids name the next block shown (#232).
            self.pending_ids.extend(subtree_anchor_ids(dom, elem));
            return Ok(());
        }
        if let Some((ids, default)) = epub_switch_branch(dom, elem) {
            self.pending_ids.extend(ids);
            if let Some(default) = default {
                self.enter(default, depth + 1)?;
            }
            return Ok(());
        }
        if !self.opts.keep_nav_listings && is_nav_listing(dom, elem) {
            let mut ids = subtree_anchor_ids(dom, elem);
            ids.sort();
            ids.dedup();
            self.nav_listing_at.push((self.blocks.len(), ids));
            self.stack.push(Frame::ListingEnd);
            return self.discard(elem, depth);
        }
        let css = self.resolve(elem)?;
        let background = css_background_image(dom, elem, css.as_ref(), &self.w.file().href)?;
        if let Some(href) = background.filter(|b| !b.is_empty()) {
            // The element is the picture: no children, no text (#168).
            let size = img_size_hint(dom, elem, css.as_ref())?;
            drop(css);
            let token = img_token(&href, "", size.as_deref(), None, None);
            return self.image_block(elem, Some(token));
        }
        drop(css);
        let local = dom.tag(elem);
        if local == "hr" {
            return self.emit_rule(elem);
        }
        if local == "table" && self.opts.native_tables && self.table(elem, depth)? {
            return Ok(());
        }
        self.walk_rest(elem, depth)
    }

    /// The rest of `_walk_element(elem)`: a table written as rows goes on here.
    pub(super) fn walk_rest(&mut self, elem: NodeId, depth: usize) -> Result<(), ItemError> {
        let dom = self.dom;
        let local = dom.tag(elem);
        // An equation walked as a block is a paragraph of its own (#235); so is a cell
        // `_walk_cell` walks that holds no block (#565).
        let is_block =
            is_block_tag(dom, elem) || local == "math" || self.tables.leaf_cells.contains(&elem);
        let mut has_block_child = false;
        for &child in dom.children(elem) {
            if self.holds_blocks(child) {
                has_block_child = true;
                break;
            }
        }
        if self.opts.native_tables && local == "tr" && !has_block_child && self.table_below(elem) {
            return self.split_row(elem, depth);
        }
        if is_block && !has_block_child {
            return self.leaf(elem);
        }
        if local == "img" {
            return self.image_block(elem, None);
        }
        if local == "svg" {
            return self.svg_blocks(elem);
        }
        self.pending_ids
            .extend(own_anchor_ids(dom, elem).map(str::to_owned));
        let start = self.blocks.len();
        self.stack.push(Frame::ContainerEnd { elem, start });
        let c = self.container(elem, false, depth)?;
        self.stack.push(Frame::Container(c));
        Ok(())
    }

    /// The leaf-block branch of `_walk_element`: `elem` holds no block, so its inline content
    /// is one paragraph.
    fn leaf(&mut self, elem: NodeId) -> Result<(), ItemError> {
        let dom = self.dom;
        let segments = self.w.inline(elem)?;
        let (mut text, mut spans, mut marks) = normalize_runs_with_anchors(&segments);
        drop(segments);
        // `ids = pending_ids[:] + _subtree_anchor_ids(elem)`, the pending ids moved only when
        // a block takes them (copying them for every empty block is quadratic).
        let own = subtree_anchor_ids(dom, elem);
        // Only non-breaking spaces is a spacer, not a paragraph (#230, #244).
        if !has_words(&text) {
            self.pending_ids.extend(own);
            if is_spacer(dom, elem, |_| Ok(()))? {
                self.spacer(elem)?;
            }
            return Ok(());
        }
        let mut ids = self.take_pending();
        ids.extend(own);
        self.take_marker(&mut text, &mut spans, &mut marks)?;
        let local = dom.tag(elem);
        let css = self.resolve(elem)?;
        let mut bstyle = PyValue::None;
        if let Some(css) = &css {
            bstyle = compute_block_style(css)?;
            if local == "tr"
                && let PyValue::Dict(style) = &mut bstyle
            {
                let own = style_align(style);
                let align = self.row_align(elem, own)?;
                dict_set(style, "align", align);
            }
            let (with, dropped) =
                self.leaf_initial(elem, css, &text, std::mem::take(&mut spans))?;
            spans = with;
            // `if drop:`, Python's truth.
            if let (Some(n), PyValue::Dict(style)) = (dropped.filter(|&n| n != 0), &mut bstyle) {
                dict_set(
                    style,
                    "drop_cap",
                    PyValue::Int(i64::try_from(n).unwrap_or(i64::MAX)),
                );
            }
        }
        // A left margin opening the paragraph is its indent (#781); a negative one is no run at
        // a list item's or cell's start either, but a list item keeps its run.
        match &mut bstyle {
            PyValue::Dict(style)
                if !self.tables.leaf_cells.contains(&elem)
                    && !matches!(local, "li" | "tr" | "td" | "th") =>
            {
                let none = PyValue::None;
                let field = |k: &str| style.iter().find(|(key, _)| key.as_str() == Some(k));
                let indent = span_margin_as_indent(
                    &mut spans,
                    field("indent").map_or(&none, |(_, v)| v),
                    field("margin_left").map_or(&none, |(_, v)| v),
                )?;
                dict_set(style, "indent", indent);
            }
            _ if local != "li" => without_negative_opening_margin(&mut spans)?,
            _ => {}
        }
        // A `<math>` display equation never gets here: the inline walk refuses it.
        let bstyle = self
            .bidi
            .with_bidi(dom, self.resolver, bstyle, elem, true)?;
        let bstyle = start_end_align(bstyle, &keyword(css.as_ref(), "text-align")?);
        let block_ids = dedupe(ids);
        let preformatted = self
            .w
            .white_space_flags(elem, css.as_ref(), &Flags::default())?
            .contains(&FLAG_PRE);
        drop(css);
        let level = heading_level(local);
        let mut fields: Vec<(&'static str, Field)> = vec![
            ("text", Field::Py(PyValue::Str(text))),
            (
                "spans",
                Field::Py(PyValue::List(spans.iter().map(|s| s.to_py()).collect())),
            ),
            ("block_style", Field::Py(bstyle)),
            ("preformatted", Field::Py(PyValue::Bool(preformatted))),
            ("anchor_ids", Field::Py(strs(&block_ids))),
            ("heading", Field::Py(PyValue::Bool(level.is_some()))),
        ];
        if let Some(level) = level {
            fields.push(("heading_level", Field::Py(PyValue::Int(level))));
        }
        fields.push(("row", Field::Py(PyValue::Bool(local == "tr"))));
        if self.lone_block_picture(elem)? {
            fields.push(("picture_block", Field::Py(PyValue::Bool(true))));
        }
        if self.pictures_apart(elem)? {
            fields.push(("pictures_apart", Field::Py(PyValue::Bool(true))));
        }
        if local == "li"
            || dom
                .ancestors(elem)
                .any(|a| !dom.is_comment(a) && dom.tag(a) == "li")
        {
            fields.push(("in_list", Field::Py(PyValue::Bool(true))));
        }
        // `_label_texts`: a block holding an equation, hidden or not (a shown one is refused
        // by the inline walk already).
        // With math written as text, a shown one is in the paragraph already and a hidden one
        // writes nothing.
        if !self.w.writes_math_as_text()
            && dom.subtree(elem).any(|d| {
                !dom.is_comment(d) && matches!(dom.qualified(d), (None | Some(MATHML_NS), "math"))
            })
        {
            return Err(self.unsupported("math"));
        }
        fields.push(("anchor_offsets", Field::Py(offsets(&block_ids, &marks))));
        let block = self.new_block(fields);
        self.blocks.push(block);
        let at = self.blocks.len() - 1;
        if self.tables.leaf_cells.contains(&elem) {
            // The cell itself: its padding is the cell's, and a cell has no margins (#655).
            return Ok(());
        }
        // Text written straight in a bordered or filled block is a box round that one
        // paragraph; the box takes its margins and padding.
        if self.make_box(elem, at, true)? {
            return Ok(());
        }
        let padded = self.note_padding(elem, at)?;
        self.note_margins(elem, at, padded)
    }

    /// `_emit_image_block(elem, ...)`: an `<img>` (`token` None), or the picture `token` an
    /// element draws (its background, or an `<svg>`'s `<image>`).
    fn image_block(&mut self, elem: NodeId, token: Option<String>) -> Result<(), ItemError> {
        let dom = self.dom;
        let as_text = token.is_none() && self.w.is_data_picture_as_text(elem);
        let mut ids = self.take_pending();
        ids.extend(own_anchor_ids(dom, elem).map(str::to_owned));
        let block_ids = dedupe(ids);
        if as_text {
            // A `data:` picture written as its alt text: a paragraph of that text, or with no
            // words nothing, its ids going on to the next block as an empty leaf's do.
            let alt = self.w.picture_token(elem, dom.parent(elem))?;
            let seg = Segment {
                text: alt,
                flags: Flags::default(),
            };
            let (text, spans, _) = normalize_runs_with_anchors(&[seg]);
            if !has_words(&text) {
                self.pending_ids.extend(block_ids);
                return Ok(());
            }
            let spans = PyValue::List(spans.iter().map(|s| s.to_py()).collect());
            let fields: Vec<(&'static str, Field)> = vec![
                ("text", Field::Py(PyValue::Str(text))),
                ("spans", Field::Py(spans)),
                ("block_style", Field::Py(PyValue::None)),
                ("anchor_ids", Field::Py(strs(&block_ids))),
                ("anchor_offsets", Field::Py(offsets(&block_ids, &[]))),
            ];
            let block = self.new_block(fields);
            self.blocks.push(block);
            return Ok(());
        }
        let token = match token {
            Some(t) => t,
            None => self.w.picture_token(elem, dom.parent(elem))?,
        };
        let mut fields: Vec<(&'static str, Field)> = vec![
            ("text", Field::Py(PyValue::Str(token))),
            ("spans", Field::Py(PyValue::List(Vec::new()))),
            ("block_style", Field::Py(PyValue::None)),
            ("anchor_ids", Field::Py(strs(&block_ids))),
            ("anchor_offsets", Field::Py(offsets(&block_ids, &[]))),
        ];
        let css = self.resolve(elem)?;
        let align = match &css {
            Some(css) => block_align(css)?,
            None => PyValue::None,
        };
        if align.is_truthy() {
            // The text-align it inherits from its block (#247, S755).
            fields.push(("picture_align", Field::Py(align)));
        }
        if displays_as_block(css.as_ref())? {
            fields.push(("picture_block", Field::Py(PyValue::Bool(true))));
        }
        let block = self.new_block(fields);
        self.blocks.push(block);
        Ok(())
    }

    /// `_inline_picture_parts(img, parent)`: an `<img>` among loose words, as the inline walk
    /// writes a picture.
    fn inline_picture_parts(
        &mut self,
        img: NodeId,
        parent: NodeId,
        parts: &mut Vec<Segment>,
    ) -> Result<(), ItemError> {
        let dom = self.dom;
        if self.w.hidden(img)? {
            parts.extend(
                subtree_anchor_ids(dom, img)
                    .iter()
                    .map(|a| make_anchor_mark(a)),
            );
            return Ok(());
        }
        parts.extend(own_anchor_ids(dom, img).map(make_anchor_mark));
        let token = self.w.picture_token(img, Some(parent))?;
        parts.push(Segment {
            text: token,
            flags: Flags::default(),
        });
        Ok(())
    }

    /// `_discard_listing(elem)`: a contents listing's text left out, its pictures and ids
    /// kept. Its children are a [`Frame::Discard`].
    fn discard(&mut self, elem: NodeId, depth: usize) -> Result<(), ItemError> {
        let dom = self.dom;
        if depth > MAX_DEPTH {
            return Err(self.too_deep());
        }
        // A comment: no attributes, not hidden, no ids, no children.
        if dom.is_comment(elem) || is_non_rendered(dom, elem) {
            return Ok(());
        }
        if self.w.hidden(elem)? {
            self.pending_ids.extend(subtree_anchor_ids(dom, elem));
            return Ok(());
        }
        match dom.tag(elem) {
            "img" => return self.image_block(elem, None),
            "svg" => return self.svg_blocks(elem),
            _ => {}
        }
        self.pending_ids
            .extend(own_anchor_ids(dom, elem).map(str::to_owned));
        self.stack.push(Frame::Discard {
            elem,
            next: 0,
            depth,
        });
        Ok(())
    }

    /// The start of `_walk_container(elem, is_block)`: up to its children.
    fn container(
        &mut self,
        elem: NodeId,
        at_body: bool,
        depth: usize,
    ) -> Result<Container, ItemError> {
        let dom = self.dom;
        let css = self.resolve(elem)?;
        let ws: Flags = self
            .w
            .white_space_flags(elem, css.as_ref(), &Flags::default())?
            .into_iter()
            .map(|f| Flag::Str(f.to_owned()))
            .collect();
        drop(css);
        let among = if at_body {
            HashSet::new()
        } else {
            self.pictures_among_words(elem)?
        };
        let mut parts = Vec::new();
        if !dom.text(elem).is_empty() {
            parts.push(Segment {
                text: dom.text(elem).to_owned(),
                flags: ws.clone(),
            });
        }
        Ok(Container {
            elem,
            at_body,
            ws,
            among,
            parts,
            next: 0,
            walked: None,
            walked_from: 0,
            follow: anchors_follow_rows(dom, elem),
            row: None,
            row_ids: Vec::new(),
            depth,
        })
    }

    /// `_walk_container`'s loop from where it stopped, until the next child walked as a block
    /// (then it waits on the stack) or its end.
    fn container_step(&mut self, mut c: Container) -> Result<(), ItemError> {
        let dom = self.dom;
        if let Some(child) = c.walked.take() {
            if c.follow && dom.tag(child) == "tr" {
                self.add_row_ids(&mut c);
                c.row = (self.blocks.len() > c.walked_from).then_some(c.walked_from);
            }
            self.tail(&mut c, child);
        }
        while let Some(&child) = dom.children(c.elem).get(c.next) {
            c.next += 1;
            if c.follow && c.row.is_some() && is_empty_anchor(dom, child) {
                // An anchor after a row names that row, at its start (#221).
                c.row_ids
                    .extend(own_anchor_ids(dom, child).map(str::to_owned));
            } else if c.among.contains(&child) {
                let mut parts = std::mem::take(&mut c.parts);
                self.inline_picture_parts(child, c.elem, &mut parts)?;
                c.parts = parts;
            } else if if c.at_body {
                self.is_block_at_body(child)?
            } else {
                self.holds_blocks(child)
                    || (!dom.is_comment(child) && matches!(dom.tag(child), "img" | "svg"))
            } {
                self.flush(&mut c)?;
                let depth = c.depth + 1;
                c.walked = Some(child);
                c.walked_from = self.blocks.len();
                self.stack.push(Frame::Container(c));
                return self.enter(child, depth);
            } else {
                // A hidden child gives only its ids (#256).
                let segs = self.w.inline_child(child, &c.ws)?;
                c.parts.extend(segs);
            }
            self.tail(&mut c, child);
        }
        self.add_row_ids(&mut c);
        self.flush(&mut c)
    }

    /// The ids of the empty anchors after `c`'s row added to its first block, and to the
    /// table inside it when that block is a table (#263): each where it is missing, in order.
    fn add_row_ids(&mut self, c: &mut Container) {
        let ids = std::mem::take(&mut c.row_ids);
        let Some(b) = c.row.and_then(|at| self.blocks.get_mut(at)) else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        add_ids(b, &ids);
        if let Some(PyValue::Dict(tbl)) = b.get_mut("table")
            && let Some((_, PyValue::List(own))) = tbl
                .iter_mut()
                .find(|(k, _)| k.as_str() == Some("anchor_ids"))
        {
            let mut have: HashSet<String> = own
                .iter()
                .filter_map(|a| a.as_str().map(str::to_owned))
                .collect();
            for aid in ids {
                if have.insert(aid.clone()) {
                    own.push(PyValue::Str(aid));
                }
            }
        }
    }

    fn tail(&self, c: &mut Container, child: NodeId) {
        let tail = self.dom.tail(child);
        if !tail.is_empty() {
            c.parts.push(Segment {
                text: tail.to_owned(),
                flags: c.ws.clone(),
            });
        }
    }

    /// `_flush_inline()`: the run of inline content so far, one paragraph.
    fn flush(&mut self, c: &mut Container) -> Result<(), ItemError> {
        if c.parts.is_empty() {
            return Ok(());
        }
        let parts = std::mem::take(&mut c.parts);
        let (mut text, mut spans, mut marks) = normalize_runs_with_anchors(&parts);
        drop(parts);
        if !has_words(&text) {
            // An anchor with no visible text carries forward.
            self.pending_ids.extend(marks.into_iter().map(|(id, _)| id));
            return Ok(());
        }
        self.take_marker(&mut text, &mut spans, &mut marks)?;
        let mut ids = self.take_pending();
        ids.extend(marks.iter().map(|(id, _)| id.clone()));
        let block_ids = dedupe(ids);
        // The container's text-align, and only that (P757).
        let css = self.resolve(c.elem)?;
        let align = match &css {
            Some(css) => block_align(css)?,
            None => PyValue::None,
        };
        let aligned = align.is_truthy();
        let style = if aligned {
            PyValue::Dict(vec![(s("align"), align)])
        } else {
            PyValue::None
        };
        let style = self
            .bidi
            .with_bidi(self.dom, self.resolver, style, c.elem, false)?;
        let (mut style, spans) =
            self.split_paragraph_piece(c.elem, css.as_ref(), &text, spans, style)?;
        if aligned {
            style = start_end_align(style, &keyword(css.as_ref(), "text-align")?);
        }
        let fields = vec![
            ("text", Field::Py(PyValue::Str(text))),
            (
                "spans",
                Field::Py(PyValue::List(spans.iter().map(|s| s.to_py()).collect())),
            ),
            ("block_style", Field::Py(style)),
            ("anchor_ids", Field::Py(strs(&block_ids))),
            ("anchor_offsets", Field::Py(offsets(&block_ids, &marks))),
        ];
        let block = self.new_block(fields);
        self.blocks.push(block);
        Ok(())
    }

    /// `_split_paragraph_piece(split_paragraphs, elem, css, piece, style_resolver)`: the style
    /// and spans of a split paragraph's piece of words; for any other container, its own
    /// (`container_style`) and `spans` unchanged. A piece takes the paragraph's own style, as
    /// Kindle Previewer 4.0.6 writes it (kfxgen #851): the words before the first picture are
    /// its first line, with the indent and an opening span's margin folded into it (#781); its
    /// initial is [`Self::piece_initial`]'s, and a piece that drops one is marked to drop it even
    /// when it is all the piece holds (`drop_cap_alone`, kfxgen cbdec7b); a later piece has no
    /// indent. The side margins are left to `_carry_container_margins`.
    fn split_paragraph_piece(
        &mut self,
        elem: NodeId,
        css: Option<&Resolved>,
        text: &str,
        spans: Vec<Span>,
        container_style: PyValue,
    ) -> Result<(PyValue, Vec<Span>), ItemError> {
        let (Some(css), true) = (css, self.split.contains_key(&elem)) else {
            return Ok((container_style, spans));
        };
        let dom = self.dom;
        let style = compute_block_style(css)?;
        let mut style = self.bidi.with_bidi(dom, self.resolver, style, elem, true)?;
        let (mut spans, drop) = self.piece_initial(elem, Some(css), text, spans)?;
        // INFALLIBLE: looked up just above, and nothing since takes it out.
        let lead =
            (self.split.get_mut(&elem)).is_some_and(|p| std::mem::replace(&mut p.lead, false));
        let PyValue::Dict(pairs) = &mut style else {
            // INFALLIBLE: `compute_block_style` gives a dict, and `_with_bidi` adds to it.
            return Ok((style, spans));
        };
        if let Some(n) = drop.filter(|&n| n > 0) {
            dict_set(
                pairs,
                "drop_cap",
                PyValue::Int(i64::try_from(n).unwrap_or(i64::MAX)),
            );
            dict_set(pairs, "drop_cap_alone", PyValue::Bool(true));
        }
        let indent = if lead {
            let none = PyValue::None;
            let field = |k: &str| pairs.iter().find(|(key, _)| key.as_str() == Some(k));
            let indent = field("indent").map_or(&none, |(_, v)| v).clone();
            let margin = field("margin_left").map_or(&none, |(_, v)| v).clone();
            span_margin_as_indent(&mut spans, &indent, &margin)?
        } else {
            PyValue::None
        };
        dict_set(pairs, "indent", indent);
        dict_set(pairs, "margin_left", PyValue::None);
        dict_set(pairs, "margin_right", PyValue::None);
        Ok((style, spans))
    }

    /// `_leaf_initial(elem, css, piece, split_paragraphs, style_resolver)`: [`initial`] for a
    /// `<p>`; for an inline-block walked as a `<div>` in a split paragraph (a box that fills its
    /// line, #855), the paragraph's [`Self::piece_initial`], as each piece of words drops its
    /// own; none for any other leaf.
    fn leaf_initial(
        &mut self,
        elem: NodeId,
        css: &Resolved,
        text: &str,
        spans: Vec<Span>,
    ) -> Result<(Vec<Span>, Option<usize>), ItemError> {
        let dom = self.dom;
        if dom.tag(elem) == "p" {
            return initial(dom, self.resolver, elem, Some(css), text, spans);
        }
        // A picture renamed to a `<div>` is drawn as a block, not `inline-block` (#851).
        let Some(holder) = dom.parent(elem) else {
            return Ok((spans, None));
        };
        if keyword(Some(css), "display")? != "inline-block" || !self.split.contains_key(&holder) {
            return Ok((spans, None));
        }
        self.piece_initial(holder, None, text, spans)
    }

    /// `_piece_initial(entry, holder, css, text, spans, style_resolver)`: `(spans, drop)` for a
    /// piece of a split `<p>`, words or a box. The first piece takes the paragraph's initial
    /// (#240, `css` the paragraph's, else resolved here) and records its size; each later one
    /// drops its own first letter at that size, as Previewer writes `$125`/`$126` on every
    /// piece, unless the element holding the paragraph's first letter has white-space other
    /// than normal ([`opens_in_normal_space`]). A paragraph of another tag drops none.
    fn piece_initial(
        &mut self,
        holder: NodeId,
        css: Option<&Resolved>,
        text: &str,
        spans: Vec<Span>,
    ) -> Result<(Vec<Span>, Option<usize>), ItemError> {
        let dom = self.dom;
        if dom.tag(holder) != "p" {
            return Ok((spans, None));
        }
        let state = match self.split.get(&holder).map(|p| &p.initial) {
            Some(PieceInitial::Unread) => None,
            Some(PieceInitial::Drop(n, size)) => Some(Some((*n, size.clone()))),
            Some(PieceInitial::Plain) | None => Some(None),
        };
        match state {
            None => {
                let own;
                let css = match css {
                    Some(css) => Some(css),
                    None => {
                        own = self.resolve(holder)?;
                        own.as_ref()
                    }
                };
                let (spans, dropped) = initial(dom, self.resolver, holder, css, text, spans)?;
                let size = (spans.iter())
                    .find(|s| s.start == 0)
                    .and_then(|s| s.flags.value(SIZE_FLAG))
                    .cloned();
                let next = match (dropped, size) {
                    (Some(n), Some(size))
                        if n > 0
                            && size.is_truthy()
                            && opens_in_normal_space(dom, self.resolver, holder)? =>
                    {
                        PieceInitial::Drop(n, size)
                    }
                    _ => PieceInitial::Plain,
                };
                if let Some(piece) = self.split.get_mut(&holder) {
                    piece.initial = next;
                }
                Ok((spans, dropped))
            }
            Some(Some((n, size))) => {
                let mut add = Flags::default();
                add.insert(make_size_flag(size));
                Ok((with_initial(spans, n, &add), Some(n)))
            }
            Some(None) => Ok((spans, None)),
        }
    }

    /// The end of `_walk_element`'s container branch.
    fn container_end(&mut self, elem: NodeId, start: usize) -> Result<(), ItemError> {
        if self.tables.leaf_cells.contains(&elem) {
            // The cell itself: its padding is the cell's, written on it, and a cell has no
            // margins (#655).
            return Ok(());
        }
        if matches!(self.dom.tag(elem), "ul" | "ol")
            && let Some(native) = self.native_list(elem)?
        {
            let plain = matches!(native, Native::Plain { .. });
            self.make_list(elem, start)?;
            if !plain {
                // An unmarked list's side margins are in its indent.
                self.carry_container_margins(elem, start)?;
            }
            return Ok(());
        }
        if self.make_box(elem, start, false)? {
            return Ok(());
        }
        self.carry_container_margins(elem, start)?;
        let padded = self.note_padding(elem, start)?;
        self.note_margins(elem, start, padded)
    }

    /// `_holds_blocks(elem)`: one of `block_tags`, or an `<epub:switch>` whose default holds
    /// one.
    fn holds_blocks(&mut self, n: NodeId) -> bool {
        if is_block_tag(self.dom, n) {
            return true;
        }
        match epub_switch_branch(self.dom, n) {
            Some((_, Some(default))) => self.block_below(default),
            _ => false,
        }
    }

    /// `any(d.tag in block_tags for d in n.iter())`.
    fn block_below(&mut self, n: NodeId) -> bool {
        let dom = self.dom;
        any_below(dom, &mut self.holds_block_tag, n, |m| is_block_tag(dom, m))
    }

    /// `any(_local_tag(d.tag) == "table" for d in tr.iterdescendants())`.
    fn table_below(&mut self, tr: NodeId) -> bool {
        let dom = self.dom;
        let table = |m: NodeId| !dom.is_comment(m) && dom.tag(m) == "table";
        dom.children(tr)
            .iter()
            .any(|&c| any_below(dom, &mut self.holds_table, c, table))
    }

    /// `"".join(cell.itertext()).strip()`, or an element of `_NON_TEXT_TAGS` in `cell.iter()`.
    fn cell_shows(&mut self, cell: NodeId) -> bool {
        let dom = self.dom;
        // Below the cell a node's tail is part of the cell's text.
        let shows = |m: NodeId| {
            has_words(dom.tail(m))
                || (!dom.is_comment(m) && (has_words(dom.text(m)) || is_non_text(dom.tag(m))))
        };
        has_words(dom.text(cell))
            || is_non_text(dom.tag(cell))
            || dom
                .children(cell)
                .iter()
                .any(|&c| any_below(dom, &mut self.shows, c, shows))
    }

    /// `_row_align(tr, own, style_resolver)`: a row written as one paragraph takes its cells'
    /// alignment when every cell with something in it agrees, else its own (#224).
    fn row_align(&mut self, tr: NodeId, own: PyValue) -> Result<PyValue, ItemError> {
        let dom = self.dom;
        let mut aligns: Vec<PyValue> = Vec::new();
        for &cell in dom.children(tr) {
            if dom.is_comment(cell) || !is_cell(dom.tag(cell)) || !self.cell_shows(cell) {
                continue;
            }
            let align = match self.resolve(cell)? {
                Some(css) => block_align(&css)?,
                None => PyValue::None,
            };
            // The values are a few keywords and None.
            if !aligns.contains(&align) {
                aligns.push(align);
            }
        }
        Ok(match aligns.as_slice() {
            [one] if *one != PyValue::None => one.clone(),
            _ => own,
        })
    }

    /// `_walk_split_row(row)` up to its first cell: a row holding a table, each cell walked
    /// as the body is, so each table in it is a block of its own (#263, #681).
    fn split_row(&mut self, row: NodeId, depth: usize) -> Result<(), ItemError> {
        let mut align = PyValue::None;
        if let Some(css) = self.resolve(row)? {
            let own = block_align(&css)?;
            drop(css);
            align = self.row_align(row, own)?;
        }
        // The row's own ids name its first piece.
        self.pending_ids
            .extend(own_anchor_ids(self.dom, row).map(str::to_owned));
        let start = self.blocks.len();
        self.split_row_step(SplitRow {
            row,
            align,
            start,
            next: 0,
            cell: None,
            depth,
        })
    }

    /// `_walk_split_row`'s loop from where it stopped: the next cell's `_walk_container`, or
    /// the row's end.
    fn split_row_step(&mut self, mut r: SplitRow) -> Result<(), ItemError> {
        let dom = self.dom;
        if let Some((cell, first)) = r.cell.take() {
            self.header_bold(cell, first)?;
        }
        while let Some(&cell) = dom.children(r.row).get(r.next) {
            r.next += 1;
            if dom.is_comment(cell) || !is_cell(dom.tag(cell)) {
                continue;
            }
            self.pending_ids
                .extend(own_anchor_ids(dom, cell).map(str::to_owned));
            r.cell = Some((cell, self.blocks.len()));
            let c = self.container(cell, false, r.depth + 1)?;
            self.stack.push(Frame::SplitRow(r));
            self.stack.push(Frame::Container(c));
            return Ok(());
        }
        // A table's rows written as paragraphs keep their space (#219), and the row's
        // alignment where they set none of their own. A row nested in a cell is looked at
        // again by each row round it: each look is charged.
        self.step(self.blocks.len().saturating_sub(r.start))?;
        for b in self.blocks.iter_mut().skip(r.start) {
            if b.kind().is_some() {
                continue;
            }
            b.set("row", PyValue::Bool(true));
            let style = b.get("block_style");
            let set = style
                .and_then(|st| st.get("align"))
                .is_some_and(PyValue::is_truthy);
            if r.align.is_truthy() && !set {
                let mut pairs = match style {
                    Some(PyValue::Dict(pairs)) => pairs.clone(),
                    _ => Vec::new(),
                };
                dict_set(&mut pairs, "align", r.align.clone());
                b.set("block_style", PyValue::Dict(pairs));
            }
        }
        Ok(())
    }

    /// A header cell's bold, which its own text, written straight in it, has no paragraph
    /// style to carry (QA on #692): onto each paragraph from `first` on without a `bold`.
    fn header_bold(&mut self, cell: NodeId, first: usize) -> Result<(), ItemError> {
        let weight = keyword(self.resolve(cell)?.as_ref(), "font-weight")?;
        let bold = match weight.as_str() {
            "bold" | "bolder" => true,
            w if !w.is_empty() && w.chars().all(py::is_digit) => {
                // `int()` refuses the digits `isdigit` takes beyond category Nd.
                py::py_int(w).ok_or(WEIGHT_NOT_A_NUMBER)? >= 600
            }
            _ => false,
        };
        if !bold {
            return Ok(());
        }
        self.step(self.blocks.len().saturating_sub(first))?;
        for b in self.blocks.iter_mut().skip(first) {
            if b.kind().is_some() {
                continue;
            }
            let mut pairs = match b.get("block_style") {
                Some(PyValue::Dict(pairs)) => pairs.clone(),
                _ => Vec::new(),
            };
            if pairs.iter().any(|(k, _)| k.as_str() == Some("bold")) {
                continue;
            }
            pairs.push((s("bold"), PyValue::Bool(true)));
            b.set("block_style", PyValue::Dict(pairs));
        }
        Ok(())
    }

    /// `_emit_svg_blocks(svg)`: each `<image>` an `<svg>` draws a picture block of its own,
    /// then the words of each `<text>` a paragraph (#231). One drawn only with shapes is refused
    /// (kfxgen draws it as a picture, #709), and one with a `data:` picture, before anything is
    /// copied.
    fn svg_blocks(&mut self, svg: NodeId) -> Result<(), ItemError> {
        let dom = self.dom;
        if svg_draws_shapes_only(dom, svg) {
            return Err(self.unsupported("SVG pictures"));
        }
        let refs = svg_image_refs(dom, svg);
        if refs.iter().any(|href| is_data_uri(href)) {
            return Err(self.unsupported(DATA_URI_DRAWN));
        }
        // Each picture block holds the `<svg>`'s own ids twice (`anchor_ids`, `anchor_offsets`).
        let own: usize = own_anchor_ids(dom, svg).map(str::len).sum();
        self.resolver
            .charge(refs.len().saturating_mul(own.saturating_mul(2)))?;
        let mut drew_picture = !refs.is_empty();
        for href in refs {
            self.check_blocks_left()?;
            self.resolver.charge(href.len())?;
            let token = img_token(href, "", Some(SVG_IMAGE_SIZE), None, None);
            self.image_block(svg, Some(token))?;
        }
        for (text, node) in svg_text_paragraphs(dom, svg) {
            self.check_blocks_left()?;
            let mut ids = Vec::new();
            if !drew_picture {
                // No picture took the `<svg>`'s own ids or those carried to it.
                ids = self.take_pending();
                ids.extend(own_anchor_ids(dom, svg).map(str::to_owned));
                drew_picture = true;
            }
            ids.extend(subtree_anchor_ids(dom, node));
            let ids = dedupe(ids);
            self.resolver.charge(text.len())?;
            let style = self
                .bidi
                .with_bidi(dom, self.resolver, PyValue::None, node, true)?;
            let block = self.new_block(vec![
                ("text", Field::Py(PyValue::Str(text))),
                ("spans", Field::Py(PyValue::List(Vec::new()))),
                ("block_style", Field::Py(style)),
                ("anchor_ids", Field::Py(strs(&ids))),
                ("anchor_offsets", Field::Py(offsets(&ids, &[]))),
            ]);
            self.blocks.push(block);
        }
        Ok(())
    }

    /// `_is_block_at_body(child)`.
    fn is_block_at_body(&mut self, child: NodeId) -> Result<bool, ItemError> {
        let dom = self.dom;
        if dom.is_comment(child) {
            return Ok(true);
        }
        if is_body_block(dom.tag(child)) {
            return Ok(true);
        }
        let css = self.resolve(child)?;
        let display = keyword(css.as_ref(), "display")?;
        Ok(["block", "list-item", "table", "flex", "grid"]
            .iter()
            .any(|p| display.starts_with(p))
            || is_nav_listing(dom, child)
            || self.block_below(child))
    }

    /// `_pictures_among_words(elem, _holds_blocks, set_apart)`: the `<img>` children that
    /// share a run of loose content with words, or with another picture none set apart.
    fn pictures_among_words(&mut self, elem: NodeId) -> Result<HashSet<NodeId>, ItemError> {
        let dom = self.dom;
        let mut found = HashSet::new();
        let mut run: Vec<NodeId> = Vec::new();
        let mut words = has_words(dom.text(elem));
        for &child in dom.children(elem) {
            if dom.is_comment(child) {
                words = words || has_words(dom.tail(child));
                continue;
            }
            if self.holds_blocks(child) || dom.tag(child) == "svg" {
                if words || self.side_by_side(&run)? {
                    found.extend(run.iter().copied());
                }
                run.clear();
                words = false;
            } else if dom.tag(child) == "img" {
                run.push(child);
            } else if has_text(dom, child) {
                words = true;
            }
            if has_words(dom.tail(child)) {
                words = true;
            }
        }
        if words || self.side_by_side(&run)? {
            found.extend(run);
        }
        Ok(found)
    }

    /// `_side_by_side(pictures, set_apart)`: two or more, none set to display as a block.
    fn side_by_side(&self, pictures: &[NodeId]) -> Result<bool, ItemError> {
        if pictures.len() < 2 {
            return Ok(false);
        }
        for &p in pictures {
            if displays_as_block(self.resolve(p)?.as_ref())? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `_lone_block_picture(elem, style_resolver)`.
    fn lone_block_picture(&self, elem: NodeId) -> Result<bool, ItemError> {
        let dom = self.dom;
        if has_words(dom.text(elem)) {
            return Ok(false);
        }
        let mut kids = dom.children(elem).iter().filter(|&&c| !dom.is_comment(c));
        let (Some(&kid), None) = (kids.next(), kids.next()) else {
            return Ok(false);
        };
        Ok(dom.tag(kid) == "img"
            && !has_words(dom.tail(kid))
            && displays_as_block(self.resolve(kid)?.as_ref())?)
    }

    /// The `pictures_apart` test: a picture in the block set to display as a block.
    fn pictures_apart(&self, elem: NodeId) -> Result<bool, ItemError> {
        let dom = self.dom;
        for d in dom.subtree(elem).skip(1) {
            if !dom.is_comment(d)
                && dom.tag(d) == "img"
                && displays_as_block(self.resolve(d)?.as_ref())?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Whether `own` holds for `n` or anything below it, kept per node in `memo`: worked out for a
/// whole subtree at once, children first, so every node is looked at once per file.
fn any_below(dom: &Dom, memo: &mut [Bit], n: NodeId, own: impl Fn(NodeId) -> bool) -> bool {
    if memo[n.index()] == Bit::Unknown {
        // (node, children done)
        let mut stack = vec![(n, false)];
        while let Some((m, done)) = stack.pop() {
            if memo[m.index()] != Bit::Unknown {
                continue;
            }
            if done {
                let below = own(m) || dom.children(m).iter().any(|c| memo[c.index()] == Bit::Yes);
                memo[m.index()] = if below { Bit::Yes } else { Bit::No };
            } else {
                stack.push((m, true));
                stack.extend(dom.children(m).iter().map(|&c| (c, false)));
            }
        }
    }
    memo[n.index()] == Bit::Yes
}

/// `compute_block_style(...)["align"]` of a block style dict.
fn style_align(style: &[(PyValue, PyValue)]) -> PyValue {
    style
        .iter()
        .find(|(k, _)| k.as_str() == Some("align"))
        .map_or(PyValue::None, |(_, v)| v.clone())
}

/// A block's `text`, "" for none.
pub(super) fn text_field(b: &Block) -> &str {
    b.get("text").and_then(PyValue::as_str).unwrap_or("")
}

/// `{aid: mark_offsets.get(aid, 0) for aid in ids}`.
pub(super) fn offsets(ids: &[String], marks: &[(String, usize)]) -> PyValue {
    let at: HashMap<&str, usize> = marks.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    PyValue::Dict(
        ids.iter()
            .map(|id| {
                let n = at.get(id.as_str()).copied().unwrap_or(0);
                (s(id), PyValue::Int(i64::try_from(n).unwrap_or(i64::MAX)))
            })
            .collect(),
    )
}

/// `compute_block_style(css)["align"]`.
fn block_align(css: &Resolved) -> Result<PyValue, ItemError> {
    let style = compute_block_style(css)?;
    Ok(style.get("align").cloned().unwrap_or(PyValue::None))
}

/// `_page_breaks(css)`: whether `css` breaks the page before its element, and after it.
fn page_breaks(css: Option<&Resolved>) -> Result<(bool, bool), ItemError> {
    let breaks = |side: &str| -> Result<bool, ItemError> {
        for prop in [format!("page-break-{side}"), format!("break-{side}")] {
            if matches!(
                keyword(css, &prop)?.as_str(),
                "always" | "page" | "left" | "right" | "recto" | "verso"
            ) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    Ok((breaks("before")?, breaks("after")?))
}

/// `_clear_side(css)`.
fn clear_side(css: Option<&Resolved>) -> Result<Option<&'static str>, ItemError> {
    Ok(match keyword(css, "clear")?.as_str() {
        "left" => Some("left"),
        "right" => Some("right"),
        "both" => Some("both"),
        _ => None,
    })
}

/// Whether the file's root carries `data-kfxgen-source` (truthy).
fn source_marked(dom: &Dom) -> bool {
    dom.attr(dom.root(), SOURCE_MARKED)
        .is_some_and(|v| !v.is_empty())
}

/// `(elem.get("role") or "").strip().lower()`, compared with an ASCII word (no character
/// outside ASCII lowers into one).
fn role_is(dom: &Dom, n: NodeId, word: &str) -> bool {
    py::strip(dom.attr(n, "role").unwrap_or("")).eq_ignore_ascii_case(word)
}

/// `_is_nav_listing(elem)`: a contents listing the book printed itself.
pub(super) fn is_nav_listing(dom: &Dom, n: NodeId) -> bool {
    if source_marked(dom) {
        if dom.attr(n, SOURCE_TOC).is_some_and(|v| !v.is_empty()) {
            return true;
        }
    } else if dom
        .attr(n, "class")
        .unwrap_or("")
        .split(py::is_space)
        .any(|t| t == "toc")
    {
        return true;
    }
    epub_types(dom, n).iter().any(|t| t == "toc") || role_is(dom, n, "doc-toc")
}

/// `_is_front_matter(elem)`: a dedication, epigraph, copyright page, colophon, or list of
/// illustrations or tables, as the book marks it.
fn is_front_matter(dom: &Dom, n: NodeId) -> bool {
    if source_marked(dom) {
        if dom.attr(n, SOURCE_FRONT).is_some_and(|v| !v.is_empty()) {
            return true;
        }
    } else if dom
        .attr(n, "class")
        .unwrap_or("")
        .to_lowercase()
        .split(py::is_space)
        .any(is_front_matter_token)
    {
        return true;
    }
    if epub_types(dom, n)
        .iter()
        .any(|t| is_front_matter_token(t) || matches!(t.as_str(), "lot" | "loi" | "lov"))
    {
        return true;
    }
    ["doc-dedication", "doc-epigraph", "doc-colophon"]
        .iter()
        .any(|r| role_is(dom, n, r))
}

/// `"".join(n.itertext()).strip()` is not empty: a non-space character in `n`'s text or the
/// text and tail of anything under it (a comment's tail, not its text). Nothing is copied.
fn has_text(dom: &Dom, n: NodeId) -> bool {
    dom.subtree(n).any(|m| {
        if m == n {
            has_words(dom.text(m))
        } else if dom.is_comment(m) {
            has_words(dom.tail(m))
        } else {
            has_words(dom.text(m)) || has_words(dom.tail(m))
        }
    })
}

/// `_is_spacer(elem)`: only no-break spaces or a `<br>`, no picture. `charge` is handed what
/// each look reads before it reads it: a [`TEXT_UNIT`] for each node, and the white space read
/// before a word ends the first look (a node's words are not read).
fn is_spacer(
    dom: &Dom,
    elem: NodeId,
    mut charge: impl FnMut(usize) -> Result<(), ItemError>,
) -> Result<bool, ItemError> {
    // `"".join(elem.itertext())`: `elem`'s text, then each node's below (a comment's tail only).
    let texts = |d: NodeId| -> [&str; 2] {
        if d == elem {
            [dom.text(d), ""]
        } else if dom.is_comment(d) {
            [dom.tail(d), ""]
        } else {
            [dom.text(d), dom.tail(d)]
        }
    };
    // Any words: a no-break space is Python white space, so `replace` then `strip` is `strip`.
    for d in dom.subtree(elem) {
        charge(TEXT_UNIT)?;
        for t in texts(d) {
            let space = t.len() - t.trim_start_matches(py::is_space).len();
            charge(space)?;
            if space < t.len() {
                return Ok(false);
            }
        }
    }
    let mut nbsp = false;
    let mut br = false;
    for d in dom.subtree(elem) {
        let [text, tail] = texts(d);
        charge(TEXT_UNIT + text.len() + tail.len())?;
        nbsp = nbsp || text.contains('\u{a0}') || tail.contains('\u{a0}');
        if !dom.is_comment(d) {
            match dom.tag(d) {
                "img" | "svg" => return Ok(false),
                "br" => br = true,
                _ => {}
            }
        }
    }
    Ok(nbsp || br)
}

/// `_is_empty_anchor(elem)`: an `<a>` that only names a place.
pub(super) fn is_empty_anchor(dom: &Dom, n: NodeId) -> bool {
    !dom.is_comment(n)
        && dom.tag(n) == "a"
        && own_anchor_ids(dom, n).next().is_some()
        && !has_words(dom.text(n))
        && dom.children(n).is_empty()
}

/// `_anchors_follow_rows(elem)`: a row group whose link targets sit after the row each names.
pub(super) fn anchors_follow_rows(dom: &Dom, elem: NodeId) -> bool {
    if !matches!(dom.tag(elem), "table" | "thead" | "tbody" | "tfoot") {
        return false;
    }
    let kinds: String = dom
        .children(elem)
        .iter()
        .filter_map(|&c| {
            if is_empty_anchor(dom, c) {
                Some('A')
            } else if !dom.is_comment(c) && dom.tag(c) == "tr" {
                Some('R')
            } else {
                None
            }
        })
        .collect();
    kinds.starts_with('R') && kinds.ends_with('A') && kinds.trim_end_matches('A').contains('A')
}

/// `_unit_percent(unit)`.
pub(super) fn unit_percent(unit: &str) -> f64 {
    let em = em_percent();
    match unit {
        "$308" | "$505" => em,
        "$319" => em * 0.45 / 12.0,
        "$318" => em / 12.0,
        "$316" => em * 72.0 / 25.4 / 12.0,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::resolver::TextBudget;

    /// A resolved style's pairs, as a case gives them.
    type Css = Vec<(&'static str, PyValue)>;

    /// `_nonzero_length` on the characters where Python's `\s`, `\d` and `float()` differ from
    /// Rust's; each expected value from kfxgen 3641f3d's function, run by name.
    #[test]
    fn a_length_is_nonzero_as_kfxgen_reads_it() {
        let zeros = "0".repeat(400);
        let nines = "9".repeat(400);
        let tiny = format!("0.{zeros}1em");
        let huge = format!("{nines}em");
        let cases: [(&str, bool); 49] = [
            ("", false),
            ("0", false),
            ("0em", false),
            ("-0em", false),
            ("+0.0px", false),
            ("auto", false),
            ("1em", true),
            ("-1em", true),
            (".5em", true),
            ("0.", false),
            ("1.", true),
            (".", false),
            ("..5", false),
            ("1.2.3em", true),
            ("0.0001em", true),
            // Its `float()` is 0: below the smallest float.
            (&tiny, false),
            // Infinity, not 0.
            (&huge, true),
            ("\u{a0}1em", true),
            ("\u{2028}1em", true),
            ("\u{1c}1em", true),
            ("\u{1f}1em", true),
            ("\u{200d}1em", false),
            ("\u{3000}-1em", true),
            ("\u{663}em", true),
            ("\u{660}em", false),
            ("\u{ff13}em", true),
            ("\u{ff10}.\u{ff10}em", false),
            ("1_0em", true),
            ("0_1em", false),
            ("- 1em", false),
            ("+-1em", false),
            ("calc(1em)", false),
            ("e5", false),
            ("0e5", false),
            ("1e-400em", true),
            ("0x1", false),
            ("\u{131}", false),
            ("\u{212a}1em", false),
            ("00.00em", false),
            ("0.5.0em", true),
            ("\u{660}\u{661}em", true),
            ("1\u{660}", true),
            // `²` is a digit (No), not a decimal one (Nd): `\d` does not match it.
            ("\u{b2}em", false),
            ("--1em", false),
            ("\u{130}", false),
            ("\u{3a3}em", false),
            ("\u{3c2}1em", false),
            ("\u{1d}1em", true),
            ("\u{1e}1em", true),
        ];
        for (value, want) in cases {
            let v = PyValue::Str(value.to_owned());
            assert_eq!(nonzero_length(Some(&v)), want, "{value:?}");
        }
        assert!(!nonzero_length(None));
        assert!(!nonzero_length(Some(&PyValue::None)));
    }

    /// `str(display or "").strip().lower()`, as `_inline_blocks_as_spans` and
    /// `_styles_its_own_box` read it: whether it is `inline` or `inline-block`, and whether
    /// `inline-block`; each from Python.
    #[test]
    fn a_display_is_read_as_kfxgen_reads_it() {
        let budget = TextBudget::new();
        let cases = [
            (" Inline\u{2028}", true, false),
            ("\u{1c}inline", true, false),
            ("\u{1d} inline \u{1e}", true, false),
            ("\u{130}NLINE", false, false),
            ("inl\u{131}ne", false, false),
            ("INLINE-BLOCK\u{a0}", true, true),
            ("\u{200d}inline", false, false),
            ("\u{212a}nline", false, false),
            ("inline\u{3c2}", false, false),
            ("INLINE-BLOCK", true, true),
            ("inline_block", false, false),
        ];
        for (value, inline, block) in cases {
            let css = Resolved::of(vec![("display", PyValue::Str(value.to_owned()))], &budget);
            let display = keyword(Some(&css), "display").unwrap();
            let got = (
                matches!(display.as_str(), "inline" | "inline-block"),
                display == "inline-block",
            );
            assert_eq!(got, (inline, block), "{value:?}");
        }
    }

    /// `_styles_its_own_box(css)` against kfxgen 3641f3d's function, run by name on the same
    /// dicts (a key left out is None).
    #[test]
    fn an_own_box_is_what_kfxgen_keeps_a_block() {
        let budget = TextBudget::new();
        let s = |v: &str| PyValue::Str(v.to_owned());
        let pads =
            |left: &str, right: &str| PyValue::Tuple(vec![s("0"), s(right), s("0"), s(left)]);
        let sides = |kind: &str, width: &str, colour: &str| {
            PyValue::Tuple(vec![PyValue::Tuple(vec![s(kind), s(width), s(colour)]); 4])
        };
        let none = sides("none", "3", "black");
        let bottom = PyValue::Tuple(vec![
            PyValue::Tuple(vec![s("none"), s("3"), s("black")]),
            PyValue::Tuple(vec![s("none"), s("3"), s("black")]),
            PyValue::Tuple(vec![s("solid"), s("0.72"), s("black")]),
            PyValue::Tuple(vec![s("none"), s("3"), s("black")]),
        ]);
        let cases: Vec<(&str, Css, bool)> = vec![
            ("nothing", vec![], false),
            ("pad left", vec![("padding-sides", pads("10px", "0"))], true),
            (
                "pad right",
                vec![("padding-sides", pads("0", "10px"))],
                true,
            ),
            (
                "pad top only",
                vec![(
                    "padding-sides",
                    PyValue::Tuple(vec![s("1em"), s("0"), s("1em"), s("0")]),
                )],
                false,
            ),
            // `("%", 0.0)` is a tuple, and true.
            ("pad 0%", vec![("padding-sides", pads("0%", "0"))], true),
            (
                "pad nbsp",
                vec![("padding-sides", pads("\u{a0}1px", "0"))],
                true,
            ),
            (
                "pad arabic",
                vec![("padding-sides", pads("\u{661}px", "0"))],
                true,
            ),
            (
                "pad font 0",
                vec![
                    ("padding-sides", pads("1em", "0")),
                    ("font-size", PyValue::Float(0.0)),
                ],
                true,
            ),
            ("ml 0em", vec![("margin-left", s("0em"))], false),
            ("mr -0em", vec![("margin-right", s("-0em"))], false),
            ("ml auto", vec![("margin-left", s("auto"))], false),
            ("mr 1em", vec![("margin-right", s("1em"))], true),
            ("ml arabic", vec![("margin-left", s("\u{663}em"))], true),
            ("border none", vec![("border-sides", none)], false),
            ("border bottom", vec![("border-sides", bottom)], true),
            (
                "border transparent",
                vec![("border-sides", sides("solid", "0.72", "transparent"))],
                false,
            ),
            (
                "border zero width",
                vec![("border-sides", sides("solid", "0", "red"))],
                false,
            ),
            ("width auto", vec![("width", s("auto"))], false),
            ("width AUTO", vec![("width", s(" AUTO\u{2028}"))], false),
            ("width empty", vec![("width", s(""))], false),
            // A width of spaces is true, and not "auto" once stripped.
            ("width spaces", vec![("width", s("   "))], true),
            ("width 10em", vec![("width", s("10em"))], true),
            ("align inline", vec![("own-text-align", s("left"))], false),
            (
                "align ib",
                vec![
                    ("own-text-align", s("left")),
                    ("display", s("inline-block")),
                ],
                true,
            ),
            (
                "align ib spaces",
                vec![
                    ("own-text-align", s(" \u{a0}")),
                    ("display", s("inline-block")),
                ],
                false,
            ),
            (
                "align ib upper",
                vec![
                    ("own-text-align", s("left")),
                    ("display", s(" Inline-Block")),
                ],
                true,
            ),
        ];
        for (name, pairs, want) in cases {
            let css = Resolved::of(pairs, &budget);
            let display = keyword(Some(&css), "display").unwrap();
            assert_eq!(styles_its_own_box(&css, &display).unwrap(), want, "{name}");
        }
        // kfxgen b6d1fa5: a padding that is no finite number ("1.2.3px", as calibre hands it
        // on too, or 400 digits) is none, and a side whose colour is unreadable or a
        // percentage past a float is drawn; none raises.
        let nines = "9".repeat(400);
        let own = |pairs| {
            let css = Resolved::of(pairs, &budget);
            styles_its_own_box(&css, "inline").unwrap()
        };
        let pad = format!("{nines}px");
        for padding in ["1.2.3px", "1.2 0.3px", &pad] {
            assert!(
                !own(vec![("padding-sides", pads(padding, "0"))]),
                "{padding:.12}"
            );
        }
        for colour in [
            format!("rgb({nines}%,0,0)"),
            format!("rgba(1,2,3,{nines})"),
            "rgba(1,2,3,1.2.3)".to_owned(),
        ] {
            let drawn = vec![("border-sides", sides("solid", "0.72", &colour))];
            assert!(own(drawn), "{colour:.20}");
        }
    }
}
