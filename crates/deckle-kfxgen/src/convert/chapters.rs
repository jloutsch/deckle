// SPDX-License-Identifier: GPL-3.0-only
//! The book's files as chapter assembly takes them: kfxgen's per-file loop
//! (`converter.py` `extract_chapters_from_oeb` up to `_assemble_chapters_by_coordinate`, at
//! kfxgen `d43b54f`), the chapter dicts, and `_split_by_writing_mode`.
//!
//! Each pass extracts every file once, charged to a [`TextBudget`] of the file's own, made new
//! for the pass (the same one the pass's note and link scans charge), so a file the first pass
//! fits is not refused by the second. The keys this loop copies (an empty file's ids, a file's
//! trailing ids) are charged to it too, in whole 64-byte units, so a key under 64 bytes is
//! free and the book's node limit bounds how many there are. The budgets of a pass also count
//! together, against [`MAX_BOOK_TEXT_BUDGET`], and the blocks of a pass against
//! [`MAX_BOOK_BLOCKS`]: so the work and memory of a pass are bounded by those two limits and
//! the node limit, not by the files; the second pass, which kfxgen runs after dropping the
//! first's chapters, at most doubles the work.
//!
//! Where kfxgen gives several chapters or contents entries one string (a title, a key), the
//! port copies it; those copies are counted ([`Repeated`]) and refused past
//! [`MAX_CONTENT_FILE_BYTES`].

use std::collections::{HashMap, HashSet};

use deckle_limits::{
    LINK_TARGET_RUNS, MAX_BOOK_BLOCKS, MAX_BOOK_RUNS, MAX_BOOK_TEXT_BUDGET, MAX_CASCADE_DECLS,
    MAX_CONTENT_FILE_BYTES,
};

use super::args::is_vertical;
use super::blocks::{
    Block, BlockId, DictIndex, Field, NEST_LIMIT, dedupe, dict_set, flatten_deep_nesting, s,
    shift_ids, strs,
};
use super::href::{key_doc, normalize, unquote};
use super::inline::{Walk, keyword, own_anchor_ids};
use super::notes::{book_link_targets, note_pair_ids, note_target_ids};
use super::pictures::svg_text_paragraphs;
use super::toc::{TocEntry, respell_toc_hrefs, spine_in_order, toc_entries};
use super::{
    CalibreOpf, ConvertOptions, Error, ExtractOptions, HORIZONTAL_PT, ItemError, Raised, Resolver,
    Serials, TextBudget, VERTICAL_PT, cut, extract_blocks, page_width, warn,
};
use crate::book::{self, Book};
use crate::css::{DEFAULT_PROFILE, TEXT_UNIT};
use crate::dom::{Dom, NodeId};
use crate::generate::chapters::{CHAPTER_KEYS, IGNORED_KEYS};
use crate::generate::py;
use crate::pyvalue::PyValue;

/// One shown spine file as kfxgen hands it to chapter assembly (an item of
/// `spine_items_ordered`). kfxgen's `breaks_known` is always true here: every file has its
/// style resolver.
#[derive(Debug)]
pub struct SpineItem {
    pub href: String,
    /// Its blocks' texts, a blank line between.
    pub text: String,
    pub blocks: Vec<Block>,
    /// Each contents listing left out: the index of the block after it, and its ids.
    pub nav_listing_at: Vec<(usize, Vec<String>)>,
    /// The ids that are notes: contents entries naming one are skipped.
    pub note_ids: HashSet<String>,
    /// The ids at its very end with no block after them (`frozenset(end_ids)`).
    pub trailing_ids: HashSet<String>,
    /// The first block of each table written as rows of text, for the warning about them;
    /// not in kfxgen's dict (it keeps them in a list of its own).
    pub tables_seen: Vec<BlockId>,
}

impl SpineItem {
    /// The dict as kfxgen holds it, sets sorted.
    pub fn to_py(&self) -> PyValue {
        let set = |ids: &HashSet<String>| {
            let mut ids: Vec<&String> = ids.iter().collect();
            ids.sort();
            PyValue::Set(ids.into_iter().map(|i| s(i)).collect())
        };
        let listings = self
            .nav_listing_at
            .iter()
            .map(|(at, ids)| {
                let ids = ids.iter().map(|i| s(i)).collect();
                PyValue::Tuple(vec![PyValue::Int(*at as i64), PyValue::Set(ids)])
            })
            .collect();
        PyValue::Dict(vec![
            (s("href"), s(&self.href)),
            (s("text"), s(&self.text)),
            (
                s("blocks"),
                PyValue::List(self.blocks.iter().map(Block::to_py).collect()),
            ),
            (s("nav_listing_at"), PyValue::List(listings)),
            (s("note_ids"), set(&self.note_ids)),
            (s("trailing_ids"), set(&self.trailing_ids)),
            (s("breaks_known"), PyValue::Bool(true)),
        ])
    }

    /// An item from its dict as the assembly dump holds it, for tests that feed kfxgen's
    /// recorded files to assembly. None for what does not read as one, or for a file kfxgen
    /// read without its styles (`breaks_known` false), which the port never has.
    pub fn from_py(v: &PyValue) -> Option<SpineItem> {
        let str_of = |k: &str| v.get(k)?.as_str().map(str::to_owned);
        let strings = |v: &PyValue| -> Option<Vec<String>> {
            let (PyValue::Set(items) | PyValue::List(items)) = v else {
                return None;
            };
            items
                .iter()
                .map(|i| i.as_str().map(str::to_owned))
                .collect()
        };
        if v.get("breaks_known") != Some(&PyValue::Bool(true)) {
            return None;
        }
        let mut next = 0;
        let blocks = v.get("blocks")?.as_list()?;
        let blocks = blocks.iter().map(|b| Block::from_py(b, &mut next));
        let listings = v.get("nav_listing_at")?.as_list()?;
        let listings = listings.iter().map(|l| match l.as_list()? {
            [at, ids] => Some((usize::try_from(at.as_int()?).ok()?, strings(ids)?)),
            _ => None,
        });
        Some(SpineItem {
            href: str_of("href")?,
            text: str_of("text")?,
            blocks: blocks.collect::<Option<_>>()?,
            nav_listing_at: listings.collect::<Option<_>>()?,
            note_ids: strings(v.get("note_ids")?)?.into_iter().collect(),
            trailing_ids: strings(v.get("trailing_ids")?)?.into_iter().collect(),
            tables_seen: Vec::new(),
        })
    }
}

/// One of kfxgen's chapter dicts: its keys in insertion order, `blocks` holding blocks.
#[derive(Debug)]
pub struct Chapter {
    pub(super) fields: Vec<(&'static str, Field)>,
}

impl Chapter {
    /// `{"title": …, "text": …}` and then `pairs`.
    pub(super) fn new(title: String, text: String, pairs: Vec<(&'static str, Field)>) -> Self {
        let mut fields = vec![
            ("title", Field::Py(PyValue::Str(title))),
            ("text", Field::Py(PyValue::Str(text))),
        ];
        fields.extend(pairs);
        Chapter { fields }
    }

    /// `ch.get(key)` for a model value.
    pub fn get(&self, key: &str) -> Option<&PyValue> {
        self.fields.iter().find_map(|(k, v)| match v {
            Field::Py(p) if *k == key => Some(p),
            _ => None,
        })
    }

    /// `ch[key] = value`: in place when the key is there, else at the end.
    pub(super) fn set(&mut self, key: &'static str, value: PyValue) {
        match self.fields.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v = Field::Py(value),
            None => self.fields.push((key, Field::Py(value))),
        }
    }

    /// `ch.get("blocks") or []`.
    pub fn blocks(&self) -> &[Block] {
        self.fields
            .iter()
            .find_map(|(k, v)| match v {
                Field::Blocks(b) if *k == "blocks" => Some(b.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// A chapter from its dict as a dump holds it, for tests that feed crafted chapters to the
    /// title-page step; block ids numbered from `next`. None for a key no chapter holds, or for
    /// what is no dict.
    pub fn from_py(v: &PyValue, next: &mut usize) -> Option<Chapter> {
        let PyValue::Dict(pairs) = v else {
            return None;
        };
        let known = CHAPTER_KEYS.iter().chain(&IGNORED_KEYS);
        let mut fields = Vec::with_capacity(pairs.len());
        for (k, v) in pairs {
            let k = k.as_str()?;
            let key = *known.clone().find(|n| **n == k)?;
            let field = if key == "blocks" {
                let blocks = v.as_list()?.iter().map(|b| Block::from_py(b, next));
                Field::Blocks(blocks.collect::<Option<_>>()?)
            } else {
                Field::Py(v.clone())
            };
            fields.push((key, field));
        }
        Some(Chapter { fields })
    }

    /// `ch.pop(key, None)`.
    pub(super) fn remove(&mut self, key: &str) -> Option<Field> {
        let at = self.fields.iter().position(|(k, _)| *k == key)?;
        Some(self.fields.remove(at).1)
    }

    /// The chapter's blocks taken out, to be cut; [`Chapter::put_blocks`] puts some back.
    pub(super) fn take_blocks(&mut self) -> Vec<Block> {
        self.fields
            .iter_mut()
            .find_map(|(k, v)| match v {
                Field::Blocks(b) if *k == "blocks" => Some(std::mem::take(b)),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// `ch["blocks"] = blocks`, in place: a planned chapter's blocks put in.
    pub(super) fn put_blocks(&mut self, blocks: Vec<Block>) {
        if let Some((_, v)) = self.fields.iter_mut().find(|(k, _)| *k == "blocks") {
            *v = Field::Blocks(blocks);
        }
    }

    /// The dict as the model holds it, its values moved into it: [`Chapter::to_py`] without
    /// the copy.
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
                    (s(k), v)
                })
                .collect(),
        )
    }

    /// The dict as the model holds it.
    pub fn to_py(&self) -> PyValue {
        PyValue::Dict(
            self.fields
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        Field::Py(p) => p.clone(),
                        Field::Blocks(b) => PyValue::List(b.iter().map(Block::to_py).collect()),
                    };
                    (s(k), v)
                })
                .collect(),
        )
    }
}

/// `"\n\n".join(b["text"] for b in blocks if b.get("text"))`.
pub(super) fn joined_text<'b>(blocks: impl IntoIterator<Item = &'b Block>) -> String {
    let texts: Vec<&str> = blocks
        .into_iter()
        .filter_map(|b| b.get("text").and_then(PyValue::as_str))
        .filter(|t| !t.is_empty())
        .collect();
    texts.join("\n\n")
}

/// `extract_chapters_from_oeb`'s files, up to chapter assembly: the book's contents entries
/// and, for each spine file in kfxgen's order that shows something, its blocks
/// ([`SpineItem`]), at the page width kfxgen extracts the book at. `keep_nav_listings` is the
/// second pass, which prints the book's contents listings; each call charges a new
/// [`TextBudget`] for each of [`Book::files`]; `serials` runs on across the book and its
/// passes.
///
/// A file kfxgen raises on is left out, as kfxgen's `try` round each file leaves it, with its
/// warning ("Spine item N parse failed") in `warnings`, as is kfxgen's about words drawn in
/// SVG pictures. What the port refuses stops the book: a feature refused by name
/// ([`Error::Unsupported`]) and a limit passed ([`Error::TooLarge`], a file's budget named as
/// such, as is the book's [`MAX_BOOK_TEXT_BUDGET`], and more than [`MAX_BOOK_BLOCKS`] blocks).
/// [`Error::NoContent`] when no file shows anything. Block ids are unique in the book. A file
/// nested more than 200 levels deep is unwrapped in `book` first ([`flatten_deep_nesting`]), as
/// kfxgen changes its own tree, so later passes and readers see it so.
pub fn spine_items(
    book: &mut Book,
    opf: &CalibreOpf,
    opts: &ConvertOptions,
    serials: &mut Serials,
    keep_nav_listings: bool,
    warnings: &mut Vec<String>,
) -> Result<(Vec<SpineItem>, Vec<TocEntry>), Error> {
    items_within(
        book,
        opf,
        opts,
        serials,
        keep_nav_listings,
        warnings,
        (MAX_BOOK_BLOCKS, MAX_BOOK_RUNS),
    )
}

/// The refusal of a pass whose blocks hold more than `max_runs` run units.
fn too_many_runs() -> Error {
    Error::TooLarge {
        what: "this book has more styled parts and notes than the built-in converter takes"
            .to_owned(),
    }
}

/// The refusal of a pass of more than `max_blocks` blocks.
pub(super) fn too_many_blocks(max_blocks: usize) -> Error {
    Error::TooLarge {
        what: format!("this book has more than {max_blocks} paragraphs and other blocks"),
    }
}

/// The end of the warning for a file whose deep wrappers were unwrapped: the unwrapping lasts
/// into a second pass, which finds nothing more to unwrap, so its warning is kept from the first.
pub(super) const UNWRAPPED: &str = ", their own styles lost";

/// [`spine_items`], refusing a pass of more than `max_blocks` blocks, or whose blocks hold more
/// than `max_runs` runs, counted after each file (a test sets small limits).
fn items_within(
    book: &mut Book,
    opf: &CalibreOpf,
    opts: &ConvertOptions,
    serials: &mut Serials,
    keep_nav_listings: bool,
    warnings: &mut Vec<String>,
    (max_blocks, max_runs): (usize, usize),
) -> Result<(Vec<SpineItem>, Vec<TocEntry>), Error> {
    let mut runs = 0usize;
    // The places the pass's links lead to, each counted once as run units.
    let mut link_targets_held: HashSet<String> = HashSet::new();
    // Native table cells, each counted as a block.
    let mut cells = 0usize;
    let budgets = TextBudget::for_book(book.files.len());
    // Percentages are measured against a 480pt page in a vertical book, 384pt otherwise.
    let _page = page_width(if is_vertical(book) {
        VERTICAL_PT
    } else {
        HORIZONTAL_PT
    });
    let native_tables = !opts.disable_native_tables;
    let book_wide = |e: Error| scan_refusal(e, book, &budgets);
    // kfxgen passes None without native tables; the walk reads the targets only with them.
    let link_targets = if native_tables {
        book_link_targets(book, &budgets).map_err(book_wide)?
    } else {
        HashSet::new()
    };
    let note_pairs = if book.oeb.auto_generated_toc {
        note_pair_ids(book, &budgets).map_err(book_wide)?
    } else {
        HashMap::new()
    };
    let mut entries = toc_entries(book, opf);
    let spine = spine_in_order(book, opf, &entries);
    respell_toc_hrefs(&mut entries, book, &spine);
    let toc_targets = toc_fragments(&entries);

    let mut items: Vec<SpineItem> = Vec::new();
    // The keys of files that show nothing, and of ids ending a file: the next shown block's.
    let mut orphan_keys: Vec<String> = Vec::new();
    // Files whose SVG pictures draw words, said once.
    let mut svg_text_files = 0;
    // The `<math>`s written as text, said once.
    let mut math_texts = 0usize;
    // The `data:` pictures written as their alt text, said once.
    let mut picture_texts = 0usize;
    // The next file's first block id.
    let mut next_id = 0usize;
    for (i, &f) in spine.iter().enumerate() {
        crate::cancel::check_now()?;
        let budget = &budgets[f];
        if is_calibre_inline_toc(&book.files[f].dom) {
            continue;
        }
        // kfxgen's log name for the file, and its warning for a file it leaves out.
        let logged = |href: &str| {
            if href.is_empty() {
                "<unknown>".to_owned()
            } else {
                cut(href).into_owned()
            }
        };
        let failed = |href: &str, r: Raised| {
            format!(
                "  Spine item {} parse failed ({}): {}: {}",
                i + 1,
                logged(href),
                r.exception,
                r.note
            )
        };
        // Before the walk. kfxgen builds its resolver first but reads it only from here on,
        // each element through the parents it then has: one built after reads the same.
        match flatten_deep_nesting(&mut book.files[f], budget) {
            Ok(None) => {}
            Ok(Some((deepest, unwrapped))) => warn(
                warnings,
                format!(
                    "  {}: nested {deepest} levels deep; {unwrapped} plain wrappers past \
                     {NEST_LIMIT} levels unwrapped{UNWRAPPED}",
                    logged(&book.files[f].href)
                ),
            ),
            Err(ItemError::Raised(r)) => {
                warn(warnings, failed(&book.files[f].href, r));
                continue;
            }
            Err(ItemError::Error(e)) => {
                return Err(budget_refusal(e, &book.files[f].href, budget));
            }
        }
        let file = &book.files[f];
        let resolver = Resolver::new(file, &DEFAULT_PROFILE, budget);
        let href = file.href.as_str();
        let mut note_ids = note_target_ids(&file.dom);
        let doc = if href.is_empty() {
            String::new()
        } else {
            key_doc(href, "")
        };
        if let Some(pairs) = note_pairs.get(&doc) {
            note_ids.extend(pairs.iter().cloned());
        }
        let no_targets = HashSet::new();
        let extract = ExtractOptions {
            native_tables,
            toc_targets: toc_targets.get(&normalize(href)).unwrap_or(&no_targets),
            note_ids: &note_ids,
            link_targets: &link_targets,
            keep_nav_listings,
            blocks_left: max_blocks.saturating_sub(next_id.saturating_add(cells)),
            max_blocks,
        };
        let mut walk = Walk::new(file, &resolver, serials)
            .math_as_text(opts.unsupported_as_text)
            .data_pictures_as_text(opts.unsupported_as_text);
        let walked = extract_blocks(&mut walk, &extract)
            .and_then(|got| Ok((file_writing_mode(&file.dom, &resolver)?, got)));
        let (writing_mode, mut got) = match walked {
            // Only a file kept in the book counts what it wrote as text.
            Ok(walked) => {
                math_texts = math_texts.saturating_add(walk.math_texts());
                picture_texts = picture_texts.saturating_add(walk.picture_texts());
                walked
            }
            // kfxgen logs the file as failed and goes on without it.
            Err(ItemError::Raised(r)) => {
                warn(warnings, failed(href, r));
                continue;
            }
            Err(ItemError::Error(e)) => return Err(budget_refusal(e, href, budget)),
        };
        let dom = &file.dom;
        // Looked for only in a file with some `<text>`: each `<svg>` reads all below it.
        svg_text_files += usize::from(
            dom.descendants().any(|n| dom.tag(n) == "text")
                && dom
                    .descendants()
                    .any(|n| dom.tag(n) == "svg" && !svg_text_paragraphs(dom, n).is_empty()),
        );
        let first_id = next_id;
        next_id = shift_ids(&mut got.blocks, first_id);
        cells = cells.saturating_add(got.blocks.iter().map(Block::cells).sum());
        if next_id.saturating_add(cells) > max_blocks {
            return Err(too_many_blocks(max_blocks));
        }
        for b in &got.blocks {
            runs = runs.saturating_add(b.run_units(&mut link_targets_held));
        }
        let units = runs.saturating_add(link_targets_held.len().saturating_mul(LINK_TARGET_RUNS));
        if units > max_runs {
            return Err(too_many_runs());
        }
        let text = joined_text(&got.blocks);
        // Each block carries its file's writing mode, so a chapter spanning files knows its
        // own; a file that sets none is horizontal.
        let mode = if writing_mode == "vertical-rl" {
            "vertical-rl"
        } else {
            "horizontal-tb"
        };
        for b in &mut got.blocks {
            b.set("writing_mode", s(mode));
        }
        if py::strip(&text).is_empty() {
            if !doc.is_empty() {
                orphan_keys.push(doc.clone());
                for n in file.dom.descendants() {
                    for id in own_anchor_ids(&file.dom, n) {
                        orphan_keys.push(charged_key(budget, &doc, id, href)?);
                    }
                }
            }
            continue;
        }
        if !orphan_keys.is_empty() {
            prepend_keys(&mut got.blocks[0], std::mem::take(&mut orphan_keys));
        }
        // Ids at the file's very end name what follows: their keys go to the next shown
        // block, as an empty file's do; the ids stay with the file for assembly.
        if !got.trailing_ids.is_empty() && !href.is_empty() {
            let moved = got
                .trailing_ids
                .iter()
                .map(|id| charged_key(budget, &doc, id, href))
                .collect::<Result<Vec<_>, _>>()?;
            drop_keys(&mut got.blocks, &moved.iter().cloned().collect());
            orphan_keys.extend(moved);
        }
        items.push(SpineItem {
            href: href.to_owned(),
            text,
            blocks: got.blocks,
            nav_listing_at: got.nav_listing_at,
            note_ids,
            trailing_ids: got.end_ids.into_iter().collect(),
            tables_seen: (got.tables_seen.iter())
                .map(|b| b.shifted(first_id))
                .collect(),
        });
    }
    if svg_text_files > 0 {
        warn(
            warnings,
            format!(
                "  Words drawn in SVG pictures in {svg_text_files} file{} are written after the \
                 picture, not over it (#231)",
                if svg_text_files == 1 { "" } else { "s" }
            ),
        );
    }
    if math_texts > 0 {
        warn(
            warnings,
            format!(
                "math written as its text in {math_texts} place{}: the built-in converter \
                 can't draw math yet",
                if math_texts == 1 { "" } else { "s" }
            ),
        );
    }
    if picture_texts > 0 {
        warn(
            warnings,
            format!(
                "pictures with data: addresses written as their alt text in {picture_texts} \
                 place{}",
                if picture_texts == 1 { "" } else { "s" }
            ),
        );
    }
    // Nothing shown followed: the book's last block takes them.
    if !orphan_keys.is_empty()
        && let Some(last) = items.last_mut().and_then(|i| i.blocks.last_mut())
    {
        let at =
            PyValue::Int(py::len(last.get("text").and_then(PyValue::as_str).unwrap_or("")) as i64);
        let mut keys = strings(last.get("anchor_keys"));
        keys.extend(orphan_keys.iter().cloned());
        last.set("anchor_keys", strs(&dedupe(keys)));
        if last.get("anchor_offsets").is_none() {
            last.set("anchor_offsets", PyValue::Dict(Vec::new()));
        }
        if let Some(PyValue::Dict(offsets)) = last.get_mut("anchor_offsets") {
            let mut index = DictIndex::new(offsets);
            for k in &orphan_keys {
                index.set(offsets, k, at.clone());
            }
        }
    }
    if items.is_empty() {
        return Err(Error::NoContent);
    }
    Ok((items, entries))
}

/// `toc_targets`: for each file name the entries name, the fragments they name, each also
/// decoded once.
pub(super) fn toc_fragments(entries: &[TocEntry]) -> HashMap<String, HashSet<String>> {
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    for e in entries {
        let frag = fragment(&e.href);
        if !frag.is_empty() {
            let at = out.entry(normalize(&e.href)).or_default();
            at.insert(frag.to_owned());
            at.insert(unquote(frag));
        }
    }
    out
}

/// `_href_fragment`: what follows the first `#`, or "".
pub(super) fn fragment(href: &str) -> &str {
    href.split_once('#').map_or("", |(_, f)| f)
}

/// [`budget_refusal`] for a scan of all the book's files, charged to `budgets`, one for each
/// of [`Book::files`]: the file whose budget is spent is named; the book's total, when that is
/// what is spent, names none.
pub(super) fn scan_refusal(e: Error, book: &Book, budgets: &[TextBudget]) -> Error {
    let spent = (0..book.files.len()).find(|&i| budgets[i].charged() > MAX_CASCADE_DECLS);
    let i = spent.unwrap_or(0);
    match budgets.get(i) {
        Some(budget) => budget_refusal(e, &book.files[i].href, budget),
        None => e,
    }
}

/// A budget refusal named for what it is: the budget counts the text and styles the
/// converter copies or reads in a file, not only its CSS, which the message the budget gives
/// (`css::Error::Cascade`'s) would say; the book's total, when that is what is spent, is named
/// as the book's. Any other error unchanged.
fn budget_refusal(e: Error, href: &str, budget: &TextBudget) -> Error {
    match e {
        Error::Book(book::Error::TooLarge { .. })
            if budget.book_charged() > MAX_BOOK_TEXT_BUDGET =>
        {
            Error::TooLarge {
                what: format!(
                    "converting this book copies or reads more than {} bytes of its text and \
                     styles",
                    MAX_BOOK_TEXT_BUDGET * TEXT_UNIT
                ),
            }
        }
        Error::Book(book::Error::TooLarge { .. }) if budget.charged() > MAX_CASCADE_DECLS => {
            Error::TooLarge {
                what: format!(
                    "{href}: converting this file copies or reads more than {} bytes of its \
                     text and styles",
                    MAX_CASCADE_DECLS * TEXT_UNIT
                ),
            }
        }
        e => e,
    }
}

/// `"<doc>#<id>"`, charged to the file's budget.
fn charged_key(budget: &TextBudget, doc: &str, id: &str, href: &str) -> Result<String, Error> {
    budget
        .charge(doc.len() + 1 + id.len())
        .map_err(|e| budget_refusal(e.into(), href, budget))?;
    Ok(format!("{doc}#{id}"))
}

/// `_is_calibre_inline_toc`: the `<body>` (XHTML's first, else one in no namespace) has the
/// id Calibre gives the contents page it makes for MOBI output.
fn is_calibre_inline_toc(dom: &Dom) -> bool {
    let root = dom.root();
    let below = || dom.descendants().filter(move |&n| n != root);
    let body = below()
        .find(|&n| dom.qualified(n) == (Some(crate::dom::XHTML_NS), "body"))
        .or_else(|| below().find(|&n| dom.qualified(n) == (None, "body")));
    body.is_some_and(|b| dom.attr(b, "id") == Some("calibre_generated_inline_toc"))
}

/// `_file_writing_mode`'s mode before its check: the first element named `body` (the root
/// itself if none), its resolved `writing-mode`, stripped and lower-cased.
pub(in crate::convert) fn file_writing_mode(
    dom: &Dom,
    resolver: &Resolver,
) -> Result<String, ItemError> {
    let body: NodeId = dom
        .descendants()
        .find(|&n| dom.tag(n) == "body")
        .unwrap_or(dom.root());
    keyword(resolver.resolve(body)?.as_ref(), "writing-mode")
}

/// A list of strings' values.
fn strings(v: Option<&PyValue>) -> Vec<String> {
    v.and_then(PyValue::as_list)
        .unwrap_or(&[])
        .iter()
        .filter_map(|i| i.as_str().map(str::to_owned))
        .collect()
}

/// `_prepend_keys(block, keys)`: `keys` first on the block, its offsets 0; a native table's
/// own keys get them first too.
fn prepend_keys(block: &mut Block, keys: Vec<String>) {
    let mut all = keys.clone();
    all.extend(strings(block.get("anchor_keys")));
    block.set("anchor_keys", strs(&dedupe(all)));
    if block.get("anchor_offsets").is_none() {
        block.set("anchor_offsets", PyValue::Dict(Vec::new()));
    }
    if let Some(PyValue::Dict(offsets)) = block.get_mut("anchor_offsets") {
        let mut at = DictIndex::new(offsets);
        for k in &keys {
            at.set(offsets, k, PyValue::Int(0));
        }
    }
    if let Some(PyValue::Dict(tbl)) = block.get_mut("table") {
        let mut all = keys;
        all.extend(strings(
            tbl.iter()
                .find(|(k, _)| k.as_str() == Some("anchor_keys"))
                .map(|(_, v)| v),
        ));
        dict_set(tbl, "anchor_keys", strs(&dedupe(all)));
    }
}

/// What [`drop_keys`] takes keys off: a block; a block dict in a box in a table cell (as a
/// block: its table and a box's blocks too); a cell paragraph (a box's blocks too).
enum Part<'b> {
    Block(&'b mut Block),
    Dict(&'b mut PyValue),
    Para(&'b mut PyValue),
}

/// `_drop_keys(blocks, keys)`: `keys` off every block, box block, table, row, cell and cell
/// paragraph holding them, however deep the boxes nest (a stack, not recursion).
pub(super) fn drop_keys(blocks: &mut [Block], keys: &HashSet<String>) {
    let mut stack: Vec<Part> = blocks.iter_mut().map(Part::Block).collect();
    while let Some(part) = stack.pop() {
        let (d, block) = match part {
            Part::Block(b) => {
                for key in ["anchor_keys", "anchor_offsets"] {
                    if let Some(v) = b.get_mut(key) {
                        drop_from(v, keys);
                    }
                }
                if b.kind() == Some("box") {
                    if let Some(kids) = b.blocks_mut() {
                        stack.extend(kids.iter_mut().map(Part::Block));
                    }
                } else if let Some(t) = b.get_mut("table") {
                    table_parts(t, keys, &mut stack);
                }
                continue;
            }
            Part::Dict(PyValue::Dict(d)) => (d, true),
            Part::Para(PyValue::Dict(d)) => (d, false),
            Part::Dict(_) | Part::Para(_) => continue,
        };
        let boxed = d
            .iter()
            .any(|(k, v)| k.as_str() == Some("type") && v.as_str() == Some("box"));
        for (k, v) in d.iter_mut() {
            match k.as_str() {
                Some("anchor_keys" | "anchor_offsets") => drop_from(v, keys),
                Some("blocks") if boxed => stack.extend(items(v).map(Part::Dict)),
                // A paragraph's table is not a part kfxgen looks into.
                Some("table") if block => table_parts(v, keys, &mut stack),
                _ => {}
            }
        }
    }
}

/// A table's own keys, its rows' and its cells' taken off; its cells' paragraphs onto
/// `stack`. A table that is no dict, or an empty one, is left.
fn table_parts<'b>(t: &'b mut PyValue, keys: &HashSet<String>, stack: &mut Vec<Part<'b>>) {
    let PyValue::Dict(tbl) = t else {
        return;
    };
    for (k, v) in tbl.iter_mut() {
        match k.as_str() {
            Some("anchor_keys" | "anchor_offsets") => drop_from(v, keys),
            Some("rows") => {
                for row in items(v) {
                    let PyValue::Dict(row) = row else {
                        continue;
                    };
                    for (k, v) in row.iter_mut() {
                        match k.as_str() {
                            Some("anchor_keys" | "anchor_offsets") => drop_from(v, keys),
                            Some("cells") => {
                                for cell in items(v) {
                                    let PyValue::Dict(cell) = cell else {
                                        continue;
                                    };
                                    for (k, v) in cell.iter_mut() {
                                        match k.as_str() {
                                            Some("anchor_keys" | "anchor_offsets") => {
                                                drop_from(v, keys)
                                            }
                                            Some("paragraphs") => {
                                                stack.extend(items(v).map(Part::Para))
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// A list's items, to change in place; none for what is no list.
fn items(v: &mut PyValue) -> impl Iterator<Item = &mut PyValue> {
    match v {
        PyValue::List(items) => Some(items.iter_mut()),
        _ => None,
    }
    .into_iter()
    .flatten()
}

/// `keys` taken out of a list of keys, or out of a dict of offsets.
fn drop_from(v: &mut PyValue, keys: &HashSet<String>) {
    let kept = |k: &PyValue| k.as_str().is_none_or(|k| !keys.contains(k));
    match v {
        PyValue::List(items) => items.retain(kept),
        PyValue::Dict(pairs) => pairs.retain(|(k, _)| kept(k)),
        _ => {}
    }
}

/// `_split_by_writing_mode`: each chapter cut where its blocks' writing mode changes, a block
/// of no mode staying with the one before. The first part keeps the chapter's keys; the
/// others are `{title, text, blocks}` left out of the contents with no title printed. The
/// contents page the title-page step rebuilt has no blocks, so it is left whole (kfxgen also
/// tests its `toc_links`). Each part after the first copies the chapter's title, which
/// kfxgen's parts share: past [`MAX_CONTENT_FILE_BYTES`] of those copies, [`Error::TooLarge`].
pub fn split_by_writing_mode(chapters: Vec<Chapter>) -> Result<Vec<Chapter>, Error> {
    let mut repeated = Repeated::default();
    let mut out = Vec::with_capacity(chapters.len());
    for mut ch in chapters {
        let found = ch
            .fields
            .iter_mut()
            .enumerate()
            .find_map(|(i, (k, v))| match v {
                Field::Blocks(b) if *k == "blocks" => Some((i, std::mem::take(b))),
                _ => None,
            });
        let Some((at, blocks)) = found else {
            out.push(ch);
            continue;
        };
        let mut groups: Vec<(Option<PyValue>, Vec<Block>)> = Vec::new();
        for b in blocks {
            let mode = b
                .get("writing_mode")
                .filter(|m| **m != PyValue::None)
                .cloned();
            match groups.last_mut() {
                Some((m, part)) if mode.is_none() || mode == *m => part.push(b),
                _ => groups.push((mode, vec![b])),
            }
        }
        if groups.len() < 2 {
            ch.fields[at].1 = Field::Blocks(groups.pop().map(|(_, b)| b).unwrap_or_default());
            out.push(ch);
            continue;
        }
        let title = ch.get("title").cloned().unwrap_or_else(|| s(""));
        let mut groups = groups.into_iter();
        if let Some((_, part)) = groups.next() {
            ch.set("text", s(&joined_text(&part)));
            ch.fields[at].1 = Field::Blocks(part);
            out.push(ch);
        }
        for (_, part) in groups {
            repeated.add(title.as_str().map_or(0, str::len))?;
            let text = joined_text(&part);
            out.push(Chapter {
                fields: vec![
                    ("title", Field::Py(title.clone())),
                    ("text", Field::Py(s(&text))),
                    ("blocks", Field::Blocks(part)),
                    ("_omit_from_toc", Field::Py(PyValue::Bool(true))),
                    ("_omit_title_heading", Field::Py(PyValue::Bool(true))),
                ],
            });
        }
    }
    Ok(out)
}

/// The bytes of titles and keys the port copies where kfxgen shares one string among
/// chapters or contents entries (DIVERGENCES, "Titles and keys chapters repeat"), counted
/// before each copy is made.
#[derive(Default)]
pub(super) struct Repeated(u64);

impl Repeated {
    /// Counts `bytes` about to be copied: past [`MAX_CONTENT_FILE_BYTES`] in all,
    /// [`Error::TooLarge`].
    pub(super) fn add(&mut self, bytes: usize) -> Result<(), Error> {
        self.0 = self.0.saturating_add(bytes as u64);
        if self.0 > MAX_CONTENT_FILE_BYTES {
            return Err(Error::TooLarge {
                what: format!(
                    "the contents repeat more than {MAX_CONTENT_FILE_BYTES} bytes of titles and \
                     keys"
                ),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use deckle_kfx::fixtures;
    use deckle_limits::INLINE_PICTURE_RUNS;

    use super::*;

    const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

    /// A book of three files of ten paragraphs each, `last` after the last file's, read as
    /// `convert` reads it.
    fn book_of_paragraphs(dir: &std::path::Path, last: &str) -> Book {
        let mut items = String::new();
        let mut spine = String::new();
        let mut pages = Vec::new();
        for i in 0..3 {
            items += &format!(
                r#"<item id="f{i}" href="f{i}.xhtml" media-type="application/xhtml+xml"/>"#
            );
            spine += &format!(r#"<itemref idref="f{i}"/>"#);
            let mut body = "<p>x</p>".repeat(10);
            if i == 2 {
                body += last;
            }
            pages.push((
                format!("f{i}.xhtml"),
                format!(
                    r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{body}</body></html>"#
                ),
            ));
        }
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
        );
        let mut entries: Vec<(&str, &[u8], u64)> = vec![
            ("mimetype", b"application/epub+zip", 20),
            ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
            ("content.opf", opf.as_bytes(), opf.len() as u64),
        ];
        for (name, page) in &pages {
            entries.push((name, page.as_bytes(), page.len() as u64));
        }
        let path = dir.join("book.epub");
        std::fs::write(&path, fixtures::stored_zip(&entries)).unwrap();
        book::read_book(&path).unwrap()
    }

    /// A pass of more blocks than the book's limit is refused, here at the end of the file that
    /// passes it by one block; one of as many as the limit is not, on either pass, though the
    /// walk enters a comment after its last block. (The limit is set small here; `spine_items`
    /// passes `MAX_BOOK_BLOCKS`.)
    #[test]
    fn a_pass_of_too_many_blocks_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = book_of_paragraphs(dir.path(), "<!--c-->");
        let opf = CalibreOpf::new(&book).unwrap();
        let opts = ConvertOptions::default();
        let mut pass = |max_blocks: usize, keep_nav_listings: bool| {
            let mut serials = Serials::default();
            items_within(
                &mut book,
                &opf,
                &opts,
                &mut serials,
                keep_nav_listings,
                &mut Vec::new(),
                (max_blocks, MAX_BOOK_RUNS),
            )
        };
        // Each pass counts its own blocks: the second is not refused for the first's.
        for keep_nav_listings in [false, true] {
            let (items, _) = pass(30, keep_nav_listings).unwrap();
            assert_eq!(items.iter().map(|i| i.blocks.len()).sum::<usize>(), 30);
            match pass(29, keep_nav_listings) {
                Err(Error::TooLarge { what }) => {
                    assert_eq!(
                        what,
                        "this book has more than 29 paragraphs and other blocks"
                    )
                }
                got => panic!("{got:?}"),
            }
        }
    }

    /// A native table's cells count as blocks: 30 paragraphs, a table block and its 1,000
    /// cells convert under a limit of 1,031 and are refused under 1,030.
    #[test]
    fn a_native_tables_cells_count_as_blocks() {
        let table = format!(
            "<table>{}</table>",
            format!("<tr>{}</tr>", "<td>w</td>".repeat(20)).repeat(50)
        );
        let dir = tempfile::tempdir().unwrap();
        let mut book = book_of_paragraphs(dir.path(), &table);
        let opf = CalibreOpf::new(&book).unwrap();
        let opts = ConvertOptions::default();
        let mut pass = |max_blocks: usize| {
            items_within(
                &mut book,
                &opf,
                &opts,
                &mut Serials::default(),
                false,
                &mut Vec::new(),
                (max_blocks, MAX_BOOK_RUNS),
            )
        };
        let (items, _) = pass(1_031).unwrap();
        let blocks = items.iter().flat_map(|i| &i.blocks);
        assert_eq!(blocks.clone().count(), 31);
        assert_eq!(blocks.map(Block::cells).sum::<usize>(), 1_000);
        match pass(1_030) {
            Err(Error::TooLarge { what }) => assert_eq!(
                what,
                "this book has more than 1030 paragraphs and other blocks"
            ),
            got => panic!("{got:?}"),
        }
    }

    /// One `<svg>` of 1,000 pictures, or of 1,000 texts, in a file with 10 blocks left is
    /// refused at its second picture or text, having made 11 blocks in that file (31 in the
    /// pass).
    #[test]
    fn a_pass_of_too_many_blocks_is_refused_inside_an_svg() {
        for inside in [
            r#"<image xlink:href="a.png"/>"#.repeat(1_000),
            "<text>x</text>".repeat(1_000),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">{inside}</svg>"#
            );
            let mut book = book_of_paragraphs(dir.path(), &svg);
            let opf = CalibreOpf::new(&book).unwrap();
            let mut serials = Serials::default();
            crate::convert::blocks::BLOCKS_MADE.with(|n| n.set(0));
            let got = items_within(
                &mut book,
                &opf,
                &ConvertOptions::default(),
                &mut serials,
                false,
                &mut Vec::new(),
                (30, MAX_BOOK_RUNS),
            );
            let made = crate::convert::blocks::BLOCKS_MADE.with(std::cell::Cell::get);
            assert!(
                matches!(&got, Err(Error::TooLarge { what }) if what.contains("more than 30 paragraphs")),
                "{got:?}"
            );
            assert!(made <= 31, "{made} blocks made");
        }
    }

    /// A pass is refused inside the file that passes its limit, at the first element it enters
    /// past it: the math (which the port refuses as `Unsupported`) right after the block that
    /// passes it.
    #[test]
    fn a_pass_of_too_many_blocks_is_refused_inside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = book_of_paragraphs(dir.path(), "<p><math/></p>");
        let opf = CalibreOpf::new(&book).unwrap();
        let mut serials = Serials::default();
        let got = items_within(
            &mut book,
            &opf,
            &ConvertOptions::default(),
            &mut serials,
            false,
            &mut Vec::new(),
            (29, MAX_BOOK_RUNS),
        );
        match got {
            Err(Error::TooLarge { what }) => {
                assert_eq!(
                    what,
                    "this book has more than 29 paragraphs and other blocks"
                )
            }
            got => panic!("{got:?}"),
        }
    }

    /// The run units of the blocks of one pass over the book of [`book_of_paragraphs`] with
    /// `last`.
    fn run_units_of(dir: &std::path::Path, last: &str) -> usize {
        let mut book = book_of_paragraphs(dir, last);
        let opf = CalibreOpf::new(&book).unwrap();
        let mut serials = Serials::default();
        let (items, _) = items_within(
            &mut book,
            &opf,
            &ConvertOptions::default(),
            &mut serials,
            false,
            &mut Vec::new(),
            (MAX_BOOK_BLOCKS, MAX_BOOK_RUNS),
        )
        .unwrap();
        let mut targets = HashSet::new();
        let runs: usize = (items.iter().flat_map(|i| &i.blocks))
            .map(|b| b.run_units(&mut targets))
            .sum();
        runs + targets.len() * LINK_TARGET_RUNS
    }

    /// A note marker counts as 3 runs, the same link without `epub:type="noteref"` as 1.
    #[test]
    fn a_note_marker_counts_as_three_runs() {
        let dir = tempfile::tempdir().unwrap();
        let page = |kind: &str| {
            format!(
                r##"<p>a <a xmlns:epub="http://www.idpf.org/2007/ops" {kind} href="#n1">1</a> b</p><aside xmlns:epub="http://www.idpf.org/2007/ops" epub:type="footnote" id="n1"><p>N</p></aside>"##
            )
        };
        let marker = run_units_of(dir.path(), &page(r#"epub:type="noteref""#));
        let link = run_units_of(dir.path(), &page(""));
        assert_eq!(marker, link + 2);
    }

    /// A picture among words counts [`INLINE_PICTURE_RUNS`] each; a picture alone in its
    /// paragraph, made as a block of its own, counts none.
    #[test]
    fn a_picture_among_words_counts_its_weight() {
        let dir = tempfile::tempdir().unwrap();
        let img = r#"<img src="p.png" alt=""/>"#;
        let words = run_units_of(dir.path(), "<p>a b</p>");
        let among = run_units_of(dir.path(), &format!("<p>a {img} b {img}</p>"));
        assert_eq!(among, words + 2 * INLINE_PICTURE_RUNS);
        let alone = run_units_of(dir.path(), &format!("<p>{img}</p>"));
        assert_eq!(alone, words);
    }

    /// Each place links lead to counts once: two links to one id count a unit less than two
    /// links to two.
    #[test]
    fn a_link_target_counts_once() {
        let dir = tempfile::tempdir().unwrap();
        let page = |second: &str| {
            format!(
                r##"<p><a href="#a">1</a> <a href="#{second}">2</a></p><p id="a">A</p><p id="b">B</p>"##
            )
        };
        let one = run_units_of(dir.path(), &page("a"));
        let two = run_units_of(dir.path(), &page("b"));
        assert_eq!(two, one + LINK_TARGET_RUNS);
    }

    /// A pass whose blocks hold more runs than the book's limit is refused at the end of the
    /// file that passes it; one of as many as the limit is not, on either pass. A table's
    /// cells count their runs. (The limit is set small here; `spine_items` passes
    /// `MAX_BOOK_RUNS`.)
    #[test]
    fn a_pass_of_too_many_runs_is_refused() {
        let styled = r#"<p>a <i>b</i> c <b>d</b> <a href="f0.xhtml">e</a></p>"#;
        let cell = r#"<table><tr><td><p><i>x</i> y <b>z</b></p></td></tr></table>"#;
        let dir = tempfile::tempdir().unwrap();
        let runs = |last: &str| run_units_of(dir.path(), last);
        let plain = runs(styled);
        let total = runs(&format!("{styled}{cell}"));
        assert!(total > plain, "a cell's runs: {plain} then {total}");

        let mut book = book_of_paragraphs(dir.path(), &format!("{styled}{cell}"));
        let opf = CalibreOpf::new(&book).unwrap();
        let opts = ConvertOptions::default();
        let mut pass = |max_runs: usize, keep_nav_listings: bool| {
            let mut serials = Serials::default();
            items_within(
                &mut book,
                &opf,
                &opts,
                &mut serials,
                keep_nav_listings,
                &mut Vec::new(),
                (MAX_BOOK_BLOCKS, max_runs),
            )
        };
        for keep_nav_listings in [false, true] {
            pass(total, keep_nav_listings).unwrap();
            match pass(total - 1, keep_nav_listings) {
                Err(Error::TooLarge { what }) => assert_eq!(
                    what,
                    "this book has more styled parts and notes than the built-in converter \
                     takes"
                ),
                got => panic!("{got:?}"),
            }
        }
    }
}
