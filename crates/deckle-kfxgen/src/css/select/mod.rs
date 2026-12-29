// SPDX-License-Identifier: GPL-3.0-only
//! Selector matching as calibre 9.21's engine, kgcss 1.5.0's `Select` (native code, quirks
//! mode), does it for the Stylizer, departures from the CSS specification included. kgcss's
//! source is not in calibre's; what it does was probed (`tests/it/css_select.rs` and its data
//! files, the Task 1e-1 report).
//!
//! The Stylizer hands each rule's selector, as kgcss read it from the sheet, to
//! `Select(tree, ignore_inappropriate_pseudo_classes=True, quirks_mode=True)`, and skips the rule
//! when it raises `SelectorError`. [`parse_selector`] reads the rule's text (`tokens.rs`,
//! `parse.rs`), refuses what `Select` refuses ([`Parsed::Dropped`]), and works out kgcss's
//! specificity and the pseudo-class the Stylizer stores the rule under (`compile.rs`).
//! [`select`] then evaluates it (`eval.rs`): compound by compound, a combinator mapping one set
//! of elements to the next, `:has()` from right to left, over a [`DocIndex`] of the document
//! built once (`index.rs`).
//!
//! kgcss's departures, each ported where its rule is: element and attribute names match ASCII
//! case-insensitively and namespaces are ignored; class and id names match ASCII
//! case-insensitively, read from the first attribute of that local name, a class list split on
//! ASCII white space; `:hover`, `::before` and the rest of `INAPPROPRIATE_PSEUDO_CLASSES` match
//! every element; `:lang()` reads `xml:lang` before `lang`, and an empty one is no language;
//! structural pseudo-classes count elements only and take the root as the first and only child.
//!
//! Hostile input: a selector longer than [`MAX_SELECTOR_BYTES`] is dropped unread; the reading
//! is iterative but for selector lists, which stop at `MAX_NESTING` levels; a selector of more
//! than [`MAX_PARTS`] parts is dropped. Evaluation starts each compound from the smallest set
//! of the index that holds its matches (a name, class or id), and moves through a combinator
//! from the elements already matched, never searching per element; every element tested is
//! charged to the document's [`DocIndex`], and past
//! [`deckle_limits::MAX_SELECTOR_WORK`] [`select`] gives [`TooLarge`]. Where the port and
//! Calibre differ on purpose, `DIVERGENCES.md` says so.

mod compile;
mod eval;
mod index;
mod parse;
mod tokens;

use std::fmt;
use std::sync::Arc;

use deckle_limits::MAX_SELECTOR_WORK;

use crate::dom::{Dom, NodeId};
use compile::{Builder, Compiled, stored_under};
pub use index::DocIndex;
use parse::{Reader, Spec, ZERO, spec_complex};
use tokens::{Stream, tokenize};

/// The most parts of compound selectors one selector holds (type, id, class, attribute and
/// pseudo-class selectors and pseudo-elements, as written, those inside `:is()`, `:not()`,
/// `:has()` and `of` included); past it the selector is [`Parsed::Dropped`]
/// (`DIVERGENCES.md`). Matching costs at most this many tests per element.
const MAX_PARTS: usize = 256;

/// The longest selector text read, in bytes; a longer one is [`Parsed::Dropped`] before it is
/// read (`DIVERGENCES.md`).
pub const MAX_SELECTOR_BYTES: usize = 64 * 1024;

/// A selector read and checked as kgcss's `Select` reads it, ready to match.
#[derive(Clone)]
pub struct Selector(Arc<Compiled>);

impl fmt::Debug for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Selector").field(&self.0.text).finish()
    }
}

/// What [`parse_selector`] makes of a selector.
#[derive(Debug, Clone)]
pub enum Parsed {
    Ok {
        selector: Selector,
        /// The pseudo-class the Stylizer stores the rule's declarations under instead of the
        /// element's own (`inappropriate_pseudo`): the first of `INAPPROPRIATE_PSEUDO_CLASSES`
        /// in the selector, in lower case.
        pseudo: Option<&'static str>,
        /// kgcss's `Selector.specificity`: (ids, classes, types). For a list, which the sheet
        /// never hands over (each selector of a rule's list is its own rule), the largest.
        specificity: (u32, u32, u32),
    },
    /// kgcss's `Select` raises `SelectorError` for it, and the Stylizer skips the rule.
    Dropped,
}

/// Matching one document's selectors took more than [`MAX_SELECTOR_WORK`] element tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("matching this book file's CSS selectors takes more than {MAX_SELECTOR_WORK} steps")]
pub struct TooLarge;

/// Reads `text`, a selector (or a list) as the sheet writes it.
pub fn parse_selector(text: &str) -> Parsed {
    if text.len() > MAX_SELECTOR_BYTES {
        return Parsed::Dropped;
    }
    match read(text) {
        Ok((compiled, specificity, pseudo)) => Parsed::Ok {
            selector: Selector(Arc::new(compiled)),
            pseudo,
            specificity,
        },
        Err(_) => Parsed::Dropped,
    }
}

/// The elements `sel` matches, in document order. `index` is `dom`'s, and is charged for the
/// work; once the work of all calls with it passes [`MAX_SELECTOR_WORK`], this and every later
/// call give [`TooLarge`].
pub fn select(sel: &Selector, dom: &Dom, index: &DocIndex) -> Result<Vec<NodeId>, TooLarge> {
    eval::select(&sel.0, dom, index)
}

/// The specificity of a selector [`parse_selector`] drops, where kgcss reads it and only
/// `Select` refuses it (`::marker`, `:foo`): the Stylizer still sorts the rule by it. `None`
/// for a selector that does not read, which kgcss sorts as (0, 0, 0).
pub(crate) fn dropped_specificity(text: &str) -> Option<(u32, u32, u32)> {
    if text.len() > MAX_SELECTOR_BYTES {
        return None;
    }
    let toks = tokenize(text).ok()?;
    let selectors = reader().group(&mut Stream::new(&toks)).ok()?;
    Some(specificity_of(&selectors))
}

fn reader() -> Reader {
    Reader {
        parts: 0,
        in_has: false,
    }
}

fn specificity_of(selectors: &[parse::Complex]) -> Spec {
    selectors.iter().map(spec_complex).max().unwrap_or(ZERO)
}

fn read(text: &str) -> Result<(Compiled, Spec, Option<&'static str>), Fail> {
    let toks = tokenize(text)?;
    let selectors = reader().group(&mut Stream::new(&toks))?;
    let specificity = specificity_of(&selectors);
    let compiled = Builder::compile(text, &selectors)?;
    Ok((compiled, specificity, stored_under(&selectors)))
}

/// Why a selector is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
    /// kgcss's `SelectorError`, which leaves out a branch of `:is()` or `:where()` and else
    /// makes the Stylizer skip the rule.
    Invalid,
    /// Not forgiven: one of the port's limits passed (`MAX_PARTS`).
    Hard,
}
