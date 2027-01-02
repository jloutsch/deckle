// SPDX-License-Identifier: GPL-3.0-only
//! A paragraph's own style, the `block_style` the converter reads from the book's CSS, and the
//! `$157` `_build_chapter_content` (`native_generator.py:5396`) makes of it: sizes against
//! the book's main text size (#241), line heights against its main line (#463), the book's
//! alignment, indent, margins, weight, direction and language (:7735), and the book's heading printing
//! as kfxgen's (#490, :7646).
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::boxes::BoxStyle;
use super::chunks::{Chunk, InCell, Marker, Mode, Node};
use super::images;
use super::inline::run_font_size;
use super::styles::{LINE_EM, Rotation, Style157, StyleArgs, Styles};
use super::table_styles::{self, CellStyle};
use super::typography::Typography;
use super::writing::{Bidi, bidi_diff};
use super::{GenerateError, Generator, model_err, py};
use crate::pyvalue::PyValue;

use GenerateError::Unsupported;

/// A KFX length as the converter writes it: (magnitude, unit symbol).
pub(crate) type Length = (String, String);

/// `block_style`: a dict of the keys below, all of them set (None when the CSS has none) on
/// a Calibre-path block.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BlockStyle {
    pub align: Option<String>,
    pub indent: Option<Length>,
    pub margin_left: Option<Length>,
    pub margin_right: Option<Length>,
    pub family: Vec<String>,
    pub line_height: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    /// In CSS px.
    pub font_size: Option<f64>,
    /// `bidi`: its direction and language (#246).
    pub bidi: Option<Bidi>,
    /// `_typography` (:7144): its keys that are not None.
    pub typography: Typography,
    /// The characters of the initial a paragraph opens on (#240).
    pub drop_cap: Option<i64>,
    /// `drop_cap_alone` (kfxgen cbdec7b, #855): a split paragraph's piece drops its initial
    /// even when nothing follows it, and is sized as its paragraph, not as its one run.
    pub drop_cap_alone: bool,
}

pub(crate) fn number(v: &PyValue) -> Option<f64> {
    match v {
        PyValue::Int(i) => Some(*i as f64),
        PyValue::Float(f) => Some(*f),
        _ => None,
    }
}

/// A block's `block_style`; None for none or `{}`, which kfxgen reads alike (`or {}`).
pub(crate) fn read_block_style(
    v: Option<&PyValue>,
    at: &str,
) -> Result<Option<Box<BlockStyle>>, GenerateError> {
    let at = format!("{at}.block_style");
    let pairs = match v {
        None | Some(PyValue::None) => return Ok(None),
        Some(PyValue::Dict(pairs)) if pairs.is_empty() => return Ok(None),
        Some(PyValue::Dict(pairs)) => pairs,
        Some(_) => return Err(model_err(format!("{at}: a dict"))),
    };
    let mut bs = BlockStyle {
        align: None,
        indent: None,
        margin_left: None,
        margin_right: None,
        family: Vec::new(),
        line_height: None,
        bold: false,
        italic: false,
        font_size: None,
        bidi: None,
        typography: Typography::default(),
        drop_cap: None,
        drop_cap_alone: false,
    };
    for (k, v) in pairs {
        let key = k
            .as_str()
            .ok_or_else(|| model_err(format!("{at}: string keys")))?;
        let err = |what: &str| model_err(format!("{at}.{key}: {what}"));
        if matches!(v, PyValue::None) {
            continue;
        }
        // `_typography` (:7144) takes any of these that is not None.
        if bs.typography.read_key(key, v, &at)? {
            continue;
        }
        match key {
            "bidi" => {
                bs.bidi = Bidi::read(Some(v), &format!("{at}.bidi"))?;
                continue;
            }
            // The others are read for their truth: a false one is none.
            _ if !v.is_truthy() => continue,
            _ => {}
        }
        match key {
            "align" => bs.align = Some(v.as_str().ok_or_else(|| err("a string"))?.to_owned()),
            "indent" | "margin_left" | "margin_right" => {
                let length =
                    read_length(v).ok_or_else(|| err("(a decimal of at most 38 digits, unit)"))?;
                match key {
                    "indent" => bs.indent = Some(length),
                    "margin_left" => bs.margin_left = Some(length),
                    _ => bs.margin_right = Some(length),
                }
            }
            "font_family" => {
                bs.family = v
                    .as_list()
                    .and_then(|l| l.iter().map(|f| f.as_str().map(str::to_owned)).collect())
                    .ok_or_else(|| err("a list of strings"))?;
            }
            "line_height" => bs.line_height = Some(number(v).ok_or_else(|| err("a number"))?),
            "font_size" => bs.font_size = Some(number(v).ok_or_else(|| err("a number"))?),
            "bold" => bs.bold = true,
            "italic" => bs.italic = true,
            "drop_cap" => bs.drop_cap = Some(v.as_int().ok_or_else(|| err("an int"))?),
            "drop_cap_alone" => bs.drop_cap_alone = true,
            _ => return Err(Unsupported("a block style")),
        }
    }
    Ok(Some(Box::new(bs)))
}

/// `(magnitude, unit)`, the magnitude a decimal kfxgen writes and deckle-kfx holds
/// (`py::checked_decimal`; `build_fragment_157` :3640).
pub(crate) fn read_length(v: &PyValue) -> Option<Length> {
    let [m, u] = v.as_list()? else {
        return None;
    };
    let m = m.as_str()?;
    py::checked_decimal(m)?;
    Some((m.to_owned(), unit_symbol(u)?.to_owned()))
}

/// A length's unit: one of KFX's own symbols, `$` and its number. Any other name would be
/// written as a symbol of the book's, and can be one it already has (DIVERGENCES.md).
pub(crate) fn unit_symbol(u: &PyValue) -> Option<&str> {
    let u = u.as_str()?;
    let digits = u.strip_prefix('$')?;
    (digits.bytes().all(|b| b.is_ascii_digit()) && digits.parse::<u32>().is_ok()).then_some(u)
}

/// Characters by size or line height: a Python `Counter`, its counts summed in an i128 where
/// Python's ints have no bound.
#[derive(Default)]
struct Counts {
    list: Vec<(f64, i128)>,
    /// Where in `list` a value stands. Never iterated.
    at: HashMap<u64, usize>,
}

impl Counts {
    fn add(&mut self, value: f64, n: i128) {
        // As `==` has it: a zero of either sign is one value, a NaN none.
        if value.is_nan() {
            return self.list.push((value, n));
        }
        match self.at.entry((value + 0.0).to_bits()) {
            Entry::Occupied(at) => self.list[*at.get()].1 += n,
            Entry::Vacant(at) => {
                at.insert(self.list.len());
                self.list.push((value, n));
            }
        }
    }
}

/// `_most` (:7163): the value most characters have, the smallest of a tie.
fn most(counts: &Counts) -> Option<f64> {
    let mut sorted = counts.list.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, i128)> = None;
    for (v, n) in sorted {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((v, n));
        }
    }
    best.map(|(v, _)| v)
}

/// `_chars_by_px` (:7147): a text entry's characters at their run's size, else at its CSS
/// size (#375 review). A count goes below 0 where sized runs overlap, as in Python.
fn chars_by_px(chunk: &Chunk) -> Counts {
    let mut counts = Counts::default();
    let Some(px) = chunk.style.as_ref().and_then(|b| b.font_size) else {
        return counts;
    };
    if px == 0.0 || chunk.marker.is_some() || chunk.rule.is_some() || chunk.picture.is_some() {
        return counts;
    }
    let mut in_runs = 0;
    for sp in &chunk.spans {
        if let Some(run_px) = run_font_size(&sp.flags).filter(|&p| p != 0.0) {
            counts.add(run_px, sp.len.into());
            in_runs += i128::from(sp.len);
        }
    }
    counts.add(px, py::len(&chunk.text) as i128 - in_runs);
    counts
}

/// The book's main text size and line height (:7171, :7183): what most of its text has.
pub(crate) struct Sizes {
    main_px: Option<f64>,
    main_line: Option<f64>,
}

impl Sizes {
    pub(crate) fn of(chunks: &[Chunk]) -> Self {
        let (mut px, mut lines) = (Counts::default(), Counts::default());
        for chunk in chunks {
            for (size, n) in chars_by_px(chunk).list {
                px.add(size, n);
            }
            let factor = chunk.style.as_ref().and_then(|bs| bs.line_height);
            if let Some(f) = factor.filter(|&f| f != 0.0)
                && chunk.marker.is_none()
                && chunk.rule.is_none()
                && chunk.picture.is_none()
            {
                lines.add(f, py::len(&chunk.text) as i128);
            }
        }
        Sizes {
            main_px: most(&px),
            main_line: most(&lines),
        }
    }

    /// The book's main text size, in CSS px.
    pub(crate) fn main_px(&self) -> Option<f64> {
        self.main_px
    }

    /// `main_px or 16.0` (:7666).
    pub(crate) fn main_px_or_16(&self) -> f64 {
        self.main_px.filter(|&p| p != 0.0).unwrap_or(16.0)
    }

    /// `_rem` (:7195): a CSS px size against the main text size, never 0 for a size above
    /// 0: a 32px heading in a 1e6px book rounded to 0 and was divided by (kfxgen b4a3c25,
    /// #870). 0.0001 is the smallest size 4 places write.
    pub(crate) fn rem(&self, px: Option<f64>) -> f64 {
        match (px, self.main_px) {
            (Some(px), Some(main)) if px != 0.0 && main != 0.0 => match py::round(px / main, 4) {
                0.0 => 0.0001,
                r => r,
            },
            _ => 1.0,
        }
    }

    /// `_line_ratio` (:7188): Previewer writes none below 0.6.
    fn line_ratio(&self, bs: Option<&BlockStyle>) -> f64 {
        let factor = bs.and_then(|b| b.line_height).filter(|&f| f != 0.0);
        match (factor, self.main_line.filter(|&m| m != 0.0)) {
            (Some(f), Some(main)) => py::format_g((f / main).max(0.6), 6).parse().unwrap_or(1.0),
            _ => 1.0,
        }
    }

    /// `_block_font_size` (:7201): a page kfxgen sizes keeps its size; any other block takes
    /// the size of a span holding all its text, else its CSS size (#375 review). A piece
    /// marked `drop_cap_alone` takes its CSS size: a lone drop cap is sized to its lines
    /// (kfxgen cbdec7b).
    pub(crate) fn block_font_size(&self, chapter_fs: f64, chunk: &Chunk) -> f64 {
        if chapter_fs != 1.0 {
            return chapter_fs;
        }
        // `+counts`: the sizes some characters have.
        let sizes: Vec<f64> = chars_by_px(chunk)
            .list
            .into_iter()
            .filter(|&(_, n)| n > 0)
            .map(|(px, _)| px)
            .collect();
        let alone = chunk.style.as_ref().is_some_and(|b| b.drop_cap_alone);
        match sizes[..] {
            [px] if !alone => self.rem(Some(px)),
            _ => self.rem(chunk.style.as_ref().and_then(|b| b.font_size)),
        }
    }
}

/// A text entry's `$157` (:7735): its block's style, or its cell's (#261).
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_entry_style(
    g: &mut Generator,
    styles: &mut Styles,
    sizes: &Sizes,
    chunk: &Chunk,
    chapter_fs: f64,
    open_sizes: &[Option<f64>],
    around: Option<&Bidi>,
    drop_cap: Option<(i64, i64)>,
) -> String {
    let bs = chunk.style.as_deref();
    let mut attrs = Style157::body(sizes.block_font_size(chapter_fs, chunk));
    // At the main size in a cell that isn't: 1, or it takes the cell's (#681).
    let cell_fs = open_sizes.iter().rev().flatten().find(|&&f| f != 0.0);
    if cell_fs.is_some_and(|&f| f != 1.0) && attrs.font_size == 1.0 {
        attrs.explicit_size = Some(true);
    }
    attrs.line_height = sizes.line_ratio(bs);
    if let Some(bs) = bs {
        attrs.align = bs.align.clone();
        attrs.text_indent = bs.indent.clone();
        attrs.margin_left = bs.margin_left.clone();
        attrs.margin_right = bs.margin_right.clone();
        attrs.typography = bs.typography.clone();
    }
    attrs.drop_cap = drop_cap;
    attrs.space_above = chunk.space_above;
    attrs.space_below = chunk.space_below.filter(|&b| b != 0.0);
    attrs.clear = chunk.clear; // (#381)
    let (mut blk_bold, blk_italic) = bs.map_or((false, false), |b| (b.bold, b.italic));
    if matches!(chunk.in_cell, Some(InCell::Paragraph { header_bold: true })) {
        // A paragraph in a header cell is bold, as its own text is (#261).
        blk_bold = true;
    }
    attrs.font_family = g
        .fonts
        .family(bs.map_or(&[], |b| &b.family), blk_bold, blk_italic);
    attrs.bold = blk_bold;
    attrs.italic = blk_italic;
    let bidi = bidi_diff(bs.and_then(|b| b.bidi.as_ref()), around);
    match &chunk.in_cell {
        Some(InCell::Text(cell)) => {
            let cell = CellStyle::of(&g.fonts, cell, bs, attrs.font_size);
            styles.allocate_in(g, "_td", StyleArgs::Cell(cell), &bidi)
        }
        _ => styles.allocate_in(g, "", attrs, &bidi),
    }
}

/// kfxgen's heading's arguments (:6984).
pub(crate) fn heading_attrs(chapter_fs: f64, first_chapter: bool) -> Style157 {
    Style157 {
        font_size: py::round((chapter_fs * 1.2).max(1.0), 4),
        bold: true,
        margin_top: (!first_chapter).then_some(2.0),
        is_heading: true,
        ..Style157::default()
    }
}

/// kfxgen's heading's `$157` (:7646). Printing the book's heading, its weight, size,
/// alignment and side margins, as Kindle Previewer prints it, over kfxgen's spacing (#490);
/// the space below and above it in px (#653, #665). None: the chapter's heading style.
pub(crate) fn heading_style(
    g: &mut Generator,
    styles: &mut Styles,
    sizes: &Sizes,
    chunk: &Chunk,
    attrs: &Style157,
    around: Option<&Bidi>,
) -> Result<Option<String>, GenerateError> {
    let book = chunk.heading.book_style.as_ref();
    let own = match book {
        Some(b) => b.bidi.as_ref(),
        None => chunk.heading.page_bidi.as_ref(),
    };
    let bidi = bidi_diff(own, around);
    let mut attrs = attrs.clone();
    if let Some(book) = book {
        attrs.bold = book.bold;
        attrs.font_size = sizes.rem(book.font_size);
        attrs.align = book.align.clone();
        attrs.margin_left = book.margin_left.clone();
        attrs.margin_right = book.margin_right.clone();
        // None set: none written, not kfxgen's justified body default.
        attrs.no_align = book.align.is_none();
        attrs.italic = book.italic;
    }
    // Its small caps, transform, spacing and colour (#239), whichever style follows (:7788).
    attrs.typography = chunk.heading.typography.clone();
    let size_px = attrs.font_size * sizes.main_px_or_16();
    // kfxgen divides by it (:7813, :7819): a heading of no size raises there.
    let over_size = |px: f64| match size_px {
        0.0 => Err(model_err("a heading's font size: not 0".to_owned())),
        _ => Ok(px / size_px),
    };
    if let Some(below) = chunk.heading.space_below_px.filter(|&b| b != 0.0) {
        attrs.space_below = Some(over_size(below)?);
    }
    if book.is_some() {
        if let Some(above) = chunk.heading.space_above_px {
            attrs.space_above = Some(over_size(above)?);
            attrs.margin_top = None;
        }
    } else if attrs.space_below.is_none()
        && bidi.is_empty()
        && attrs.typography == Typography::default()
    {
        return Ok(None);
    }
    Ok(Some(styles.allocate_in(g, "_h", attrs, &bidi)))
}

/// What `_print_book_heading` (:1477) and the chapter's page put on kfxgen's heading.
#[derive(Clone, Default)]
pub(crate) struct HeadingStyle {
    /// The book's heading's style, when it prints as kfxgen's (#490); never `{}`.
    pub book_style: Option<Box<BlockStyle>>,
    /// The book's heading's small caps, transform, spacing and colour (#239): only
    /// `_print_book_heading` sets them (:1493), so a title split over blocks has none.
    pub typography: Typography,
    pub space_above_px: Option<f64>,
    pub space_below_px: Option<f64>,
    /// The page's direction and language, from its first block that has them (#714).
    pub page_bidi: Option<Bidi>,
}

/// `_keep_space_above` and `_keep_space_below` (:1502, :1514): the book's heading's space,
/// in px.
pub(crate) fn keep_space(
    heading: &mut HeadingStyle,
    style: Option<&BlockStyle>,
    margin_above: Option<Option<f64>>,
    margin_below: f64,
) {
    let px = style
        .and_then(|b| b.font_size)
        .filter(|&p| p != 0.0)
        .unwrap_or(16.0);
    if margin_below != 0.0 {
        heading.space_below_px = Some(margin_below * px);
    }
    // 0 too: the book set none, and Previewer writes none (QA on #686).
    if let Some(above) = margin_above {
        heading.space_above_px = Some(above.unwrap_or(0.0) * px);
    }
}

/// The containers open around the entry being written (:7376): each one's size when it is a
/// cell (#681), and its direction and language (#246).
#[derive(Default)]
pub(crate) struct Containers {
    pub sizes: Vec<Option<f64>>,
    bidis: Vec<Option<Bidi>>,
    /// The chapter is vertical-rl text, and the mode each open container opens in it
    /// (a8b9683).
    vertical: bool,
    modes: Vec<Option<Mode>>,
}

impl Containers {
    pub(crate) fn new(vertical: bool) -> Self {
        Containers {
            vertical,
            ..Containers::default()
        }
    }

    /// The direction and language of the container around, None outside one.
    pub(crate) fn around(&self) -> Option<&Bidi> {
        self.bidis.last()?.as_ref()
    }

    /// A container's `open` or `close` (:7398): (the entry's style, its own `$157`, a row's,
    /// group's or box's).
    pub(crate) fn marker_styles(
        &mut self,
        g: &mut Generator,
        styles: &mut Styles,
        sizes: &Sizes,
        chunk: &Chunk,
        marker: &Marker,
        chapter_fs: f64,
    ) -> Result<(Option<String>, Option<String>), GenerateError> {
        let node = match marker {
            Marker::Open(node) => node,
            Marker::Close => {
                self.sizes.pop();
                self.bidis.pop();
                styles.fills.pop();
                self.modes.pop();
                styles.rotation = Rotation::of(self.vertical, &self.modes);
                return Ok((None, None));
            }
        };
        // In a horizontal block, and on it, margins stay where the book puts them (0bc705d
        // :7546).
        self.modes.push(node.opens_mode());
        styles.rotation = Rotation::of(self.vertical, &self.modes);
        // A box's or cell's fill (#383, :7422).
        styles.fills.push(match node {
            Node::Box(b) => b.spec.background,
            Node::Cell(cell) => cell.background,
            _ => None,
        });
        let own = match node {
            Node::Table(t) => t.bidi.clone(),
            Node::Cell(_) => chunk.style.as_ref().and_then(|b| b.bidi.clone()),
            Node::Box(b) => b.spec.bidi.clone(),
            Node::Group(_, _, bidi) | Node::Row(_, bidi) => bidi.clone(),
            Node::Link(_) => None,
        };
        let around = self.around().cloned();
        let bidi = bidi_diff(own.as_ref(), around.as_ref());
        self.bidis.push(own.or(around));
        let cell_size =
            matches!(node, Node::Cell(_)).then(|| sizes.block_font_size(chapter_fs, chunk));
        self.sizes.push(cell_size);
        Ok(match node {
            // In vertical text or a horizontal block of it: no style, or only the block's
            // alignment and its paragraph's indent (#247, a1ba662).
            Node::Link(open) if open.plain => {
                // `build_picture_box_style_157`'s clear (QA's Q761 E62), not ported.
                if open.clear.is_some() {
                    return Err(Unsupported("clearing floats in vertical text"));
                }
                let align = open.align.as_deref().and_then(table_styles::align_symbol);
                let name = (align.is_some() || open.indent.is_some()).then(|| {
                    let args = StyleArgs::PictureBox(align, open.indent.clone());
                    styles.allocate(g, "_pbox", args)
                });
                (None, name)
            }
            // A linked picture's container: its block's alignment, first-line indent and side
            // margins, as Previewer writes it (#769, PBI B07, PBK K04, K05, K08, PBL;
            // f605dd6); centred when they weren't read.
            Node::Link(open) => {
                let mut style = Style157 {
                    align: Some("center".to_owned()),
                    ..Style157::body(chapter_fs)
                };
                if let Some(place) = &open.place {
                    style.align = place.align.clone();
                    style.no_align = place.align.as_deref().is_none_or(str::is_empty);
                    style.text_indent = place.indent.clone();
                    // The line above it main writes, kept with an indent too: Previewer's
                    // spacing here isn't matched (none in pg1260).
                    style.space_above = Some(LINE_EM);
                    let scale = images::place_scale(place.font_px, sizes.main_px());
                    let sides = images::sides(
                        &place.boxes,
                        scale,
                        (place.left.as_ref(), place.right.as_ref()),
                        None,
                        [None, None],
                    );
                    for (margin, pct) in [&mut style.margin_left, &mut style.margin_right]
                        .into_iter()
                        .zip(sides)
                    {
                        let pct = images::up(pct)?;
                        if pct > 0.0 {
                            *margin = Some((py::format_g(pct, 6), "$314".to_owned()));
                        }
                    }
                }
                style.clear = open.clear; // (#381)
                (None, Some(styles.allocate(g, "", style)))
            }
            Node::Box(b) => {
                let style = BoxStyle::of(b, sizes.rem(b.spec.font_px))?;
                // A vertical block's own margins are laid out in the horizontal block around
                // it, unturned (PSB R06, a8b9683).
                let inside = styles.rotation;
                if b.spec.vertical {
                    styles.rotation =
                        Rotation::of(self.vertical, &self.modes[..self.modes.len() - 1]);
                }
                let name = styles.allocate_in(g, "_box", StyleArgs::Box(style), &bidi);
                styles.rotation = inside;
                (None, Some(name))
            }
            _ => table_styles::marker_styles(
                g,
                styles,
                marker,
                chunk.style.as_deref(),
                cell_size.unwrap_or(chapter_fs),
                &bidi,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style_with(alone: PyValue) -> BlockStyle {
        let pairs = vec![
            (PyValue::Str("drop_cap".into()), PyValue::Int(1)),
            (PyValue::Str("drop_cap_alone".into()), alone),
        ];
        match read_block_style(Some(&PyValue::Dict(pairs)), "b") {
            Ok(Some(bs)) => *bs,
            other => panic!("{other:?}"),
        }
    }

    /// `style.get("drop_cap_alone")` is read for its truth, as kfxgen's `_drop_cap` and
    /// `_block_font_size` read it.
    #[test]
    fn drop_cap_alone_is_read_for_its_truth() {
        for v in [
            PyValue::Bool(true),
            PyValue::Int(2),
            PyValue::Str("y".into()),
        ] {
            assert!(style_with(v.clone()).drop_cap_alone, "{v:?}");
        }
        for v in [
            PyValue::Bool(false),
            PyValue::Int(0),
            PyValue::Str(String::new()),
            PyValue::None,
        ] {
            assert!(!style_with(v.clone()).drop_cap_alone, "{v:?}");
        }
    }
}
