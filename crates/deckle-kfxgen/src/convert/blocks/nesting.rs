// SPDX-License-Identifier: GPL-3.0-only
//! kfxgen's `_flatten_deep_nesting` (`converter.py`, at kfxgen `3641f3d`): in a spine file
//! nested more than 200 levels deep, the plain wrappers more than 100 levels deep that are
//! their parent's only content and hold no words of their own are unwrapped before the walk,
//! so kfxgen's recursive walk keeps the file. kfxgen changes the file's tree for good: the
//! walk, a second pass and the footnote scan all read it unwrapped, so the port changes
//! [`File::dom`] too.

use std::collections::HashMap;

use super::rules::css_border;
use crate::book::File;
use crate::convert::inline::{is_non_rendered, keyword, text_of};
use crate::convert::{ItemError, Resolver, TextBudget};
use crate::css::{DEFAULT_PROFILE, TEXT_UNIT};
use crate::dom::{Dom, NodeId};
use crate::generate::py;

/// `_NEST_FLATTEN_PAST`: a file nested deeper than this (the root at 0) is unwrapped.
const FLATTEN_PAST: usize = 200;

/// `_NEST_LIMIT`: the depth past which plain wrappers are unwrapped.
pub(in crate::convert) const NEST_LIMIT: usize = 100;

/// `_NEST_WRAPPERS`, by local name in any namespace.
const WRAPPERS: [&str; 19] = [
    "div",
    "span",
    "section",
    "article",
    "aside",
    "main",
    "header",
    "footer",
    "nav",
    "blockquote",
    "center",
    "font",
    "b",
    "i",
    "em",
    "strong",
    "u",
    "small",
    "big",
];

/// `_SIDES`.
const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

/// `_flatten_deep_nesting(item.data, log, href, resolver)` on `file`: its plain wrappers past
/// [`NEST_LIMIT`] unwrapped in kfxgen's order, when it is nested more than 200 levels deep.
/// Some((deepest, unwrapped)) for kfxgen's warning when it unwrapped any. A style kfxgen
/// raises on (a border colour, a fill) is [`ItemError::Raised`], the wrappers decided before
/// it unwrapped, as kfxgen leaves them; past the file's budget, [`ItemError::Error`].
///
/// Each element below the depth-100 ones is charged a unit before it is looked at, and each
/// unwrap the nodes it moves and renumbers and the text it copies. The look at every element
/// for the file's depth is not charged: each file has it on each pass, once per element.
pub fn flatten_deep_nesting(
    file: &mut File,
    budget: &TextBudget,
) -> Result<Option<(usize, usize)>, ItemError> {
    let dom = &file.dom;
    // kfxgen's own stack, popped as it pops it: the depth-100 elements in its order, which a
    // raise makes count (those after it stay as they are).
    let (mut deep, mut stack, mut deepest) = (Vec::new(), vec![(dom.root(), 0)], 0);
    while let Some((n, depth)) = stack.pop() {
        deepest = usize::max(deepest, depth);
        if depth == NEST_LIMIT {
            deep.push(n);
        }
        stack.extend(dom.child_elements(n).map(|c| (c, depth + 1)));
    }
    if deepest <= FLATTEN_PAST {
        return Ok(None);
    }
    let mut gone = Vec::new();
    let decided = {
        let resolver = Resolver::new(file, &DEFAULT_PROFILE, budget);
        decide(&resolver, &file.dom, &deep, budget, &mut gone)
    };
    let dom = &mut file.dom;
    for (i, &n) in gone.iter().enumerate() {
        let moved = dom.children(n).len() + 1;
        let renumbered = dom.parent(n).map_or(0, |p| dom.children(p).len());
        let id = dom.attr(n, "id").map_or(0, str::len);
        let text = dom.text(n).len() + dom.tail(n).len() + id;
        if let Err(e) = budget.charge(TEXT_UNIT.saturating_mul(moved + renumbered) + text) {
            for &m in &gone[i..] {
                dom.pass_over(m, false);
            }
            return Err(e.into());
        }
        dom.unwrap(n);
    }
    decided?;
    Ok((!gone.is_empty()).then_some((deepest, gone.len())))
}

/// The wrappers kfxgen unwraps below each of `deep`, in its order, into `gone`, each marked
/// [`Dom::pass_over`] as it is decided, so `resolver` reads the next through the parents
/// kfxgen leaves. Python reads the tree it changes as it goes; here, what it reads is worked
/// out from the tree as it was: an element's own children, words and tails are untouched until
/// it is unwrapped, a parent's words stay as they were (only white space moves), and how many
/// elements a parent holds is counted as kfxgen's unwrapping changes it.
fn decide(
    resolver: &Resolver,
    dom: &Dom,
    deep: &[NodeId],
    budget: &TextBudget,
    gone: &mut Vec<NodeId>,
) -> Result<(), ItemError> {
    // `bare(elem)` of each element asked, and the elements each parent holds now.
    let mut bare: HashMap<NodeId, bool> = HashMap::new();
    let mut holds: HashMap<NodeId, usize> = HashMap::new();
    let mut is_bare = |n: NodeId| -> Result<bool, ItemError> {
        if let Some(&b) = bare.get(&n) {
            return Ok(b);
        }
        budget.charge(TEXT_UNIT.saturating_mul(dom.children(n).len()))?;
        let b = py::strip(dom.text(n)).is_empty()
            && (dom.children(n).iter()).all(|&c| py::strip(dom.tail(c)).is_empty());
        bare.insert(n, b);
        Ok(b)
    };
    for &top in deep {
        // `list(top.iter())[1:]`: nothing below `top` moves until all are decided.
        for elem in dom.subtree(top).skip(1) {
            budget.charge(TEXT_UNIT)?;
            if dom.is_comment(elem)
                || !WRAPPERS.contains(&dom.tag(elem))
                || dom.element_count(elem) == 0
                || !is_bare(elem)?
            {
                continue;
            }
            let Some(parent) = dom.parent(elem) else {
                continue;
            };
            let held = *holds
                .entry(parent)
                .or_insert_with(|| dom.element_count(parent));
            if !is_bare(parent)? || held != 1 || own_look(resolver, dom, elem)? {
                continue;
            }
            // Its elements, and an `<a>` for its id, take its place.
            let id = dom.attr(elem, "id").is_some_and(|id| !id.is_empty());
            holds.insert(parent, dom.element_count(elem) + usize::from(id));
            dom.pass_over(elem, true);
            gone.push(elem);
        }
    }
    Ok(())
}

/// `own_look(elem)`: hidden (`_is_hidden`), or a margin, border or fill of its own. The
/// resolver gives no `padding-*` key, so kfxgen reads no padding here. Where kfxgen's
/// resolver catches an exception (None), the style is `{}`.
fn own_look(resolver: &Resolver, dom: &Dom, n: NodeId) -> Result<bool, ItemError> {
    if is_non_rendered(dom, n) {
        return Ok(true);
    }
    let css = resolver.resolve(n)?;
    if keyword(css.as_ref(), "display")? == "none" {
        return Ok(true);
    }
    let Some(css) = css else {
        return Ok(false);
    };
    for side in SIDES {
        for prop in ["margin", "padding"] {
            if is_box_length(&text_of(css.get(&format!("{prop}-{side}"))?)) {
                return Ok(true);
            }
        }
    }
    Ok(css_border(Some(&css))?.is_some()
        || resolver
            .box_background(n)?
            .map_err(ItemError::Raised)?
            .is_some())
}

/// A margin `own_look` keeps a wrapper for: `value` stripped is not empty, and does not start
/// with what `re.match(r"[-+]?[\d.]+", value)` and `number()` read as 0 (`\d` a digit of any
/// script, as `float()` reads it).
fn is_box_length(value: &str) -> bool {
    let value = py::strip(value);
    let rest = value.strip_prefix(['-', '+']).unwrap_or(value);
    let len = rest
        .char_indices()
        .find(|&(_, c)| c != '.' && py::digit_value(c).is_none())
        .map_or(rest.len(), |(i, _)| i);
    !value.is_empty()
        && !(len > 0 && py::py_float(&value[..value.len() - rest.len() + len]) == Some(0.0))
}

#[cfg(test)]
mod tests {
    use super::is_box_length;
    use crate::generate::py;

    /// kfxgen 3641f3d's `own_look` margin test and `bare`'s `(text or "").strip()`, run in
    /// Python on each (the README's text patterns, and a 400-digit number).
    #[test]
    fn margins_and_words_read_as_kfxgen_reads_them() {
        let nines = "9".repeat(400);
        let zeros = "0".repeat(400);
        // (value, a box, no words)
        let cases = [
            ("0", false, false),
            ("0px", false, false),
            ("-0.0em", false, false),
            ("+.0", false, false),
            ("0.", false, false),
            ("00auto", false, false),
            ("\u{663}\u{660}", true, false),
            ("\u{660}px", false, false),
            ("\u{ff10}", false, false),
            ("\u{ff13}", true, false),
            ("0_0", false, false),
            ("1_0", true, false),
            ("0.0.0", true, false),
            (".", true, false),
            ("-", true, false),
            ("auto", true, false),
            ("2em", true, false),
            ("1\u{131}n", true, false),
            ("0\u{131}n", false, false),
            ("0\u{130}n", false, false),
            ("\u{212a}", true, false),
            ("\u{3c2}", true, false),
            ("\u{a0}0\u{a0}", false, false),
            ("\u{2028}0\u{2028}", false, false),
            ("\u{1c}0\u{1f}", false, false),
            ("\u{1d}", false, true),
            ("\u{200d}", true, false),
            ("0\u{200d}", false, false),
            ("\u{200d}0", true, false),
            ("", false, true),
            (" ", false, true),
            ("\u{a0}", false, true),
            ("\u{2028}", false, true),
            ("\u{1c}\u{1d}\u{1e}\u{1f}", false, true),
            ("1e5", true, false),
            ("0e5", false, false),
            (&nines, true, false),
            (&zeros, false, false),
        ];
        for (value, boxed, bare) in cases {
            assert_eq!(is_box_length(value), boxed, "{value:?}");
            assert_eq!(py::strip(value).is_empty(), bare, "{value:?}");
        }
    }
}
