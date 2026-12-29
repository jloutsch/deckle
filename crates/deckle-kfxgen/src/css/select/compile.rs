// SPDX-License-Identifier: GPL-3.0-only
//! What kgcss's `Select` makes of a parsed selector (probed in calibre 9.21): each compound as
//! the tests an element passes, the pseudo-classes it knows, and the pseudo-class name the
//! Stylizer stores a rule under ([`stored_under`]).

use super::Fail;
use super::eval::VALUE_UNIT;
use super::parse::{AttrOp, Comb, Complex, Compound, Simple};
use super::tokens::is_ws;

/// `INAPPROPRIATE_PSEUDO_CLASSES`: with `ignore_inappropriate_pseudo_classes`, they match every
/// element, as pseudo-classes and as pseudo-elements (`:hover`, `::hover`).
const INAPPROPRIATE: [&str; 16] = [
    "active",
    "after",
    "disabled",
    "visited",
    "link",
    "before",
    "focus",
    "first-letter",
    "enabled",
    "first-line",
    "hover",
    "checked",
    "target",
    "focus-within",
    "focus-visible",
    "target-within",
];

/// What a compound asks of an element besides names and attributes ([`Test::Filter`]).
#[derive(Debug)]
pub(super) enum Filter {
    All,
    /// `:any-link`.
    AnyLink,
    /// `:lang()`: the language ranges, any of which the element's language is in
    /// ([`lang_matches`]), and their [`lang_steps`] together, charged for each element tested.
    Lang {
        ranges: Vec<String>,
        steps: u64,
    },
    /// `:nth-child()`, `:first-child` and the like: the position among the element's siblings
    /// (or those of its type, or those in the `of` list), from the end for `last`.
    Nth {
        last: bool,
        of_type: bool,
        a: i128,
        b: i128,
        of: Option<usize>,
    },
    /// `:only-child`, `:only-of-type`.
    Only {
        of_type: bool,
    },
    /// In the elements a list matches (`:is()`).
    In(usize),
    /// Not in them (`:not()`).
    NotIn(usize),
    /// An anchor of a `:has()`.
    Has(usize),
}

/// What a pseudo-class name stands for.
enum PseudoFn {
    Root,
    Empty,
    Filter(Filter),
}

/// The pseudo-classes of no arguments kgcss knows, by name in ASCII lower case; any other is
/// "not supported" (probed in calibre 9.21: `:defined`, `:read-only`, `:first_child` and
/// `:matches` among them).
fn pseudo_fn(name: &str) -> Result<PseudoFn, Fail> {
    let nth = |last, of_type| {
        Ok(PseudoFn::Filter(Filter::Nth {
            last,
            of_type,
            a: 0,
            b: 1,
            of: None,
        }))
    };
    match name {
        "root" | "scope" => Ok(PseudoFn::Root),
        "empty" => Ok(PseudoFn::Empty),
        "any-link" => Ok(PseudoFn::Filter(Filter::AnyLink)),
        "first-child" => nth(false, false),
        "last-child" => nth(true, false),
        "first-of-type" => nth(false, true),
        "last-of-type" => nth(true, true),
        "only-child" => Ok(PseudoFn::Filter(Filter::Only { of_type: false })),
        "only-of-type" => Ok(PseudoFn::Filter(Filter::Only { of_type: true })),
        _ if INAPPROPRIATE.contains(&name) => Ok(PseudoFn::Filter(Filter::All)),
        _ => Err(Fail::Invalid),
    }
}

/// One test of a compound.
#[derive(Debug)]
pub(super) enum Test {
    /// The element's name, its namespace dropped when the root has one, in ASCII lower case.
    Type(String),
    /// The whole `id`, in ASCII lower case.
    Id(String),
    /// One of the `class` names, in ASCII lower case.
    Class(String),
    Attr(AttrTest),
    /// `:root`, `:scope`.
    Root,
    /// `:empty`.
    Empty,
    /// An attribute selector no element's value can match, worked out once.
    Never,
    /// [`Compiled::filters`]`[i]`.
    Filter(usize),
}

/// An attribute selector with its value prepared once.
#[derive(Debug)]
pub(super) struct AttrTest {
    /// In ASCII lower case.
    pub(super) name: String,
    pub(super) op: AttrMatch,
    /// In ASCII lower case when `ci`.
    pub(super) value: String,
    /// The `i` flag: values compared ASCII case-insensitively.
    pub(super) ci: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AttrMatch {
    Exists,
    Equal,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Substring,
}

/// The selector ready to evaluate: its compounds' tests, how they chain, and what their
/// filters stand for.
pub(super) struct Compiled {
    pub(super) text: String,
    /// Compound selectors: the tests an element passes to match.
    pub(super) compounds: Vec<Vec<Test>>,
    /// Complex selectors: compound indexes, each with the combinator before it.
    pub(super) complexes: Vec<Vec<(Comb, usize)>>,
    /// Selector lists: complex selector indexes.
    pub(super) lists: Vec<Vec<usize>>,
    /// `:has()` lists: each relative selector's compounds from right to left, with the
    /// combinator to the left of each.
    pub(super) has: Vec<Vec<Vec<(Comb, usize)>>>,
    pub(super) filters: Vec<Filter>,
    /// The list [`super::select`] matches.
    pub(super) top: usize,
}

#[derive(Default)]
pub(super) struct Builder {
    compounds: Vec<Vec<Test>>,
    complexes: Vec<Vec<(Comb, usize)>>,
    lists: Vec<Vec<usize>>,
    has: Vec<Vec<Vec<(Comb, usize)>>>,
    filters: Vec<Filter>,
}

impl Builder {
    pub(super) fn compile(text: &str, selectors: &[Complex]) -> Result<Compiled, Fail> {
        let mut b = Builder::default();
        let mut top = Vec::new();
        for tree in selectors {
            top.push(b.complex(tree)?);
        }
        let top = b.list(top);
        Ok(Compiled {
            text: text.to_owned(),
            compounds: b.compounds,
            complexes: b.complexes,
            lists: b.lists,
            has: b.has,
            filters: b.filters,
            top,
        })
    }

    fn list(&mut self, complexes: Vec<usize>) -> usize {
        self.lists.push(complexes);
        self.lists.len() - 1
    }

    fn filter(&mut self, f: Filter, out: &mut Vec<Test>) {
        self.filters.push(f);
        out.push(Test::Filter(self.filters.len() - 1));
    }

    fn pseudo(&mut self, p: PseudoFn, out: &mut Vec<Test>) {
        match p {
            PseudoFn::Root => out.push(Test::Root),
            PseudoFn::Empty => out.push(Test::Empty),
            PseudoFn::Filter(f) => self.filter(f, out),
        }
    }

    fn complex(&mut self, tree: &Complex) -> Result<usize, Fail> {
        let mut parts = Vec::with_capacity(tree.0.len());
        for (comb, compound) in &tree.0 {
            parts.push((*comb, self.compound(compound)?));
        }
        self.complexes.push(parts);
        Ok(self.complexes.len() - 1)
    }

    fn strict_list(&mut self, list: &[Complex]) -> Result<usize, Fail> {
        let mut ids = Vec::with_capacity(list.len());
        for tree in list {
            ids.push(self.complex(tree)?);
        }
        Ok(self.list(ids))
    }

    /// One compound: every part is tested, `:root` and `:scope` among them (kgcss; calibre
    /// 9.18's css_selectors skipped what came before them).
    fn compound(&mut self, c: &Compound) -> Result<usize, Fail> {
        let mut tests = Vec::new();
        for s in &c.0 {
            self.simple(s, &mut tests)?;
        }
        self.compounds.push(tests);
        Ok(self.compounds.len() - 1)
    }

    fn simple(&mut self, s: &Simple, out: &mut Vec<Test>) -> Result<(), Fail> {
        match s {
            Simple::Type(None) => {}
            Simple::Type(Some(name)) => out.push(Test::Type(name.to_ascii_lowercase())),
            Simple::Id(id) => out.push(Test::Id(id.to_ascii_lowercase())),
            Simple::Class(class) => out.push(Test::Class(class.to_ascii_lowercase())),
            Simple::Attr {
                name,
                op,
                value,
                flag,
            } => {
                let ci = flag.as_deref() == Some("i");
                let op = match op {
                    AttrOp::Exists => AttrMatch::Exists,
                    AttrOp::Equal => AttrMatch::Equal,
                    AttrOp::Includes => AttrMatch::Includes,
                    AttrOp::Dash => AttrMatch::Dash,
                    AttrOp::Prefix => AttrMatch::Prefix,
                    AttrOp::Suffix => AttrMatch::Suffix,
                    AttrOp::Substring => AttrMatch::Substring,
                };
                // `~=` takes no value with white space or empty, `^=`, `$=` and `*=` no empty
                // one; `|=""` takes an empty value or one starting with `-` (probed in calibre
                // 9.21; css_selectors took nothing).
                let never = match op {
                    AttrMatch::Exists | AttrMatch::Equal | AttrMatch::Dash => false,
                    AttrMatch::Includes => value.is_empty() || value.contains(is_ws),
                    _ => value.is_empty(),
                };
                if never {
                    out.push(Test::Never);
                } else {
                    out.push(Test::Attr(AttrTest {
                        name: name.to_ascii_lowercase(),
                        op,
                        value: if ci {
                            value.to_ascii_lowercase()
                        } else {
                            value.clone()
                        },
                        ci,
                    }));
                }
            }
            Simple::Pseudo(name) => self.pseudo(pseudo_fn(name)?, out),
            // A pseudo-element of `INAPPROPRIATE_PSEUDO_CLASSES` matches every element; any
            // other is refused ("The pseudo-element ::marker is not supported").
            Simple::PseudoElement(Some(name)) if INAPPROPRIATE.contains(&name.as_str()) => {}
            Simple::PseudoElement(_) => return Err(Fail::Invalid),
            Simple::Not(list) => {
                let l = self.strict_list(list)?;
                self.filter(Filter::NotIn(l), out);
            }
            // A branch kgcss refuses at matching (`:foo`) matches nothing.
            Simple::Matching { list, .. } => {
                let mut ids = Vec::new();
                for tree in list {
                    match self.complex(tree) {
                        Ok(id) => ids.push(id),
                        Err(Fail::Invalid) => {}
                        Err(e) => return Err(e),
                    }
                }
                if ids.is_empty() {
                    out.push(Test::Never);
                } else {
                    let l = self.list(ids);
                    self.filter(Filter::In(l), out);
                }
            }
            Simple::Has(list) => {
                let mut rels = Vec::with_capacity(list.len());
                for (comb, tree) in list {
                    // Right to left, each compound with the combinator to its left; the first
                    // with the relative selector's own.
                    let mut rel = Vec::with_capacity(tree.0.len());
                    for (i, (c, compound)) in tree.0.iter().enumerate().rev() {
                        let left = if i == 0 { *comb } else { *c };
                        rel.push((left, self.compound(compound)?));
                    }
                    rels.push(rel);
                }
                self.has.push(rels);
                self.filter(Filter::Has(self.has.len() - 1), out);
            }
            Simple::Nth {
                last,
                of_type,
                a,
                b,
                of,
            } => {
                let of = match of {
                    Some(list) => Some(self.strict_list(list)?),
                    None => None,
                };
                let f = Filter::Nth {
                    last: *last,
                    of_type: *of_type,
                    a: i128::from(*a),
                    b: i128::from(*b),
                    of,
                };
                self.filter(f, out);
            }
            Simple::Lang(ranges) => {
                let steps = ranges.iter().map(|r| lang_steps(r)).sum();
                let ranges = ranges.clone();
                self.filter(Filter::Lang { ranges, steps }, out);
            }
            // "The pseudo-class :foo() is not supported"
            Simple::Function => return Err(Fail::Invalid),
        }
        Ok(())
    }
}

/// A class list or a `~=` value split on ASCII white space, as kgcss splits them (probed in
/// calibre 9.21: U+00A0, U+0085, U+2003 and U+2028 do not split; css_selectors split on
/// Python's white space).
pub(super) fn ascii_split(s: &str) -> impl Iterator<Item = &str> {
    s.split(is_ws).filter(|t| !t.is_empty())
}

/// Whether position `num` (from 1) is `a`n + `b` for some n ≥ 0.
pub(super) fn nth_ok(a: i128, b: i128, num: i128) -> bool {
    if a == 0 {
        return num == b;
    }
    let diff = num - b;
    diff % a == 0 && diff / a >= 0
}

/// The steps of [`lang_matches`] a language tag or range costs: a subtag each, which the test
/// moves through at most once, and a step for each 64 bytes, which it splits and compares.
pub(super) fn lang_steps(s: &str) -> u64 {
    let subtags = s.bytes().filter(|&b| b == b'-').count() + 1;
    (subtags + s.len() / VALUE_UNIT) as u64
}

/// Whether language tag `tag` (not empty) is in language range `range`, as kgcss tests it
/// (probed in calibre 9.21): RFC 4647's extended filtering, in ASCII case. The first subtags
/// are the same, or the range's is `*`; each later subtag of the range is found in order among
/// the tag's, skipping a `*` of the range and any subtag of the tag but a single character
/// (`de-AT` takes `de-Latn-AT`, `de-foo` not `de-x-foo`). A range with an empty subtag
/// (`de-`, `de--AT`, `""`) takes nothing.
pub(super) fn lang_matches(tag: &str, range: &str) -> bool {
    let mut r = range.split('-');
    let mut t = tag.split('-');
    let (Some(r0), Some(t0)) = (r.next(), t.next()) else {
        return false;
    };
    if r0.is_empty() || (r0 != "*" && !r0.eq_ignore_ascii_case(t0)) {
        return false;
    }
    'range: for rs in r {
        if rs.is_empty() {
            return false;
        }
        if rs == "*" {
            continue;
        }
        for ts in t.by_ref() {
            if ts.eq_ignore_ascii_case(rs) {
                continue 'range;
            }
            if ts.chars().count() == 1 {
                return false;
            }
        }
        return false;
    }
    true
}

/// The pseudo-class calibre 9.21's Stylizer stores a rule's declarations under
/// (`inappropriate_pseudo`): the first pseudo-class or pseudo-element of
/// `INAPPROPRIATE_PSEUDO_CLASSES` in the selector as kgcss read it, in the order written,
/// those inside `:not()`, `:is()`, `:has()` and `of` included (probed: `p:not(:visited):hover`
/// is stored under `visited`, `p::before:hover` under `before`, `[title=":visited"]` under
/// none).
pub(super) fn stored_under(list: &[Complex]) -> Option<&'static str> {
    list.iter().find_map(|tree| {
        tree.0.iter().flat_map(|(_, c)| &c.0).find_map(|s| match s {
            Simple::Pseudo(name) | Simple::PseudoElement(Some(name)) => {
                INAPPROPRIATE.iter().find(|n| **n == name.as_str()).copied()
            }
            Simple::Not(list) | Simple::Matching { list, .. } => stored_under(list),
            Simple::Nth { of: Some(list), .. } => stored_under(list),
            Simple::Has(list) => list
                .iter()
                .find_map(|(_, tree)| stored_under(std::slice::from_ref(tree))),
            _ => None,
        })
    })
}
