// SPDX-License-Identifier: GPL-3.0-only
//! A chapter of the model's `chapters` argument, read into what `_build_chapter_content` works
//! from. What kfxgen does with a chapter or block key not ported yet is
//! [`GenerateError::Unsupported`], so a book needing it fails rather than coming out different.
//! A key the port neither reads nor knowingly ignores is a [`GenerateError::Model`] naming it.

use super::block_styles::{BlockStyle, Length, number, read_block_style, read_length};
use super::boxes::{BoxBlock, ListItem, RuleStyle, read_box, read_rule};
use super::images;
use super::inline::{Anchors, Span, TocLink, read_spans};
use super::nav::{SubEntry, read_sub_entries};
use super::styles::{Clear, read_clear};
use super::tables::{self, Table};
use super::writing::Bidi;
use super::{GenerateError, model_err};
use crate::pyvalue::{PyValue, truthy};

use GenerateError::Unsupported;

/// Chapter keys whose value, when true, takes kfxgen down a path not ported yet.
const CHAPTER_UNPORTED: [(&str, &str); 1] = [("_is_cover", "a cover chapter in the arguments")];

/// Block keys whose value, when true, takes kfxgen down a path not ported yet.
const BLOCK_UNPORTED: [(&str, &str); 5] = [
    ("float_wrapped", "floated pictures"),
    ("in_cell_paragraph", "tables"),
    ("table", "tables"),
    ("trailing", "a block's own trailing text"),
    ("label_texts", "equations"),
];

/// Keys kfxgen's converter writes that no generator code reads, kept only so the model
/// matches kfxgen's (phase 3 research, book §3 and blocks §2), at any level. `font_px` is a
/// box block's own; its `box`'s is read.
pub(crate) const IGNORED_KEYS: [&str; 14] = [
    "_spine_file",
    "_from_spine",
    "_had_nav_listing",
    "_nav_listing_at",
    "_listing_keys",
    "anchor_ids",
    "row",
    "front_matter",
    "break_before",
    "own_bottom_em",
    "bottom_in_em",
    "outer_em_ratio",
    "padding_below",
    "font_px",
];

/// Every chapter key `read_chapter` reads, `CHAPTER_UNPORTED`'s included.
pub(crate) const CHAPTER_KEYS: [&str; 15] = [
    "title",
    "text",
    "blocks",
    "toc_level",
    "font_size",
    "heading_level",
    "anchor_keys",
    "anchor_offsets",
    "toc_links",
    "sub_entries",
    "preserved_images",
    "_omit_title_heading",
    "_omit_from_toc",
    "page_bidi",
    "_is_cover",
];

/// Every block key `read_block`, `read_chapter`, `read_box`, `read_rule` and
/// `read_table_block` read, `BLOCK_UNPORTED`'s included.
pub(crate) const BLOCK_KEYS: [&str; 30] = [
    "type",
    "text",
    "spans",
    "block_style",
    "heading",
    "heading_level",
    "in_list",
    "margin_above",
    "margin_below",
    "space_above",
    "tight",
    "picture_align",
    "picture_block",
    "pictures_apart",
    "picture_boxes",
    "list_item",
    "anchor_keys",
    "anchor_offsets",
    "writing_mode",
    "box",
    "blocks",
    "rule",
    "table",
    "trailing_space",
    "preformatted",
    "float_wrapped",
    "in_cell_paragraph",
    "trailing",
    "clear",
    "label_texts",
];

/// `d`'s first key outside `read` and [`IGNORED_KEYS`] is a [`GenerateError::Model`]:
/// "a model key the port does not know: " and the key's place in the model.
pub(crate) fn known_keys(d: &PyValue, read: &[&str], at: &str) -> Result<(), GenerateError> {
    let PyValue::Dict(pairs) = d else {
        return Ok(());
    };
    for (k, _) in pairs {
        match k.as_str() {
            Some(k) if read.contains(&k) || IGNORED_KEYS.contains(&k) => {}
            Some(k) => {
                return Err(model_err(format!(
                    "a model key the port does not know: {at}.{k}"
                )));
            }
            None => {
                return Err(model_err(format!(
                    "a model key the port does not know: {at}: {k:?}"
                )));
            }
        }
    }
    Ok(())
}

pub(crate) struct Chapter {
    pub title: String,
    pub text: String,
    pub blocks: Option<Vec<Block>>,
    pub toc_level: i64,
    pub font_size: f64,
    /// Its own heading's level: a rebuilt contents page's (#580).
    pub heading_level: Option<i64>,
    /// The keys of blocks the converter replaced (#436).
    pub anchor_keys: Vec<String>,
    pub toc_links: Vec<TocLink>,
    /// Contents entries that name a place in the chapter (#363).
    pub sub_entries: Vec<SubEntry>,
    /// Pictures of a contents page the converter replaced, as tokens (#117).
    pub preserved_images: Vec<String>,
    /// kfxgen's cover page (#32): no heading, not in the contents.
    pub is_cover: bool,
    /// The caller's: no heading of kfxgen's (#33), and not in the contents.
    pub omit_title_heading: bool,
    pub omit_from_toc: bool,
    /// `_chapter_writing_mode` (:942): its first block's that carries one.
    pub writing_mode: Option<String>,
    /// The converter's: a rebuilt contents page's direction and language (#714).
    pub page_bidi: Option<Bidi>,
}

impl Chapter {
    /// Whether it is vertical-rl text: `(_chapter_writing_mode(chapter) or
    /// self._book_writing_mode) == "vertical-rl"` (0bc705d :6327, :7514).
    pub(crate) fn vertical(&self, vertical_book: bool) -> bool {
        match self.writing_mode.as_deref() {
            Some(mode) => mode == "vertical-rl",
            None => vertical_book,
        }
    }

    /// The cover's page (:4897).
    pub(crate) fn cover() -> Self {
        Chapter {
            title: String::new(),
            text: images::cover_token(),
            blocks: None,
            toc_level: 0,
            font_size: 1.0,
            heading_level: None,
            anchor_keys: Vec::new(),
            toc_links: Vec::new(),
            sub_entries: Vec::new(),
            preserved_images: Vec::new(),
            is_cover: true,
            omit_title_heading: false,
            omit_from_toc: true,
            writing_mode: None,
            page_bidi: None,
        }
    }
}

/// A paragraph, a block of type None or "text", a table, a rule or a box.
#[derive(Clone)]
pub(crate) struct Block {
    pub text: String,
    pub heading: bool,
    pub heading_level: Option<i64>,
    /// A scene break's space above, in ems (#230).
    pub space_above: f64,
    pub spans: Vec<Span>,
    pub anchors: Anchors,
    pub table: Option<Box<Table>>,
    pub rule: Option<RuleStyle>,
    pub boxed: Option<Box<BoxBlock>>,
    pub style: Option<Box<BlockStyle>>,
    /// The book's margins, in ems (#553): `margin_above` None when absent, `Some(None)` for
    /// a None kfxgen reads as it is (`"margin_above" in block`).
    pub margin_above: Option<Option<f64>>,
    pub margin_below: f64,
    /// The side it starts below the floats on (#381).
    pub clear: Clear,
    /// A list item's line, set with no space above (#701).
    pub tight: bool,
    /// `<pre>` text or `white-space: pre`: trimmed of ASCII spaces on its right only, never cut
    /// at its picture lines, its pictures not floated in a frame (#202; :5984 and :6325 at
    /// kfxgen 973a52e).
    pub preformatted: bool,
    /// What a part cut before an empty line keeps after its words (#602, #626): never the
    /// model's.
    pub trailing: String,
    /// The text-align a picture walked as a block of its own inherits, having no
    /// `block_style` (#757, 0bc705d :5890).
    pub picture_align: Option<String>,
    /// A picture set `display: block`: a block picture in a vertical book's horizontal block
    /// (PVA H10, a1ba662).
    pub picture_block: bool,
    /// Pictures set `display: block`: kept apart, an entry each (#762, bd68f30).
    pub pictures_apart: bool,
    /// The (left, right) margins of the boxes a picture's block is in, outermost first
    /// (#769, f605dd6).
    pub picture_boxes: Vec<[Option<Length>; 2]>,
    /// A list item of one paragraph (#768, 7511ea5).
    pub list_item: Option<ListItem>,
    /// Its file's writing mode (#247), on a chapter's own blocks: what
    /// `_chapter_writing_mode` (:942) looks for.
    pub writing_mode: Option<String>,
}

impl Block {
    /// `{"text": text, "spans": []}`.
    pub(crate) fn plain(text: String) -> Self {
        Block {
            text,
            heading: false,
            heading_level: None,
            space_above: 0.0,
            spans: Vec::new(),
            anchors: Anchors::default(),
            table: None,
            rule: None,
            boxed: None,
            style: None,
            margin_above: None,
            margin_below: 0.0,
            clear: None,
            tight: false,
            preformatted: false,
            trailing: String::new(),
            picture_align: None,
            picture_block: false,
            pictures_apart: false,
            picture_boxes: Vec::new(),
            list_item: None,
            writing_mode: None,
        }
    }

    /// `_is_text_block`'s and `_label_blocks`' block of type None or "text".
    pub(crate) fn is_paragraph(&self) -> bool {
        self.table.is_none() && self.rule.is_none() && self.boxed.is_none()
    }
}

/// The chapters of `generate_full_book`'s `chapters` argument.
pub(crate) fn read_chapters(chapters: &PyValue) -> Result<Vec<Chapter>, GenerateError> {
    let list = chapters
        .as_list()
        .ok_or_else(|| model_err("chapters: a list"))?;
    list.iter()
        .enumerate()
        .map(|(i, ch)| read_chapter(ch, &format!("chapters[{i}]")))
        .collect()
}

fn read_chapter(ch: &PyValue, at: &str) -> Result<Chapter, GenerateError> {
    known_keys(ch, &CHAPTER_KEYS, at)?;
    for (key, feature) in CHAPTER_UNPORTED {
        if truthy(ch.get(key)) {
            return Err(Unsupported(feature));
        }
    }
    // `IonDecimal(str(font_size))`: an int other than 1 would print with no ".0".
    let font_size = match ch.get("font_size") {
        None | Some(PyValue::Int(1)) => 1.0,
        Some(PyValue::Float(f)) => *f,
        Some(_) => return Err(Unsupported("a chapter's own font size")),
    };
    let text_of = |key: &str| match ch.get(key) {
        Some(PyValue::Str(s)) => Ok(s.clone()),
        _ => Err(model_err(format!("{at}.{key}: a string"))),
    };
    let title = text_of("title")?;
    let text = text_of("text")?;
    let blocks = match ch.get("blocks") {
        None | Some(PyValue::None) => None,
        Some(v) => Some(
            v.as_list()
                .ok_or_else(|| model_err(format!("{at}.blocks: a list")))?
                .iter()
                .enumerate()
                .map(|(j, b)| {
                    let mut block = read_block(b, &format!("{at}.blocks[{j}]"), 0)?;
                    block.writing_mode = match b.get("writing_mode") {
                        Some(PyValue::Str(m)) if !m.is_empty() => Some(m.clone()),
                        m if truthy(m) => {
                            return Err(model_err(format!("{at}.blocks: a writing_mode string")));
                        }
                        _ => None,
                    };
                    Ok(block)
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    let toc_level = match ch.get("toc_level") {
        None => 0,
        Some(PyValue::Int(n)) => *n,
        Some(_) => return Err(model_err(format!("{at}.toc_level: an int"))),
    };
    // A level picks one of `_HEADING_LEVEL_UNITS`' six (:1840), as a block's does.
    let heading_level = match ch.get("heading_level") {
        Some(v) if v.is_truthy() => match v.as_int() {
            Some(n @ 1..=6) => Some(n),
            _ => return Err(model_err(format!("{at}.heading_level: 1 to 6"))),
        },
        _ => None,
    };
    let toc_links = match ch.get("toc_links") {
        Some(v) if v.is_truthy() => v
            .as_list()
            .ok_or_else(|| model_err(format!("{at}.toc_links: a list")))?
            .iter()
            .enumerate()
            .map(|(j, link)| TocLink::read(link, &format!("{at}.toc_links[{j}]")))
            .collect::<Result<_, _>>()?,
        _ => Vec::new(),
    };
    let preserved_images = match ch.get("preserved_images") {
        Some(v) if v.is_truthy() => v
            .as_list()
            .and_then(|l| l.iter().map(|t| t.as_str().map(str::to_owned)).collect())
            .ok_or_else(|| model_err(format!("{at}.preserved_images: a list of strings")))?,
        _ => Vec::new(),
    };
    let writing_mode = first_writing_mode(blocks.as_deref().unwrap_or_default());
    Ok(Chapter {
        title,
        text,
        blocks,
        toc_level,
        font_size,
        heading_level,
        anchor_keys: Anchors::read(ch, at)?.keys,
        toc_links,
        sub_entries: read_sub_entries(ch.get("sub_entries"), &format!("{at}.sub_entries"))?,
        preserved_images,
        is_cover: false,
        omit_title_heading: truthy(ch.get("_omit_title_heading")),
        omit_from_toc: truthy(ch.get("_omit_from_toc")),
        writing_mode,
        page_bidi: Bidi::read(ch.get("page_bidi"), &format!("{at}.page_bidi"))?,
    })
}

/// `_chapter_writing_mode` (:942): the mode of the first block that carries one.
pub(crate) fn first_writing_mode(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| b.writing_mode.clone())
}

/// A block's `picture_boxes` (f605dd6): `((left, right), ...)`, each a length or None.
fn read_picture_boxes(
    v: Option<&PyValue>,
    at: &str,
) -> Result<Vec<[Option<Length>; 2]>, GenerateError> {
    let Some(boxes) = v.filter(|v| v.is_truthy()) else {
        return Ok(Vec::new());
    };
    let err = || model_err(format!("{at}.picture_boxes: (left, right) lengths or None"));
    let side = |v: &PyValue| match v {
        PyValue::None => Ok(None),
        v => read_length(v).map(Some).ok_or_else(err),
    };
    boxes
        .as_list()
        .ok_or_else(err)?
        .iter()
        .map(|b| match b.as_list() {
            Some([left, right]) => Ok([side(left)?, side(right)?]),
            _ => Err(err()),
        })
        .collect()
}

/// A number or None, as `block.get(key) or 0.0` reads it.
pub(crate) fn ems(b: &PyValue, key: &str, at: &str) -> Result<Option<f64>, GenerateError> {
    match b.get(key) {
        None | Some(PyValue::None) => Ok(None),
        Some(v) => number(v)
            .map(Some)
            .ok_or_else(|| model_err(format!("{at}.{key}: a number"))),
    }
}

/// `boxes_around` counts the boxes the block is in.
pub(crate) fn read_block(
    b: &PyValue,
    at: &str,
    boxes_around: usize,
) -> Result<Block, GenerateError> {
    known_keys(b, &BLOCK_KEYS, at)?;
    let kind = match b.get("type") {
        None | Some(PyValue::None) => None,
        Some(PyValue::Str(t)) if t == "text" => None,
        Some(PyValue::Str(t)) if t == "table" => return tables::read_table_block(b, at),
        Some(PyValue::Str(t)) if t == "rule" || t == "box" => Some(t.as_str()),
        Some(_) => return Err(Unsupported("a block type")),
    };
    for (key, feature) in BLOCK_UNPORTED {
        if truthy(b.get(key)) {
            return Err(Unsupported(feature));
        }
    }
    let margins = |mut block: Block| -> Result<Block, GenerateError> {
        block.margin_above = match b.get("margin_above") {
            None => None,
            Some(_) => Some(ems(b, "margin_above", at)?),
        };
        block.margin_below = ems(b, "margin_below", at)?.unwrap_or(0.0);
        block.clear = read_clear(b.get("clear"), at)?;
        if let Some(rule) = &mut block.rule {
            rule.clear = block.clear;
        }
        block.anchors = Anchors::read(b, at)?;
        Ok(block)
    };
    // `page_bidi` reads a rule's or box's own `block_style`, and a rule's `box`; kfxgen prints
    // a rule's text. None is ported, and the converter writes none.
    if kind.is_some() && truthy(b.get("block_style").and_then(|s| s.get("bidi"))) {
        return Err(Unsupported("a direction on a rule's or box's own style"));
    }
    if kind == Some("rule") && (truthy(b.get("box")) || truthy(b.get("text"))) {
        return Err(Unsupported("a rule with text or a box"));
    }
    match kind {
        Some("rule") => {
            return margins(Block {
                rule: Some(read_rule(b, at)?),
                ..Block::plain(String::new())
            });
        }
        Some(_) => {
            let boxed = read_box(b, at, boxes_around + 1)?;
            let text = match b.get("text") {
                Some(PyValue::Str(s)) => s.clone(),
                _ => return Err(model_err(format!("{at}.text: a string"))),
            };
            return margins(Block {
                boxed: Some(Box::new(boxed)),
                ..Block::plain(text)
            });
        }
        None => {}
    }
    if truthy(b.get("box")) {
        return Err(Unsupported("boxes"));
    }
    let text = match b.get("text") {
        Some(PyValue::Str(s)) => s.clone(),
        _ => return Err(model_err(format!("{at}.text: a string"))),
    };
    let heading_level = match b.get("heading_level") {
        Some(v) if v.is_truthy() => match v.as_int() {
            Some(n @ 1..=6) => Some(n),
            _ => return Err(model_err(format!("{at}.heading_level: 1 to 6"))),
        },
        _ => None,
    };
    // A list item's picture isn't floated (#701), not ported.
    if truthy(b.get("in_list")) && images::has_picture(&text) {
        return Err(Unsupported("a picture in a list item"));
    }
    margins(Block {
        heading: truthy(b.get("heading")),
        heading_level,
        space_above: ems(b, "space_above", at)?.unwrap_or(0.0),
        spans: read_spans(b.get("spans"), at)?,
        style: read_block_style(b.get("block_style"), at)?,
        tight: truthy(b.get("tight")),
        preformatted: truthy(b.get("preformatted")),
        picture_align: match b.get("picture_align") {
            None | Some(PyValue::None) => None,
            Some(PyValue::Str(a)) => Some(a.clone()),
            Some(_) => return Err(model_err(format!("{at}.picture_align: a string"))),
        },
        picture_block: truthy(b.get("picture_block")),
        pictures_apart: truthy(b.get("pictures_apart")),
        picture_boxes: read_picture_boxes(b.get("picture_boxes"), at)?,
        list_item: ListItem::read(b.get("list_item"), &format!("{at}.list_item"))?,
        ..Block::plain(text)
    })
}
