// SPDX-License-Identifier: GPL-3.0-only
//! Native tables (#219): a table block read from the model, and what the chapter title cut
//! (`native_generator.py:1187` and on) reads of its rows. `table_chunks` makes its
//! storyline entries, `table_styles` their `$157` styles.

use std::collections::BTreeSet;

use deckle_kfx::ion::Decimal;

use super::block_styles::{BlockStyle, number, read_block_style, unit_symbol};
use super::chapters::{Block, ems, known_keys};
use super::images;
use super::inline::{Anchors, Span, read_spans};
use super::inline_pictures::cut_after_picture_lines;
use super::table_styles::padding_values;
use super::writing::Bidi;
use super::{GenerateError, model_err, py};
use crate::pyvalue::{PyValue, truthy};

use GenerateError::Unsupported;

/// A border as `_border_key` (:1986) keys it: `(side, (style, width in pt, ARGB or None))`
/// in side order, never empty.
pub(crate) type Border = Vec<(String, (String, f64, Option<i64>))>;

/// A cell's padding side: ems, or `("%", n)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Pad {
    Em(f64),
    Pct(f64),
}

/// A padding as `_border_key` keys it: `(side, value)` in side order, never empty.
pub(crate) type Padding = Vec<(String, Pad)>;

/// `("col" or "cell", [percent or None per column])` (converter `_column_widths`).
pub(crate) type ColumnWidths = (String, Vec<Option<f64>>);

/// A cell spacing as `_table_entry_keys` writes it (#850): `IonDecimal(f"{round(n, 4):g}")`
/// and its unit's symbol.
pub(crate) type Spacing = (Decimal, String);

#[derive(Clone)]
pub(crate) struct Table {
    pub rows: Vec<Row>,
    pub anchor_keys: Vec<String>,
    pub border: Option<Border>,
    /// Its own `border-collapse` is `collapse` (#850).
    pub collapse: bool,
    /// Its cell spacing, horizontal then vertical, each where the model gives one; Previewer's
    /// default 0.9pt where not (#850).
    pub spacing: [Option<Spacing>; 2],
    pub column_widths: Option<ColumnWidths>,
    pub width: Option<f64>,
    /// `bidi`: `{}` sets none inside it, where None takes the container's (#246).
    pub bidi: Option<Bidi>,
    /// A horizontal-tb table in vertical text (#247).
    pub horizontal: bool,
}

#[derive(Clone)]
pub(crate) struct Row {
    /// "head", "body" or "foot".
    pub group: &'static str,
    pub border: Option<Border>,
    pub group_border: Option<Border>,
    /// Its own direction and its group's (#605).
    pub bidi: Option<Bidi>,
    pub group_bidi: Option<Bidi>,
    pub anchor_keys: Vec<String>,
    pub cells: Vec<Cell>,
    /// Where the row sat in the source (:872), else its index.
    pub source_order: Option<i64>,
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub text: String,
    pub spans: Vec<Span>,
    pub anchors: Anchors,
    pub header: bool,
    pub not_bold: bool,
    pub heading: bool,
    pub colspan: i64,
    pub rowspan: i64,
    pub valign: Option<String>,
    pub border: Option<Border>,
    pub width_set: bool,
    pub padding: Option<Padding>,
    pub background: Option<i64>,
    /// A cell holding several blocks (#261).
    pub paragraphs: Vec<Paragraph>,
    pub style: Option<Box<BlockStyle>>,
}

#[derive(Clone)]
pub(crate) struct Paragraph {
    pub text: String,
    pub spans: Vec<Span>,
    pub anchors: Anchors,
    pub heading: bool,
    pub style: Option<Box<BlockStyle>>,
    /// Its margins in ems, written on its entry (#655).
    pub space_above: Option<f64>,
    pub space_below: Option<f64>,
}

/// An optional model value: None when absent or None, else `read` of it or `err`.
pub(crate) fn opt<T>(
    v: Option<&PyValue>,
    read: impl FnOnce(&PyValue) -> Option<T>,
    err: impl FnOnce() -> GenerateError,
) -> Result<Option<T>, GenerateError> {
    match v {
        None | Some(PyValue::None) => Ok(None),
        Some(v) => read(v).map(Some).ok_or_else(err),
    }
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

/// A dict of sides, sorted, as `_border_key` (:1986) keys it; None when empty.
pub(crate) fn read_sides<T>(
    v: Option<&PyValue>,
    at: &str,
    expected: &str,
    side: impl Fn(&PyValue) -> Option<T>,
) -> Result<Option<Vec<(String, T)>>, GenerateError> {
    let err = || model_err(format!("{at}: {expected}"));
    let pairs = match v {
        None | Some(PyValue::None) => return Ok(None),
        Some(PyValue::Dict(pairs)) => pairs,
        Some(_) => return Err(err()),
    };
    let mut out = pairs
        .iter()
        .map(|(k, v)| {
            let name = k.as_str().filter(|s| SIDES.contains(s))?;
            Some((name.to_owned(), side(v)?))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(err)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((!out.is_empty()).then_some(out))
}

pub(crate) fn read_border(v: Option<&PyValue>, at: &str) -> Result<Option<Border>, GenerateError> {
    read_sides(v, at, "{side: (style, width, colour)}", |spec| {
        let [kind, width, colour] = spec.as_list()? else {
            return None;
        };
        let colour = match colour {
            PyValue::None => None,
            c => Some(c.as_int()?),
        };
        Some((kind.as_str()?.to_owned(), number(width)?, colour))
    })
}

pub(crate) fn read_padding(
    v: Option<&PyValue>,
    at: &str,
) -> Result<Option<Padding>, GenerateError> {
    read_sides(v, at, "{side: ems or (\"%\", n)}", |p| match p {
        PyValue::Tuple(_) | PyValue::List(_) => Some(Pad::Pct(number(p.as_list()?.get(1)?)?)),
        p => Some(Pad::Em(number(p)?)),
    })
}

/// A table's `spacing` as `_table_entry_keys` reads it: none when falsy, else pairs of (number,
/// unit symbol), of which `zip` takes two, horizontal then vertical. kfxgen raises when it
/// serializes an infinite number (`abs()` of a str); a 400-digit `border-spacing` gives one.
fn read_spacing(v: Option<&PyValue>, at: &str) -> Result<[Option<Spacing>; 2], GenerateError> {
    let mut out = [None, None];
    if !truthy(v) {
        return Ok(out);
    }
    let err = || {
        model_err(format!(
            "{at}: [(finite number, unit), (finite number, unit)]"
        ))
    };
    let pairs = v.and_then(PyValue::as_list).ok_or_else(err)?;
    for (slot, pair) in out.iter_mut().zip(pairs) {
        let Some([n, unit]) = pair.as_list() else {
            return Err(err());
        };
        let n = number(n).ok_or_else(err)?;
        let value = py::checked_decimal(&py::format_g(py::round(n, 4), 6)).ok_or_else(err)?;
        *slot = Some((value, unit_symbol(unit).ok_or_else(err)?.to_owned()));
    }
    Ok(out)
}

fn read_keys(d: &PyValue, at: &str) -> Result<Vec<String>, GenerateError> {
    Ok(Anchors::read(d, at)?.keys)
}

/// Every key of a table, a row and a cell that their readers read.
const TABLE_KEYS: [&str; 10] = [
    "rows",
    "column_widths",
    "border",
    "collapse",
    "spacing",
    "width",
    "bidi",
    "horizontal",
    "anchor_keys",
    "anchor_offsets",
];
const ROW_KEYS: [&str; 9] = [
    "group",
    "cells",
    "border",
    "group_border",
    "bidi",
    "group_bidi",
    "anchor_keys",
    "anchor_offsets",
    "source_order",
];
const CELL_KEYS: [&str; 16] = [
    "text",
    "spans",
    "paragraphs",
    "header",
    "not_bold",
    "heading",
    "colspan",
    "rowspan",
    "valign",
    "border",
    "width_set",
    "padding",
    "background",
    "block_style",
    "anchor_keys",
    "anchor_offsets",
];
/// Every key of a cell paragraph that `read_paragraph` reads, and three it ignores.
const PARAGRAPH_KEYS: [&str; 13] = [
    "type",
    "text",
    "spans",
    "block_style",
    "margin_above",
    "space_above",
    "margin_below",
    "heading",
    "anchor_keys",
    "anchor_offsets",
    // kfxgen's generator does not read these three on a text cell paragraph (the text entry
    // `_emit_table_chunks` writes for one, d43b54f); `tight` is the converter's mark on a line
    // of a run of short ones (#331).
    "heading_level",
    "preformatted",
    "tight",
];

/// A block of type "table".
pub(crate) fn read_table_block(b: &PyValue, at: &str) -> Result<Block, GenerateError> {
    // Read by `_emit_table_chunks` (#680) and `page_bidi`, and not ported.
    if truthy(b.get("trailing_space")) {
        return Err(Unsupported("spacers"));
    }
    if truthy(b.get("block_style")) {
        return Err(Unsupported("block styles"));
    }
    // `_heading_near_start` (:1227) and `page_bidi` read these on any block.
    if truthy(b.get("heading")) {
        return Err(Unsupported("a table marked as a heading"));
    }
    if truthy(b.get("box")) {
        return Err(Unsupported("boxes"));
    }
    let text = match b.get("text") {
        Some(PyValue::Str(s)) => s.clone(),
        _ => return Err(model_err(format!("{at}.text: a string"))),
    };
    let t = b
        .get("table")
        .ok_or_else(|| model_err(format!("{at}.table: a dict")))?;
    let at_t = format!("{at}.table");
    known_keys(t, &TABLE_KEYS, &at_t)?;
    let bidi = Bidi::read(t.get("bidi"), &format!("{at_t}.bidi"))?;
    let rows = t
        .get("rows")
        .and_then(PyValue::as_list)
        .ok_or_else(|| model_err(format!("{at_t}.rows: a list")))?
        .iter()
        .enumerate()
        .map(|(j, r)| read_row(r, &format!("{at_t}.rows[{j}]")))
        .collect::<Result<_, _>>()?;
    let column_widths = opt(
        t.get("column_widths"),
        |v| {
            let [source, widths] = v.as_list()? else {
                return None;
            };
            let widths = widths
                .as_list()?
                .iter()
                .map(|w| match w {
                    PyValue::None => Some(None),
                    w => number(w).map(Some),
                })
                .collect::<Option<_>>()?;
            Some((source.as_str()?.to_owned(), widths))
        },
        || model_err(format!("{at_t}.column_widths: (source, [percent or None])")),
    )?;
    let table = Table {
        rows,
        anchor_keys: read_keys(t, &at_t)?,
        border: read_border(t.get("border"), &format!("{at_t}.border"))?,
        collapse: truthy(t.get("collapse")),
        spacing: read_spacing(t.get("spacing"), &format!("{at_t}.spacing"))?,
        column_widths,
        width: opt(t.get("width"), number, || {
            model_err(format!("{at_t}.width: a number"))
        })?,
        bidi,
        horizontal: truthy(t.get("horizontal")),
    };
    // kfxgen's `quantize` raises on a side it can't write in 28 digits (:2071).
    for (j, row) in table.rows.iter().enumerate() {
        for (k, cell) in row.cells.iter().enumerate() {
            if let Some(p) = &cell.padding
                && padding_values(p, table.width).is_none()
            {
                return Err(model_err(format!(
                    "{at_t}.rows[{j}].cells[{k}].padding: a side kfxgen can write in 28 digits"
                )));
            }
        }
    }
    Ok(Block {
        anchors: Anchors::read(b, at)?,
        clear: super::styles::read_clear(b.get("clear"), at)?,
        table: Some(Box::new(table)),
        ..Block::plain(text)
    })
}

fn read_row(r: &PyValue, at: &str) -> Result<Row, GenerateError> {
    known_keys(r, &ROW_KEYS, at)?;
    let group = match r.get("group").and_then(PyValue::as_str) {
        Some("head") => "head",
        Some("body") => "body",
        Some("foot") => "foot",
        _ => return Err(model_err(format!("{at}.group: head, body or foot"))),
    };
    let cells = r
        .get("cells")
        .and_then(PyValue::as_list)
        .ok_or_else(|| model_err(format!("{at}.cells: a list")))?
        .iter()
        .enumerate()
        .map(|(k, c)| read_cell(c, &format!("{at}.cells[{k}]")))
        .collect::<Result<_, _>>()?;
    Ok(Row {
        group,
        border: read_border(r.get("border"), &format!("{at}.border"))?,
        group_border: read_border(r.get("group_border"), &format!("{at}.group_border"))?,
        bidi: Bidi::read(r.get("bidi"), &format!("{at}.bidi"))?,
        group_bidi: Bidi::read(r.get("group_bidi"), &format!("{at}.group_bidi"))?,
        anchor_keys: read_keys(r, at)?,
        cells,
        // `rows[j].get("source_order", j)`: a None is sorted against ints, which raises.
        source_order: match r.get("source_order") {
            None => None,
            Some(v) => Some(
                v.as_int()
                    .ok_or_else(|| model_err(format!("{at}.source_order: an int")))?,
            ),
        },
    })
}

fn read_cell(c: &PyValue, at: &str) -> Result<Cell, GenerateError> {
    known_keys(c, &CELL_KEYS, at)?;
    let text = match c.get("text") {
        Some(PyValue::None) => String::new(),
        Some(PyValue::Str(s)) => s.clone(),
        _ => return Err(model_err(format!("{at}.text: a string or None"))),
    };
    let span = |key: &str| match c.get(key) {
        None => Ok(1),
        Some(PyValue::Int(n)) => Ok(*n),
        Some(_) => Err(model_err(format!("{at}.{key}: an int"))),
    };
    let paragraphs: Vec<Paragraph> = match c.get("paragraphs") {
        None | Some(PyValue::None) => Vec::new(),
        Some(v) => v
            .as_list()
            .ok_or_else(|| model_err(format!("{at}.paragraphs: a list")))?
            .iter()
            .enumerate()
            .map(|(i, p)| read_paragraph(p, &format!("{at}.paragraphs[{i}]")))
            .collect::<Result<_, _>>()?,
    };
    if paragraphs.is_empty() && !text.is_empty() {
        // `_cut_after_picture_lines` would make it a container of its parts (#624).
        if images::has_picture(&text) {
            return Err(Unsupported("pictures in a table cell"));
        }
        if cut_after_picture_lines(&Block::plain(text.clone())).is_some() {
            return Err(Unsupported("a cell cut at an empty line"));
        }
    }
    Ok(Cell {
        spans: read_cell_spans(c.get("spans"), &text, at)?,
        text,
        anchors: Anchors::read(c, at)?,
        header: truthy(c.get("header")),
        not_bold: truthy(c.get("not_bold")),
        heading: truthy(c.get("heading")),
        colspan: span("colspan")?,
        rowspan: span("rowspan")?,
        valign: opt(
            c.get("valign"),
            |v| v.as_str().map(str::to_owned),
            || model_err(format!("{at}.valign: a string")),
        )?,
        border: read_border(c.get("border"), &format!("{at}.border"))?,
        width_set: truthy(c.get("width_set")),
        padding: read_padding(c.get("padding"), &format!("{at}.padding"))?,
        background: opt(c.get("background"), PyValue::as_int, || {
            model_err(format!("{at}.background: an ARGB int"))
        })?,
        paragraphs,
        style: read_block_style(c.get("block_style"), at)?,
    })
}

/// A cell's runs. One that starts outside the text is refused: nothing cuts a cell's runs to
/// its text, and the positions map walks from a run's start (DIVERGENCES.md).
fn read_cell_spans(v: Option<&PyValue>, text: &str, at: &str) -> Result<Vec<Span>, GenerateError> {
    let spans = read_spans(v, at)?;
    let len = text.chars().count() as i64;
    if spans.iter().any(|s| !(0..=len).contains(&s.start)) {
        return Err(model_err(format!(
            "{at}.spans: a run that starts within the cell's text"
        )));
    }
    Ok(spans)
}

fn read_paragraph(p: &PyValue, at: &str) -> Result<Paragraph, GenerateError> {
    known_keys(p, &PARAGRAPH_KEYS, at)?;
    if p.get("type").and_then(PyValue::as_str) == Some("box") {
        return Err(Unsupported("boxes"));
    }
    let text = match p.get("text") {
        Some(PyValue::Str(s)) => s.clone(),
        _ => return Err(model_err(format!("{at}.text: a string"))),
    };
    if images::has_picture(&text) {
        return Err(Unsupported("pictures in a table cell"));
    }
    // `para.get("margin_above", para.get("space_above"))`: a None margin_above is kept.
    let above = if p.get("margin_above").is_some() {
        "margin_above"
    } else {
        "space_above"
    };
    Ok(Paragraph {
        spans: read_cell_spans(p.get("spans"), &text, at)?,
        anchors: Anchors::read(p, at)?,
        heading: truthy(p.get("heading")),
        style: read_block_style(p.get("block_style"), at)?,
        space_above: ems(p, above, at)?,
        space_below: ems(p, "margin_below", at)?,
        text,
    })
}

/// `_dedupe_keys` (:1571).
pub(crate) fn dedupe(keys: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    keys.into_iter()
        .filter(|k| seen.insert(k.clone()))
        .collect()
}

/// `_block_keys` (:1110) short of boxes: every anchor key a block holds, its table's included.
pub(crate) fn block_and_table_keys(b: &Block) -> Vec<String> {
    let mut keys = b.anchors.keys.clone();
    if let Some(t) = &b.table {
        keys.extend(t.anchor_keys.iter().cloned());
        for r in &t.rows {
            keys.extend(r.anchor_keys.iter().cloned());
            for c in &r.cells {
                keys.extend(c.anchors.keys.iter().cloned());
                for p in &c.paragraphs {
                    keys.extend(p.anchors.keys.iter().cloned());
                }
            }
        }
    }
    keys
}

/// `_table_feature_version` (:1953): `yj_table` 3 when a table uses rowspan, else 1.
pub(crate) fn feature_version<'a>(blocks: impl IntoIterator<Item = &'a Block>) -> i64 {
    let rowspan = blocks
        .into_iter()
        .filter_map(|b| b.table.as_deref())
        .flat_map(|t| &t.rows)
        .flat_map(|r| &r.cells)
        .any(|c| c.rowspan > 1);
    if rowspan { 3 } else { 1 }
}

/// `_row_text` (:857): a row's non-empty cells joined by a space.
pub(crate) fn row_text(row: &Row) -> String {
    row.cells
        .iter()
        .filter(|c| !c.text.is_empty())
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `_row_has_text` (:922): the row has a letter or digit. A spacer row of `&#160;`, a zero-width
/// space or `* * *` has text but no words, and is no line of a chapter title (kfxgen #827).
pub(crate) fn row_has_text(row: &Row) -> bool {
    row_text(row).chars().any(py::is_alnum)
}

/// `_source_order` (:872): row indices in the order the rows build wrote them.
pub(crate) fn source_order(rows: &[Row]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&j| rows[j].source_order.unwrap_or(j as i64));
    order
}

/// `_table_opens_with_title` (:1581): a row opens with `title`, or is the first row with words
/// and does not. A row before it with text but no letter or digit is passed over, unless it is
/// the title itself, as `* * *` can be (kfxgen #827, #830).
pub(crate) fn table_opens_with_title(t: &Table, title: &str) -> bool {
    for j in source_order(&t.rows) {
        let row = &t.rows[j];
        if super::title::opens_with_title(py::lstrip(&row_text(row)), title) {
            return true;
        }
        if row_has_text(row) {
            return false;
        }
    }
    false
}

/// `_drop_table_rows` (:879): the table without the rows at `dropped`, their ids joining
/// the table's own; None when no row with text is left.
pub(crate) fn drop_rows(block: &Block, dropped: &[usize]) -> Option<Block> {
    let t = block.table.as_deref()?;
    let mut sorted = dropped.to_vec();
    sorted.sort_unstable();
    let moved = sorted.iter().flat_map(|&j| {
        let r = &t.rows[j];
        r.anchor_keys
            .iter()
            .cloned()
            .chain(r.cells.iter().flat_map(|c| {
                c.anchors
                    .keys
                    .iter()
                    .chain(c.paragraphs.iter().flat_map(|p| &p.anchors.keys))
                    .cloned()
            }))
    });
    let anchor_keys = dedupe(t.anchor_keys.iter().cloned().chain(moved));
    let rows: Vec<Row> = (0..t.rows.len())
        .filter(|j| !dropped.contains(j))
        .map(|j| t.rows[j].clone())
        .collect();
    if rows.iter().all(|r| row_text(r).is_empty()) {
        return None;
    }
    // `_with_rows` (:863).
    let text = rows
        .iter()
        .map(row_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Some(Block {
        text,
        table: Some(Box::new(Table {
            rows,
            anchor_keys,
            ..(*t).clone()
        })),
        ..block.clone()
    })
}
