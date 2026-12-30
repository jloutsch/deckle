// SPDX-License-Identifier: GPL-3.0-only
//! A spine file's blocks: kfxgen's `extract_blocks_from_html` (`converter.py`, at kfxgen
//! `d43b54f`), the tree walk that decides what is a block, writes each run of inline content
//! as a paragraph, and records anchors, page breaks and front matter.
//!
//! Blocks are ordered maps ([`Block`], plan decision 3): the model compares Python's key order.
//! Each has a [`BlockId`] that stays with it when it moves (into a box, out of a cell), so the
//! values kfxgen keeps beside its blocks by identity (`_ById`: margins, paddings) are kept
//! beside them here, in maps keyed by [`BlockId`].
//!
//! Ported so far: the walk, its leaf and container branches, inline runs, hidden and
//! non-rendered elements, `<epub:switch>`, the contents-listing discard, `<img>` blocks,
//! direction and language, page breaks, `clear`, front matter, trailing ids and anchor keys
//! (Task 11); margins, padding, carried side margins, spacers and the space between blocks
//! (Task 12, `spacing.rs`); lists, typed markers and native list boxes (Task 13, `lists.rs`),
//! with what any box takes part in: its margins, the space inside it and what leaves it, its
//! blocks' anchor keys and the ids at the file's end; rules (Task 14, `rules.rs`), with the
//! border reading boxes share; boxes (Task 15, `boxes.rs`): bordered, filled, sized and
//! turned containers; native tables (Task 16, `tables.rs`), a cell of several blocks walked as
//! the body is; tables written as rows, rows split round the tables they hold, pictures drawn
//! as a background or by an `<svg>` (Task 17). What the port refuses (MathML, SVG drawn only
//! with shapes, `data:` pictures, a table holding an `<epub:switch>`) stops the file with
//! [`Error::Unsupported`].

mod anchors;
mod boxes;
mod lists;
mod nesting;
mod rules;
mod spacing;
mod tables;
mod walk;

use std::collections::{HashMap, HashSet};

pub(in crate::convert) use boxes::border_and_padding;
pub(in crate::convert) use nesting::NEST_LIMIT;
pub use nesting::flatten_deep_nesting;
#[cfg(test)]
pub(crate) use tables::table_is_native_alone;
#[cfg(test)]
pub(crate) use walk::BLOCKS_MADE;
pub(in crate::convert) use walk::shows_words;
pub use walk::{InlineSpans, Renamed, inline_blocks_as_spans, rename_by_display};

use super::inline::Walk;
use super::{Error, ItemError};
use crate::generate::chapters::{BLOCK_KEYS, IGNORED_KEYS};
use crate::generate::images::{IMG_TOKEN, only_pictures};
use crate::pyvalue::PyValue;

/// A block's identity, Python's `id(block)`: unique within one file's extraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(usize);

/// A block's value under one key: a model value, or the blocks a box holds (which keep their
/// identity).
#[derive(Debug)]
pub enum Field {
    Py(PyValue),
    Blocks(Vec<Block>),
}

/// One of kfxgen's block dicts: its keys in insertion order, and its identity.
#[derive(Debug)]
pub struct Block {
    id: BlockId,
    fields: Vec<(&'static str, Field)>,
}

impl BlockId {
    /// The identity [`shift_ids`] gives a block that had this one.
    pub(in crate::convert) fn shifted(self, by: usize) -> BlockId {
        BlockId(self.0 + by)
    }
}

/// Every block's identity in `blocks`, the blocks boxes hold included, moved up by `by`, so
/// blocks of different files never share one (kfxgen's `id(block)` is unique in the book);
/// one past the largest after, or `by` when there are none.
pub(in crate::convert) fn shift_ids(blocks: &mut [Block], by: usize) -> usize {
    let mut end = by;
    let mut stack: Vec<&mut Block> = blocks.iter_mut().collect();
    while let Some(Block { id, fields }) = stack.pop() {
        *id = id.shifted(by);
        end = end.max(id.0 + 1);
        for (_, f) in fields {
            if let Field::Blocks(kids) = f {
                stack.extend(kids.iter_mut());
            }
        }
    }
    end
}

impl Block {
    pub fn id(&self) -> BlockId {
        self.id
    }

    /// `block.get(key)` for a model value; None when absent or when it holds blocks.
    pub fn get(&self, key: &str) -> Option<&PyValue> {
        self.fields.iter().find_map(|(k, v)| match v {
            Field::Py(p) if *k == key => Some(p),
            _ => None,
        })
    }

    pub(in crate::convert) fn get_mut(&mut self, key: &str) -> Option<&mut PyValue> {
        self.fields.iter_mut().find_map(|(k, v)| match v {
            Field::Py(p) if *k == key => Some(p),
            _ => None,
        })
    }

    /// The blocks a box holds, under `blocks`.
    /// The run units the block holds: each entry of its `spans`, and of every `spans` below it
    /// (a box's blocks, a table's cells), counts 1, or [`deckle_limits::NOTE_MARKER_RUNS`]
    /// when it is a note marker (its flags hold `noteref`), whose note the generator makes a
    /// pop-up of its own; each picture among words [`deckle_limits::INLINE_PICTURE_RUNS`]
    /// ([`Block::inline_pictures`]). The targets of its links go in `targets`, which the pass
    /// counts [`deckle_limits::LINK_TARGET_RUNS`] each, once.
    pub(in crate::convert) fn run_units(&self, targets: &mut HashSet<String>) -> usize {
        let mut units = self.inline_pictures() * deckle_limits::INLINE_PICTURE_RUNS;
        self.each_span(&mut |flags| {
            let flags: &[PyValue] = match flags {
                Some(PyValue::Set(f) | PyValue::List(f) | PyValue::Tuple(f)) => f,
                _ => &[],
            };
            let marker =
                (flags.iter()).any(|f| f.as_str() == Some(super::inline_style::NOTEREF_FLAG));
            units += if marker {
                deckle_limits::NOTE_MARKER_RUNS
            } else {
                1
            };
            for f in flags {
                if let PyValue::Tuple(kv) = f
                    && let [k, PyValue::Str(target)] = &kv[..]
                    && k.as_str() == Some(super::inline_style::LINK_FLAG)
                    && !targets.contains(target)
                {
                    targets.insert(target.clone());
                }
            }
        });
        units
    }

    /// The pictures among words the block holds: each picture token in its `text` and in every
    /// `text` below it (a box's blocks, a table's cells), but for a text of one picture and
    /// spaces, which the generator makes as a block of its own.
    fn inline_pictures(&self) -> usize {
        fn in_text(text: &str) -> usize {
            match IMG_TOKEN.find_iter(text).count() {
                1 if only_pictures(text) => 0,
                n => n,
            }
        }
        fn in_value(v: &PyValue) -> usize {
            match v {
                PyValue::Dict(pairs) => (pairs.iter())
                    .map(|(k, v)| match (k.as_str(), v) {
                        (Some("text"), PyValue::Str(text)) => in_text(text),
                        _ => in_value(v),
                    })
                    .sum(),
                PyValue::List(items) | PyValue::Tuple(items) => items.iter().map(in_value).sum(),
                _ => 0,
            }
        }
        (self.fields.iter())
            .map(|(k, v)| match v {
                Field::Py(PyValue::Str(text)) if *k == "text" => in_text(text),
                Field::Py(v) => in_value(v),
                Field::Blocks(blocks) => blocks.iter().map(Block::inline_pictures).sum(),
            })
            .sum()
    }

    /// Calls `f` with the flags of each entry of the block's `spans`, and of every `spans`
    /// below it.
    fn each_span(&self, f: &mut impl FnMut(Option<&PyValue>)) {
        fn spans(list: &[PyValue], f: &mut impl FnMut(Option<&PyValue>)) {
            for span in list {
                match span {
                    PyValue::Tuple(parts) => f(parts.get(2)),
                    _ => f(None),
                }
            }
        }
        fn spans_in(v: &PyValue, f: &mut impl FnMut(Option<&PyValue>)) {
            match v {
                PyValue::Dict(pairs) => {
                    for (k, v) in pairs {
                        match (k.as_str(), v) {
                            (Some("spans"), PyValue::List(list)) => spans(list, f),
                            _ => spans_in(v, f),
                        }
                    }
                }
                PyValue::List(items) | PyValue::Tuple(items) => {
                    items.iter().for_each(|v| spans_in(v, f));
                }
                _ => {}
            }
        }
        for (k, v) in &self.fields {
            match v {
                Field::Py(PyValue::List(list)) if *k == "spans" => spans(list, f),
                Field::Py(v) => spans_in(v, f),
                Field::Blocks(blocks) => blocks.iter().for_each(|b| b.each_span(f)),
            }
        }
    }

    /// The cells of the native tables the block holds, each made like a block by the
    /// generator: the entries of every `cells` below it.
    pub(in crate::convert) fn cells(&self) -> usize {
        fn cells_in(v: &PyValue) -> usize {
            match v {
                PyValue::Dict(pairs) => (pairs.iter())
                    .map(|(k, v)| match (k.as_str(), v) {
                        (Some("cells"), PyValue::List(cells)) => {
                            cells.len() + cells.iter().map(cells_in).sum::<usize>()
                        }
                        _ => cells_in(v),
                    })
                    .sum(),
                PyValue::List(items) | PyValue::Tuple(items) => items.iter().map(cells_in).sum(),
                _ => 0,
            }
        }
        (self.fields.iter())
            .map(|(_, v)| match v {
                Field::Py(v) => cells_in(v),
                Field::Blocks(blocks) => blocks.iter().map(Block::cells).sum(),
            })
            .sum()
    }

    pub(in crate::convert) fn blocks(&self) -> Option<&[Block]> {
        self.fields.iter().find_map(|(k, v)| match v {
            Field::Blocks(b) if *k == "blocks" => Some(b.as_slice()),
            _ => None,
        })
    }

    pub(in crate::convert) fn blocks_mut(&mut self) -> Option<&mut Vec<Block>> {
        self.fields.iter_mut().find_map(|(k, v)| match v {
            Field::Blocks(b) if *k == "blocks" => Some(b),
            _ => None,
        })
    }

    /// A box's blocks taken out to be worked on; [`Block::put_blocks`] puts them back.
    fn take_blocks(&mut self) -> Vec<Block> {
        self.blocks_mut().map(std::mem::take).unwrap_or_default()
    }

    /// `block["blocks"] = blocks`, in place. Every box has its `blocks` (`box_block` writes
    /// them), and only a box's are taken out and put back.
    fn put_blocks(&mut self, blocks: Vec<Block>) {
        if let Some(b) = self.blocks_mut() {
            *b = blocks;
        }
    }

    /// `block.pop(key, None)` for a key holding a model value (a box's `blocks` are never
    /// popped).
    fn remove(&mut self, key: &str) -> Option<PyValue> {
        let at = self
            .fields
            .iter()
            .position(|(k, v)| *k == key && matches!(v, Field::Py(_)))?;
        match self.fields.remove(at).1 {
            Field::Py(p) => Some(p),
            Field::Blocks(_) => None,
        }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.fields.iter().any(|(k, _)| *k == key)
    }

    /// `block[key] = value`: in place when the key is there, else at the end.
    pub(in crate::convert) fn set(&mut self, key: &'static str, value: PyValue) {
        match self.fields.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v = Field::Py(value),
            None => self.fields.push((key, Field::Py(value))),
        }
    }

    /// `block.get("type")` as a string, None for a paragraph.
    pub(in crate::convert) fn kind(&self) -> Option<&str> {
        self.get("type").and_then(PyValue::as_str)
    }

    /// The dict as the model holds it, the blocks a box holds included, its values moved
    /// into it: [`Block::to_py`] without the copy.
    pub fn into_py(self) -> PyValue {
        PyValue::Dict(
            self.fields
                .into_iter()
                .map(|(k, v)| {
                    let v = match v {
                        Field::Py(p) => p,
                        Field::Blocks(b) => {
                            PyValue::List(b.into_iter().map(Block::into_py).collect())
                        }
                    };
                    (PyValue::Str(k.to_owned()), v)
                })
                .collect(),
        )
    }

    /// The dict as the model holds it, the blocks a box holds included.
    pub fn to_py(&self) -> PyValue {
        PyValue::Dict(
            self.fields
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        Field::Py(p) => p.clone(),
                        Field::Blocks(b) => PyValue::List(b.iter().map(Block::to_py).collect()),
                    };
                    (PyValue::Str((*k).to_owned()), v)
                })
                .collect(),
        )
    }

    /// A block from its dict as a dump holds it, for tests that feed kfxgen's recorded blocks
    /// to later steps; ids numbered from `next`. None for a key no model block holds (the
    /// generator's lists), or for what is no dict. A box's blocks are read by recursion, as
    /// deep as the value already is.
    pub(in crate::convert) fn from_py(v: &PyValue, next: &mut usize) -> Option<Block> {
        let PyValue::Dict(pairs) = v else {
            return None;
        };
        let id = BlockId(*next);
        *next += 1;
        let mut fields = Vec::with_capacity(pairs.len());
        for (k, v) in pairs {
            let k = k.as_str()?;
            let key = *BLOCK_KEYS.iter().chain(&IGNORED_KEYS).find(|n| **n == k)?;
            let field = if key == "blocks" {
                let kids = v.as_list()?.iter().map(|b| Block::from_py(b, next));
                Field::Blocks(kids.collect::<Option<_>>()?)
            } else {
                Field::Py(v.clone())
            };
            fields.push((key, field));
        }
        Some(Block { id, fields })
    }
}

/// What a spine file's extraction is asked to do: `extract_blocks_from_html`'s options.
pub struct ExtractOptions<'o> {
    /// Write an eligible `<table>` as one table block, not a paragraph per row.
    pub native_tables: bool,
    /// The fragment ids this file's contents entries name (shared by every file of its base
    /// name, as kfxgen keys them).
    pub toc_targets: &'o HashSet<String>,
    /// This file's note ids: not targets though an entry names them (kfxgen takes them out
    /// of `toc_targets`; here they are read beside it, not copied out of it).
    pub note_ids: &'o HashSet<String>,
    /// The book's link targets, `"file#id"`.
    pub link_targets: &'o HashSet<String>,
    /// Print contents listings as the book has them (the second pass).
    pub keep_nav_listings: bool,
    /// The blocks this file may make before its pass holds more than `max_blocks`: the walk is
    /// refused at the first element it enters past them.
    pub blocks_left: usize,
    /// A pass's limit on blocks (`MAX_BOOK_BLOCKS`, but in a test), which the refusal names.
    pub max_blocks: usize,
}

impl ExtractOptions<'_> {
    /// Whether `id` is one of kfxgen's `toc_targets`.
    pub(super) fn is_target(&self, id: &str) -> bool {
        self.toc_targets.contains(id) && !self.note_ids.contains(id)
    }

    /// Whether kfxgen's `toc_targets` holds anything: at most one look per note id.
    pub(super) fn has_targets(&self) -> bool {
        self.toc_targets.len() > self.note_ids.len()
            || self.toc_targets.iter().any(|t| !self.note_ids.contains(t))
    }
}

/// A spine file's blocks and what the extraction noted about them (kfxgen's out-lists).
#[derive(Debug)]
pub struct FileBlocks {
    pub blocks: Vec<Block>,
    /// For each contents listing left out: the index of the block that now follows it, and
    /// the ids the listing held (a frozenset: sorted, each once).
    pub nav_listing_at: Vec<(usize, Vec<String>)>,
    /// The first block of each table written as rows of text.
    pub tables_seen: Vec<BlockId>,
    /// The first block of each notes table written as paragraphs.
    pub notes_seen: Vec<BlockId>,
    /// The ids at the file's very end with no block after them.
    pub trailing_ids: Vec<String>,
    /// The ids at the file's very end, a closing rule's own included, for chapter assembly.
    pub end_ids: Vec<String>,
}

/// `extract_blocks_from_html(root, style_resolver, base_href=file.href, …)` for the file `w`
/// walks, with every out-list given.
///
/// It changes nothing in the book: the walk's own per-element answers live in `w`, so a
/// second pass over the file with another `w` is a fresh run, and the blocks drawn inline it
/// walks as spans ([`inline_blocks_as_spans`]) and the pictures in spans drawn as blocks it
/// walks as `<div>`s ([`picture_spans_as_blocks`](walk::picture_spans_as_blocks)) have their own
/// tags back when it returns.
///
/// Errors: [`ItemError::Raised`] where kfxgen raises (it leaves the spine item out with a
/// warning); [`ItemError::Error`] stops the conversion: a branch not ported yet or refused
/// ([`Error::Unsupported`]), a tree nested past `MAX_DEPTH` or a file past its text budget
/// ([`Error::TooLarge`], [`Error::Book`]).
pub fn extract_blocks(w: &mut Walk, opts: &ExtractOptions) -> Result<FileBlocks, ItemError> {
    let (spans, renamed) = rename_by_display(w)?;
    let walked = walk::walk(w, opts, &spans, &renamed)?;
    anchors::finish(w, walked)
}

/// A file's blocks as kfxgen hands them to its `_space_between`, with what the walk noted
/// beside them by identity (kfxgen's `_ById` tables).
#[derive(Debug)]
pub struct BeforeSpacing {
    pub blocks: Vec<Block>,
    /// `margins`: a block's margin-top and margin-bottom, in the 16px root's ems.
    pub margins: HashMap<BlockId, [f64; 2]>,
    /// `paddings`: a block's padding-top and padding-bottom, and the margins inside them
    /// (top, bottom), in the 16px root's ems.
    pub paddings: HashMap<BlockId, [f64; 4]>,
}

/// The blocks as kfxgen hands them to the file's `_space_between`, before spacing, trailing
/// ids and anchor keys: the dump's D2a, for tests of the walk alone.
pub fn blocks_before_spacing(
    w: &mut Walk,
    opts: &ExtractOptions,
) -> Result<BeforeSpacing, ItemError> {
    let (spans, renamed) = rename_by_display(w)?;
    let walked = walk::walk(w, opts, &spans, &renamed)?;
    Ok(BeforeSpacing {
        blocks: walked.blocks,
        margins: walked.margins,
        paddings: walked.paddings,
    })
}

/// A file's [`Error::Unsupported`].
fn unsupported(w: &Walk, feature: &'static str) -> ItemError {
    ItemError::Error(Error::Unsupported {
        feature,
        file: w.file().href.clone(),
    })
}

/// A string as the model holds it.
pub(in crate::convert) fn s(v: &str) -> PyValue {
    PyValue::Str(v.to_owned())
}

/// A list of strings as the model holds it.
pub(in crate::convert) fn strs(items: &[String]) -> PyValue {
    PyValue::List(items.iter().map(|i| s(i)).collect())
}

/// `_dedupe_keep_order(items)`.
pub(in crate::convert) fn dedupe(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|i| seen.insert(i.clone()))
        .collect()
}

/// `d[key] = value` on a dict's pairs, string keys: in place when the key is there, else at
/// the end.
pub(in crate::convert) fn dict_set(pairs: &mut Vec<(PyValue, PyValue)>, key: &str, value: PyValue) {
    match pairs.iter_mut().find(|(k, _)| k.as_str() == Some(key)) {
        Some((_, v)) => *v = value,
        None => pairs.push((s(key), value)),
    }
}

/// Where each string key of a dict's pairs is, built once, for writing many keys into one
/// dict ([`dict_set`] scans the pairs for each, quadratic over many keys).
pub(in crate::convert) struct DictIndex(HashMap<String, usize>);

impl DictIndex {
    pub(in crate::convert) fn new(pairs: &[(PyValue, PyValue)]) -> Self {
        let mut at = HashMap::with_capacity(pairs.len());
        for (i, (k, _)) in pairs.iter().enumerate() {
            if let Some(k) = k.as_str() {
                at.entry(k.to_owned()).or_insert(i);
            }
        }
        Self(at)
    }

    /// [`dict_set`] on the pairs this index was built from.
    pub(in crate::convert) fn set(
        &mut self,
        pairs: &mut Vec<(PyValue, PyValue)>,
        key: &str,
        value: PyValue,
    ) {
        match self.0.get(key) {
            Some(&i) => pairs[i].1 = value,
            None => {
                self.0.insert(key.to_owned(), pairs.len());
                pairs.push((s(key), value));
            }
        }
    }
}
