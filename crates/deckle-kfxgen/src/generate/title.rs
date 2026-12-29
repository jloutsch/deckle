// SPDX-License-Identifier: GPL-3.0-only
//! Whether and how a chapter's title is already in its text: kfxgen's heading takes the title's
//! place, so the text and blocks are cut of it (`_normalize_title` :827 and its callers).
use super::boxes::{Line, box_title_lines, drop_box_lines, drop_edge_rules, unboxed};
use super::chapters::Block;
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

/// `_heading_near_start` (:1204): the book prints its own heading among the first blocks,
/// a box's or a table cell's included (#492, #654, #660). A heading opening the first box
/// counts only when it is not `title` (#646, #749).
pub(crate) fn heading_near_start(blocks: &[Block], title: &str) -> bool {
    let blocks = drop_edge_rules(blocks);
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
/// checked against kfxgen at 182f4df.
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
}
