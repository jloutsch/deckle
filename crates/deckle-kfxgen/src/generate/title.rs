// SPDX-License-Identifier: GPL-3.0-only
//! Whether and how a chapter's title is already in its text: kfxgen's heading takes the title's
//! place, so the text and blocks are cut of it (`_normalize_title` :827 and its callers).
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::boxes::{Line, box_title_lines, drop_box_lines, drop_edge_rules, unboxed};
use super::chapters::Block;
use super::images::IMG_TOKEN;
use super::inline::Flag;
use super::{py, tables};

/// `_MAX_SPLIT_TITLE_BLOCKS` (:824).
pub(crate) const MAX_SPLIT_TITLE_BLOCKS: usize = 3;

/// `_normalize_title` (:827).
fn normalize_title(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|&c| py::is_alnum(c))
        .collect()
}

/// `_opens_with_title` (:1356).
pub(crate) fn opens_with_title(text: &str, title: &str) -> bool {
    let n = py::len(title);
    if py::take(text, n).to_lowercase() != title.to_lowercase() {
        return false;
    }
    let rest = py::skip(text, n);
    let (Some(last), Some(next)) = (title.chars().last(), rest.chars().next()) else {
        return true;
    };
    if py::is_east_asian_wide(last) || py::is_east_asian_wide(next) {
        return true;
    }
    if py::is_alpha(next) && py::is_alnum(last) {
        return false;
    }
    if py::is_digit(next) && py::is_digit(last) {
        return false;
    }
    let after = rest.chars().nth(1);
    !(py::is_alpha(last) && matches!(next, '\'' | '\u{2019}') && after.is_some_and(py::is_alpha))
}

/// `_label_blocks` (:1269): how many of the first blocks `title` spells out, or 0; a table,
/// a rule or a box among them says 0. With no equations (`label_texts`).
pub(crate) fn label_blocks(blocks: &[&Block], title: &str) -> usize {
    let want = py::without_spaces(title);
    let target = normalize_title(title);
    let mut joined = String::new();
    let blocks = drop_edge_rules(blocks);
    for (i, block) in blocks.iter().take(MAX_SPLIT_TITLE_BLOCKS).enumerate() {
        if !block.is_paragraph() {
            return 0;
        }
        joined.push_str(&block.text);
        if (!target.is_empty() && normalize_title(&joined) == target)
            || py::without_spaces(&joined) == want
        {
            return i + 1;
        }
    }
    0
}

/// The first of `blocks`, through the boxes it opens.
fn first_through_boxes(blocks: &[Block]) -> Option<&Block> {
    let mut first = blocks.first();
    while let Some(bx) = first.and_then(|b| b.boxed.as_deref()) {
        first = bx.blocks.first();
    }
    first
}

/// The first of `blocks` after any rule at their start, through the boxes it opens.
fn first_unboxed(blocks: &[Block]) -> Option<&Block> {
    first_through_boxes(drop_edge_rules(blocks))
}

/// `_opening_table` (:1293): the table block `blocks` open with, through the boxes they open
/// with.
fn opening_table(blocks: &[Block]) -> Option<&Block> {
    first_through_boxes(blocks).filter(|b| b.table.is_some())
}

/// `_in_written_order` (:1302): `block` with every row of its tables read in the order the rows
/// are written, not their source order (kfxgen #832). Rows are stored in written order.
fn in_written_order(block: &Block) -> Block {
    let mut out = block.clone();
    mark_written(&mut out);
    out
}

fn mark_written(block: &mut Block) {
    if let Some(t) = block.table.as_deref_mut() {
        for (i, row) in t.rows.iter_mut().enumerate() {
            row.source_order = Some(i as i64);
        }
    } else if let Some(bx) = block.boxed.as_deref_mut() {
        bx.blocks.iter_mut().for_each(mark_written);
    }
}

/// `_title_runs_in` (:1169): a box's first paragraph counts too (#654).
pub(crate) fn title_runs_in(blocks: &[Block], title: &str) -> bool {
    let Some(first) = first_unboxed(blocks) else {
        return false;
    };
    if first.heading || !first.is_paragraph() {
        return false;
    }
    let text = py::lstrip(&first.text);
    opens_with_title(text, title) && py::skip(text, py::len(title)).chars().any(py::is_alnum)
}

/// `_consume_split_title` (:837).
fn consume_split_title(texts: &[&str], title: &str) -> usize {
    let target = normalize_title(title);
    if target.is_empty() {
        return 0;
    }
    let mut acc = String::new();
    for (i, text) in texts.iter().take(MAX_SPLIT_TITLE_BLOCKS).enumerate() {
        acc.push_str(&normalize_title(text));
        if acc == target {
            return i + 1;
        }
        if !target.starts_with(&acc) {
            return 0;
        }
    }
    0
}

/// The blocks left after a title cut, and the ids of those it dropped.
pub(crate) type Eaten = (Vec<Block>, Vec<String>);

/// `_eat_split_title` (:1524): the blocks less the leading ones that make up `title`, and
/// their ids; None when they don't. A table counts one block per row with text, and one
/// partly eaten keeps its other rows (#64, #219); a box one per line it opens with, through
/// a box it opens with, never into a table (#238, #310).
pub(crate) fn eat_split_title(blocks: &[Block], title: &str) -> Option<Eaten> {
    // (block, the line in it: a row of a table, a box's line, the text)
    let mut entries: Vec<(usize, Line, String)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        if entries.len() >= MAX_SPLIT_TITLE_BLOCKS {
            break;
        }
        if let Some(bx) = &b.boxed {
            let (lines, whole) = box_title_lines(bx, &[]);
            entries.extend(
                lines
                    .into_iter()
                    .map(|(path, row, text)| (i, Line::Boxed(path, row), text)),
            );
            if !whole {
                break;
            }
            continue;
        }
        match &b.table {
            Some(t) => entries.extend(
                tables::source_order(&t.rows)
                    .into_iter()
                    .filter(|&j| tables::row_has_text(&t.rows[j]))
                    .map(|j| (i, Line::Row(j), tables::row_text(&t.rows[j]))),
            ),
            None => entries.push((i, Line::Whole, b.text.clone())),
        }
    }
    let texts: Vec<&str> = entries.iter().map(|e| e.2.as_str()).collect();
    let eaten = consume_split_title(&texts, title);
    if eaten == 0 {
        return None;
    }
    let (last, line, _) = &entries[eaten - 1];
    let last = *last;
    let mut carried: Vec<String> = blocks[..last]
        .iter()
        .flat_map(|b| b.anchors.keys.iter().cloned())
        .collect();
    let rest = |kept: Option<Block>| {
        let mut rest: Vec<Block> = kept.into_iter().collect();
        rest.extend_from_slice(&blocks[last + 1..]);
        rest
    };
    match line {
        Line::Boxed(path, row) => {
            let (kept, more) = drop_box_lines(&blocks[last], path, *row);
            carried.extend(more);
            return Some((rest(kept), carried));
        }
        Line::Row(row) => {
            let t = blocks[last].table.as_deref()?;
            let order = tables::source_order(&t.rows);
            let upto = order.iter().position(|j| j == row).unwrap_or(0);
            if let Some(kept) = tables::drop_rows(&blocks[last], &order[..=upto]) {
                return Some((rest(Some(kept)), carried));
            }
        }
        Line::Whole => {}
    }
    carried.extend(blocks[last].anchors.keys.iter().cloned());
    Some((rest(None), carried))
}

/// `_title_in_table` (:1273): the chapter opens with a table, or a box opening with one,
/// whose first rows print its title, in one row or spelled over rows. The table prints as
/// written, and kfxgen prints no heading (#470). Rows are read in source order, as the title
/// cut reads them, and again in the order they are written: a `<thead>` last or a `<tfoot>`
/// first in the source still prints the title it opens with (#832).
pub(crate) fn title_in_table(blocks: &[Block], title: &str) -> bool {
    let blocks = drop_edge_rules(blocks);
    if opening_table(blocks).is_none() {
        return false;
    }
    let opens = |seen: &[Block]| {
        opening_table(seen)
            .and_then(|b| b.table.as_deref())
            .is_some_and(|t| tables::table_opens_with_title(t, title))
            || eat_split_title(seen, title).is_some()
    };
    opens(blocks) || opens(&blocks.iter().map(in_written_order).collect::<Vec<_>>())
}

/// `_all_bold` (kfxgen 7f1a1dc): all of the block's words are bold, by its own style or by one
/// bold run from its first to its last non-space character.
fn all_bold(block: &Block) -> bool {
    if block.style.as_ref().is_some_and(|s| s.bold) {
        return true;
    }
    let words = py::len(py::strip(&block.text)) as i64;
    let lead = (py::len(&block.text) - py::len(py::lstrip(&block.text))) as i64;
    block.spans.iter().any(|s| {
        s.flags.contains(&Flag::Bold) && s.start <= lead && s.start + s.len >= lead + words
    })
}

/// `collections.Counter`'s `max(counter, key=counter.get)`: the key of the most characters,
/// the first inserted on a tie. A key is inserted when first met, even for 0 characters.
fn most<K: Copy>(counts: &[(K, usize)]) -> Option<K> {
    let mut best: Option<(K, usize)> = None;
    for &(k, n) in counts {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((k, n));
        }
    }
    best.map(|(k, _)| k)
}

/// Characters by paragraph size, a `collections.Counter` of `font_size`s in the order first
/// met. Looked up by hash, as Python's is, so a chapter of many sizes costs one step each.
#[derive(Default)]
struct Sizes {
    list: Vec<(Option<f64>, usize)>,
    /// Where in `list` a size stands. Never iterated.
    at: HashMap<Option<u64>, usize>,
}

impl Sizes {
    fn add(&mut self, size: Option<f64>, n: usize) {
        // As `==` has it: a zero of either sign is one size, a NaN none.
        if size.is_some_and(f64::is_nan) {
            self.list.push((size, n));
            return;
        }
        match self.at.entry(size.map(|v| (v + 0.0).to_bits())) {
            Entry::Occupied(at) => self.list[*at.get()].1 += n,
            Entry::Vacant(at) => {
                at.insert(self.list.len());
                self.list.push((size, n));
            }
        }
    }
}

/// `_set_as_title` (kfxgen 7f1a1dc, #856): the section's first block is a paragraph set as its
/// title, bold where most of the section's other text is not, or (with `by_size`) at least 5%
/// larger than most of it. A picture, a box or a table first is not one, nor a block with no
/// other text to compare it with. The other text is the paragraphs, a box's included, not a
/// table's.
fn set_as_title(blocks: &[Block], by_size: bool) -> bool {
    let Some(first) = blocks.first() else {
        return false;
    };
    // A box or a table has no style and no runs of its own in kfxgen's model, so it is never
    // set as a title.
    if !first.is_paragraph() || py::strip(&IMG_TOKEN.replace_all(&first.text, "")).is_empty() {
        return false;
    }
    let mut sizes = Sizes::default();
    // Bold and not, in the order first met.
    let mut bold: Vec<(bool, usize)> = Vec::with_capacity(2);
    for b in unboxed(&blocks[1..])
        .into_iter()
        .filter(|b| b.is_paragraph())
    {
        let n = py::len(py::strip(&IMG_TOKEN.replace_all(&b.text, "")));
        sizes.add(b.style.as_ref().and_then(|s| s.font_size), n);
        let b = all_bold(b);
        match bold.iter_mut().find(|(k, _)| *k == b) {
            Some((_, m)) => *m += n,
            None => bold.push((b, n)),
        }
    }
    if sizes.list.iter().map(|&(_, n)| n).sum::<usize>() == 0 {
        return false;
    }
    let main = most(&sizes.list).flatten();
    let size = first.style.as_ref().and_then(|s| s.font_size);
    // 5% at least, rounded as the resolver rounds sizes, so exactly 5% counts.
    if by_size
        && let (Some(size), Some(main)) = (size, main)
        && size != 0.0
        && main != 0.0
        && size >= py::round(main * 1.05, 3)
    {
        return true;
    }
    all_bold(first) && !most(&bold).unwrap_or(false)
}

/// `_heading_near_start` (:1204): the book prints its own heading among the first blocks,
/// a box's or a table cell's included (#492, #654, #660). A heading opening the first box
/// counts only when it is not `title` (#646, #749). So does a first paragraph set as a title
/// (kfxgen 7f1a1dc, #856), weighed by size only when `by_size`, on a page kfxgen does not size
/// itself.
pub(crate) fn heading_near_start(blocks: &[Block], title: &str, by_size: bool) -> bool {
    let blocks = drop_edge_rules(blocks);
    if set_as_title(blocks, by_size) {
        return true;
    }
    blocks
        .iter()
        .take(MAX_SPLIT_TITLE_BLOCKS)
        .enumerate()
        .any(|(i, b)| {
            if b.heading {
                return true;
            }
            if let Some(bx) = &b.boxed {
                let kids = unboxed(&bx.blocks);
                if i == 0
                    && kids.first().is_some_and(|k| k.heading)
                    && label_blocks(&kids[..1], title) == 0
                {
                    return true;
                }
                let skip = if i == 0 { 1 } else { 0 };
                if kids.iter().skip(skip).any(|k| k.heading) {
                    return true;
                }
            }
            b.table.as_deref().is_some_and(|t| {
                t.rows
                    .iter()
                    .flat_map(|r| &r.cells)
                    .any(|c| c.heading || c.paragraphs.iter().any(|p| p.heading))
            })
        })
}

/// kfxgen's `tests/unit/test_title_in_table.py` cases (#827, #830, #832): `title_in_table` on
/// blocks built as the model's `_table_block` and `_box_block` make them. Each expectation was
/// checked against kfxgen at 182f4df. Then `tests/unit/test_heading_near_start.py`'s cases of
/// a first paragraph set as a title (#856), checked against kfxgen at 7f1a1dc.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::boxes::{BoxBlock, BoxSpec};
    use crate::generate::tables::{Cell, Row, Table};

    const NBSP: &str = "\u{a0}";

    fn cell(text: &str) -> Cell {
        Cell {
            text: text.to_string(),
            spans: Vec::new(),
            anchors: Default::default(),
            header: false,
            not_bold: false,
            heading: false,
            colspan: 1,
            rowspan: 1,
            valign: None,
            border: None,
            width_set: false,
            padding: None,
            background: None,
            paragraphs: Vec::new(),
            style: None,
        }
    }

    /// A row of `texts` in `group`, `order` in the source.
    fn row(texts: &[&str], group: &'static str, order: i64) -> Row {
        Row {
            group,
            border: None,
            group_border: None,
            bidi: None,
            group_bidi: None,
            anchor_keys: Vec::new(),
            cells: texts.iter().map(|t| cell(t)).collect(),
            source_order: Some(order),
        }
    }

    fn table_of(rows: Vec<Row>) -> Block {
        let mut block = Block::plain(String::new());
        block.table = Some(Box::new(Table {
            rows,
            anchor_keys: Vec::new(),
            border: None,
            collapse: false,
            spacing: [None, None],
            column_widths: None,
            width: None,
            bidi: None,
            horizontal: false,
        }));
        block
    }

    /// Body rows, one per line, in source order.
    fn table(lines: &[&[&str]]) -> Block {
        table_of(
            lines
                .iter()
                .enumerate()
                .map(|(i, l)| row(l, "body", i as i64))
                .collect(),
        )
    }

    fn boxed(blocks: Vec<Block>) -> Block {
        let mut block = Block::plain(String::new());
        block.boxed = Some(Box::new(BoxBlock {
            spec: BoxSpec::default(),
            blocks,
            opened: false,
        }));
        block
    }

    /// `lines` after `n` spacer rows.
    fn after(n: usize, lines: &[&[&str]]) -> Vec<Vec<String>> {
        let spacer = vec![NBSP.to_string()];
        let mut out = vec![spacer; n];
        out.extend(
            lines
                .iter()
                .map(|l| l.iter().map(|t| t.to_string()).collect()),
        );
        out
    }

    fn table_after(n: usize, lines: &[&[&str]]) -> Block {
        let lines = after(n, lines);
        let refs: Vec<Vec<&str>> = lines
            .iter()
            .map(|l| l.iter().map(String::as_str).collect())
            .collect();
        let refs: Vec<&[&str]> = refs.iter().map(Vec::as_slice).collect();
        table(&refs)
    }

    #[test]
    fn spacer_rows_of_a_no_break_space_do_not_hide_the_title() {
        for n in [1, 2, 3, 5] {
            let row_alone = [table_after(n, &[&["Chapter Four"]])];
            assert!(title_in_table(&row_alone, "Chapter Four"), "row, {n}");
            let split = [table_after(n, &[&["Chapter"], &["Eight"]])];
            assert!(title_in_table(&split, "Chapter Eight"), "split rows, {n}");
            let in_a_box = [boxed(vec![
                table_after(n, &[&["Chapter Ten"]]),
                Block::plain("Text.".into()),
            ])];
            assert!(title_in_table(&in_a_box, "Chapter Ten"), "boxed, {n}");
            let and_more = [table_after(n, &[&["Chapter Four", "S4 page twelve"]])];
            assert!(
                title_in_table(&and_more, "Chapter Four"),
                "row and more, {n}"
            );
            let boxed_split = [boxed(vec![table_after(
                n,
                &[&["The"], &["Harbour"], &["A quiet morning."]],
            )])];
            assert!(
                title_in_table(&boxed_split, "The Harbour"),
                "boxed split, {n}"
            );
        }
    }

    #[test]
    fn rows_with_no_letter_or_digit_do_not_hide_the_title() {
        for spacer in ["\u{200b}", "\u{feff}", "\u{a0}\u{200b}", "* * *"] {
            for (n, title_row) in [(3, &["Chapter Four"][..]), (1, &["Chapter Four", "S4"][..])] {
                let mut lines: Vec<Vec<&str>> = vec![vec![spacer]; n];
                lines.push(title_row.to_vec());
                let refs: Vec<&[&str]> = lines.iter().map(Vec::as_slice).collect();
                assert!(
                    title_in_table(&[table(&refs)], "Chapter Four"),
                    "{spacer:?}, {n}"
                );
            }
        }
    }

    #[test]
    fn a_title_row_with_a_blank_first_cell_is_read_whole() {
        for n in [0, 1, 3] {
            let blocks = [table_after(n, &[&[NBSP, "Chapter Four"]])];
            assert!(title_in_table(&blocks, "Chapter Four"), "{n}");
        }
    }

    #[test]
    fn a_row_of_only_digits_is_a_line_of_the_title() {
        let blocks = [table(&[&[NBSP], &["Chapter"], &["4"]])];
        assert!(title_in_table(&blocks, "Chapter 4"));
        let blocks = [table(&[&["1914"], &["Dawn"]])];
        assert!(title_in_table(&blocks, "1914 Dawn"));
    }

    #[test]
    fn a_title_with_no_letter_or_digit_prints_once_from_its_table() {
        for (title, lines) in [
            ("* * *", vec![vec!["* * *"]]),
            ("* * *", vec![vec![NBSP], vec!["* * *"]]),
            ("\u{2014}", vec![vec!["\u{2014}"]]),
            ("\u{a7}", vec![vec!["\u{a7}"]]),
        ] {
            let refs: Vec<&[&str]> = lines.iter().map(Vec::as_slice).collect();
            assert!(title_in_table(&[table(&refs)], title), "{title:?}");
        }
    }

    #[test]
    fn a_table_of_spacers_under_an_empty_title_is_kept() {
        assert!(title_in_table(&[table(&[&[NBSP], &[NBSP]])], ""));
    }

    #[test]
    fn the_title_row_is_the_first_row_with_words() {
        let worded_first = [table(&[&["Name", "Age"], &["Chapter Four"]])];
        assert!(!title_in_table(&worded_first, "Chapter Four"));
        let spacers_only = [table(&[&[NBSP], &[NBSP]])];
        assert!(!title_in_table(&spacers_only, "Chapter Four"));
        let blank_first = [table(&[&[NBSP, "Chapter Four", "S4 page twelve"]])];
        assert!(title_in_table(&blank_first, "Chapter Four"));
    }

    #[test]
    fn other_openings_are_unchanged() {
        assert!(!title_in_table(
            &[table(&[&["Name", "Age"]])],
            "The Harbour"
        ));
        let paragraph_first = [Block::plain("The Harbour".into()), table(&[&["a", "b"]])];
        assert!(!title_in_table(&paragraph_first, "The Harbour"));
    }

    /// The tables of kfxgen's `test_the_title_is_read_in_the_order_the_table_is_written`, as
    /// the rows build writes them (head, body, foot) with the source order they had.
    #[test]
    fn the_title_is_read_in_the_order_the_table_is_written() {
        let head_last = || {
            table_of(vec![
                row(&["Title"], "head", 1),
                row(&["Body row"], "body", 0),
            ])
        };
        let foot_first = || {
            table_of(vec![
                row(&["Title"], "body", 1),
                row(&["Footer"], "foot", 0),
            ])
        };
        let split = || {
            table_of(vec![
                row(&["IV"], "head", 1),
                row(&["Dawn"], "head", 2),
                row(&["Body row"], "body", 0),
            ])
        };
        let title_in_foot = || {
            table_of(vec![
                row(&["Body row"], "body", 1),
                row(&["Title"], "foot", 0),
            ])
        };
        let and_more = || {
            table_of(vec![
                row(&["Chapter Four", "S4 page twelve"], "head", 1),
                row(&["Body row"], "body", 0),
            ])
        };
        let other = || {
            table_of(vec![
                row(&["Other"], "head", 1),
                row(&["Body row"], "body", 0),
            ])
        };
        let cases: [(&dyn Fn() -> Block, &str, bool); 6] = [
            (&head_last, "Title", true),
            (&foot_first, "Title", true),
            (&split, "IV Dawn", true),
            // Read in source order, the title in a `<tfoot>` first in the source opens the table.
            (&title_in_foot, "Title", true),
            (&and_more, "Chapter Four", true),
            (&other, "Title", false),
        ];
        for (make, title, want) in cases {
            assert_eq!(title_in_table(&[make()], title), want, "{title}");
            let in_a_box = [boxed(vec![make()])];
            assert_eq!(title_in_table(&in_a_box, title), want, "boxed {title}");
        }
    }

    #[test]
    fn in_written_order_numbers_the_rows_of_a_box_s_tables() {
        let inner = table_of(vec![
            row(&["Title"], "head", 1),
            row(&["Body row"], "body", 0),
        ]);
        let out = in_written_order(&boxed(vec![inner]));
        let bx = out.boxed.as_deref().map(|b| &b.blocks);
        let order: Vec<_> = bx
            .and_then(|b| b[0].table.as_deref())
            .map(|t| t.rows.iter().map(|r| r.source_order).collect())
            .unwrap_or_default();
        assert_eq!(order, [Some(0), Some(1)]);
    }

    #[test]
    fn a_row_with_no_letter_or_digit_is_no_line_of_a_split_title() {
        let blocks = [table(&[
            &[NBSP],
            &[NBSP],
            &[NBSP],
            &["Chapter"],
            &["Eight"],
        ])];
        assert!(eat_split_title(&blocks, "Chapter Eight").is_some());
        let in_a_box = [boxed(vec![table(&[
            &[NBSP],
            &[NBSP],
            &["The"],
            &["Harbour"],
        ])])];
        assert!(eat_split_title(&in_a_box, "The Harbour").is_some());
    }

    /// A paragraph of `text` with a block style of `px` (None for no size), bold or not.
    fn styled(text: &str, px: Option<f64>, bold: bool) -> Block {
        let mut block = Block::plain(text.to_string());
        block.style = Some(Box::new(crate::generate::block_styles::BlockStyle {
            font_size: px,
            bold,
            ..Default::default()
        }));
        block
    }

    fn plain(text: &str) -> Block {
        styled(text, Some(16.0), false)
    }

    fn bold_run(text: &str, start: i64, len: i64) -> Block {
        let mut block = plain(text);
        block.spans = vec![crate::generate::inline::Span {
            start,
            len,
            flags: [Flag::Bold].into_iter().collect(),
        }];
        block
    }

    /// `<p><i>…</i></p>`: one italic run over all its words.
    fn italic_run(text: &str) -> Block {
        let mut block = plain(text);
        block.spans = vec![crate::generate::inline::Span {
            start: 0,
            len: py::len(text) as i64,
            flags: [Flag::Italic].into_iter().collect(),
        }];
        block
    }

    /// kfxgen 7f1a1dc's `test_a_first_paragraph_set_as_a_title_takes_the_labels_place` (#856):
    /// whether the label gives way, case by case, on a page kfxgen does not size itself. Each
    /// expectation is kfxgen's, as the `title_paragraph` fixture checks too.
    #[test]
    fn a_first_paragraph_set_as_a_title_takes_the_labels_place() {
        let pic = "\u{0}IMG\u{1}a.jpg\u{1}\u{0}";
        let big_bold = || styled("Kobo Aura", Some(32.0), true);
        let cases: Vec<(&str, Vec<Block>, bool)> = vec![
            (
                "big-bold",
                vec![big_bold(), plain("Body."), plain("More.")],
                true,
            ),
            (
                "big",
                vec![styled("Kobo Aura", Some(32.0), false), plain("Body.")],
                true,
            ),
            (
                "bold",
                vec![styled("Kobo Aura", Some(16.0), true), plain("Body.")],
                true,
            ),
            (
                "bold-run",
                vec![bold_run("Kobo Aura", 0, 9), plain("Body.")],
                true,
            ),
            ("plain", vec![plain("Kobo Aura"), plain("Body.")], false),
            (
                "all-bold",
                vec![
                    styled("Kobo Aura", Some(16.0), true),
                    styled("Body.", Some(16.0), true),
                ],
                false,
            ),
            (
                "part-bold",
                vec![bold_run("Kobo Aura", 5, 4), plain("Body.")],
                false,
            ),
            (
                "bold-start",
                vec![bold_run("Kobo Aura", 0, 4), plain("Body.")],
                false,
            ),
            (
                "italic",
                vec![italic_run("Kobo Aura"), plain("Body.")],
                false,
            ),
            ("not-first", vec![plain("Body."), big_bold()], false),
            (
                "under-5-percent",
                vec![styled("Kobo Aura", Some(16.7), false), plain("Body.")],
                false,
            ),
            (
                "5-percent",
                vec![styled("Kobo Aura", Some(16.8), false), plain("Body.")],
                true,
            ),
            (
                "5-percent-at-12px",
                vec![
                    styled("Kobo Aura", Some(12.6), false),
                    styled("Body.", Some(12.0), false),
                ],
                true,
            ),
            (
                "smaller-note",
                vec![
                    styled("Kobo Aura", Some(14.0), false),
                    plain("Body."),
                    plain("Body two."),
                    plain("Body three."),
                    styled("A note.", Some(12.8), false),
                ],
                false,
            ),
            (
                "some-bold-rest",
                vec![
                    styled("Kobo Aura", Some(16.0), true),
                    plain("Body one."),
                    plain("Body two."),
                    styled("Bold.", Some(16.0), true),
                ],
                true,
            ),
            ("alone", vec![big_bold()], false),
            ("only-a-picture-after", vec![big_bold(), plain(pic)], false),
            (
                "picture-first",
                vec![plain(pic), styled("Kobo", Some(32.0), true), plain("Body.")],
                false,
            ),
            (
                "big-picture",
                vec![styled(pic, Some(32.0), true), plain("Body.")],
                false,
            ),
        ];
        for (id, blocks, expected) in cases {
            assert_eq!(
                heading_near_start(&blocks, "Review: Kobo", true),
                expected,
                "{id}"
            );
        }
    }

    /// `round(main * 1.05, 3)`: 1.05 times the main size is a title, 1.04 times is not; 12 *
    /// 1.05 is 12.600000000000001, rounded to 12.6.
    #[test]
    fn five_percent_larger_is_a_title_and_four_percent_is_not() {
        for (main, first, expected) in [
            (16.0, 16.8, true),
            (16.0, 16.64, false),
            (12.0, 12.6, true),
            (12.0, 12.48, false),
            (20.0, 21.0, true),
        ] {
            let blocks = [
                styled("Kobo Aura", Some(first), false),
                styled("Body.", Some(main), false),
            ];
            assert_eq!(set_as_title(&blocks, true), expected, "{first} over {main}");
        }
        // No size, on the first or on the rest, is not larger; nor is a size of 0.
        for (first, rest) in [
            (None, Some(16.0)),
            (Some(20.0), None),
            (Some(20.0), Some(0.0)),
        ] {
            let blocks = [
                styled("Kobo Aura", first, false),
                styled("Body.", rest, false),
            ];
            assert!(!set_as_title(&blocks, true), "{first:?} over {rest:?}");
        }
        // Past f64's range, kfxgen's `round` gives infinity, which no size reaches.
        let blocks = [
            styled("Kobo Aura", Some(f64::MAX), false),
            styled("Body.", Some(f64::MAX), false),
        ];
        assert!(!set_as_title(&blocks, true));
    }

    /// `max(counter, key=counter.get)`: on a tie of characters the size or bold value met
    /// first is the most, and a size of no characters met first still is one of the sizes.
    #[test]
    fn the_first_size_met_wins_a_tie() {
        let tie = |a: f64, b: f64| {
            [
                styled("Kobo Aura", Some(16.8), false),
                styled("Ten chars.", Some(a), false),
                styled("Ten chars!", Some(b), false),
            ]
        };
        assert!(set_as_title(&tie(16.0, 20.0), true));
        assert!(!set_as_title(&tie(20.0, 16.0), true));
        let bold_tie = |plain_first: bool| {
            [
                styled("Kobo Aura", Some(16.0), true),
                styled("Ten chars.", Some(16.0), !plain_first),
                styled("Ten chars!", Some(16.0), plain_first),
            ]
        };
        assert!(set_as_title(&bold_tie(true), true));
        assert!(!set_as_title(&bold_tie(false), true));
        // A picture's paragraph at 20px is met first with no characters: 16px is still the
        // most.
        let blocks = [
            styled("Kobo Aura", Some(16.8), false),
            styled("\u{0}IMG\u{1}a.jpg\u{1}\u{0}", Some(20.0), false),
            plain("Body."),
        ];
        assert!(set_as_title(&blocks, true));
        assert_eq!(most(&[(1, 0), (2, 0)]), Some(1));
    }

    /// Sizes are one key as Python's `==` has them: 0 and -0 are one, each NaN its own, an int
    /// and a float of one value one. A chapter of 20,000 paragraphs each at its own size is
    /// counted by hash, one lookup each, not by a search of the sizes met.
    #[test]
    fn sizes_are_counted_as_a_counter_counts_them() {
        let mut sizes = Sizes::default();
        for v in [
            Some(0.0),
            Some(-0.0),
            Some(f64::NAN),
            Some(f64::NAN),
            None,
            None,
        ] {
            sizes.add(v, 1);
        }
        let counts: Vec<usize> = sizes.list.iter().map(|&(_, n)| n).collect();
        assert_eq!(counts, [2, 1, 1, 2]);

        let start = std::time::Instant::now();
        let mut blocks = vec![styled("Kobo Aura", Some(1.0e6), false)];
        blocks.extend((0..20_000).map(|i| styled("Body.", Some(10.0 + f64::from(i)), false)));
        let mut sizes = Sizes::default();
        for b in &blocks[1..] {
            sizes.add(b.style.as_ref().and_then(|s| s.font_size), 5);
        }
        assert_eq!((sizes.list.len(), sizes.at.len()), (20_000, 20_000));
        assert!(set_as_title(&blocks, true));
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    /// A box's paragraphs count as the rest of the section, a table's text does not; a box
    /// first is not set as a title; a rule first is passed over.
    #[test]
    fn a_box_counts_a_table_does_not() {
        let bold = || styled("Kobo Aura", Some(16.0), true);
        let boxed_rest = [bold(), boxed(vec![plain("Body."), plain("More.")])];
        assert!(heading_near_start(&boxed_rest, "T", true));
        let table_rest = [
            bold(),
            table(&[&["A plain cell of many words."]]),
            styled("Bold.", Some(16.0), true),
        ];
        assert!(!heading_near_start(&table_rest, "T", true));
        let box_first = [boxed(vec![bold()]), plain("Body.")];
        assert!(!heading_near_start(&box_first, "T", true));
        let mut rule = Block::plain(String::new());
        rule.rule = Some(crate::generate::boxes::RuleStyle {
            space_above: None,
            space_below: None,
            width: None,
            align: None,
            margin_left: None,
            margin_right: None,
            border: None,
            fill: None,
            height: None,
            clear: None,
        });
        let after_rule = [rule, bold(), plain("Body.")];
        assert!(heading_near_start(&after_rule, "T", true));
    }

    /// kfxgen 7f1a1dc's `test_a_section_of_no_blocks_has_no_title`.
    #[test]
    fn a_section_of_no_blocks_has_no_title() {
        assert!(!heading_near_start(&[], "T", true));
        assert!(!heading_near_start(&[], "T", false));
    }

    /// kfxgen 7f1a1dc's `test_on_a_page_kfxgen_sizes_only_bold_makes_a_title`: on a page
    /// kfxgen prints at a size of its own (a chapter `font_size` of 0.75), a larger first
    /// paragraph keeps the label and a bold one does not.
    #[test]
    fn on_a_page_kfxgen_sizes_only_bold_makes_a_title() {
        let page = |first: Block| [first, plain("Body."), plain("More.")];
        assert!(!heading_near_start(
            &page(styled("Kobo Aura", Some(17.6), false)),
            "T",
            false
        ));
        assert!(heading_near_start(
            &page(styled("Kobo Aura", Some(17.6), false)),
            "T",
            true
        ));
        assert!(heading_near_start(
            &page(styled("Kobo Aura", Some(16.0), true)),
            "T",
            false
        ));
    }

    /// kfxgen 7f1a1dc's `test_a_bold_run_over_the_words_past_a_leading_space`.
    #[test]
    fn a_bold_run_over_the_words_past_a_leading_space() {
        assert!(all_bold(&bold_run(" Kobo Aura", 1, 9)));
        assert!(!all_bold(&bold_run(" Kobo Aura H2O", 1, 9)));
        assert!(!all_bold(&bold_run("Kobo Aura ", 1, 9)));
    }
}
