// SPDX-License-Identifier: GPL-3.0-only
//! A selector's grammar and its specificity, as kgcss 1.5.0 reads them inside calibre 9.21
//! (probed; its parser is native code). What does not read here is a kgcss syntax error: the
//! rule's specificity is (0, 0, 0) and `Select` refuses it, but a branch of `:is()` or
//! `:where()` is only left out. A name kgcss does not know reads here and is refused by
//! `compile.rs`, as kgcss refuses it at matching with the specificity counted.

use super::tokens::{Stream, Tok};
use super::{Fail, MAX_PARTS};
use crate::css::value::MAX_NESTING;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Comb {
    Descendant,
    Child,
    Next,
    Later,
}

/// Compound selectors with the combinator before each (the first's is unused).
#[derive(Debug)]
pub(super) struct Complex(pub(super) Vec<(Comb, Compound)>);

/// Simple selectors and pseudo-elements in the order written, the first a [`Simple::Type`].
#[derive(Debug)]
pub(super) struct Compound(pub(super) Vec<Simple>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AttrOp {
    Exists,
    Equal,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Debug)]
pub(super) enum Simple {
    /// The name, None for `*`; a namespace prefix (`svg|p`, `|p`, `*|p`) is ignored.
    Type(Option<String>),
    Id(String),
    Class(String),
    Attr {
        name: String,
        op: AttrOp,
        value: String,
        /// `i` or `s`.
        flag: Option<String>,
    },
    /// A pseudo-class of no arguments, its name in ASCII lower case.
    Pseudo(String),
    /// A pseudo-element (`::x`, or `:before`, `:after`, `:first-line`, `:first-letter`), its
    /// name in ASCII lower case; None for a functional one (`::x()`). Only pseudo-classes and
    /// pseudo-elements follow it in its compound, and no compound follows.
    PseudoElement(Option<String>),
    Not(Vec<Complex>),
    /// `:is()`, `:matches()`, `:where()`: the selectors of the list that read and hold no
    /// pseudo-element.
    Matching {
        name: String,
        list: Vec<Complex>,
    },
    Has(Vec<(Comb, Complex)>),
    /// `:nth-child()` and the like: An+B, and the `of` list of `:nth-child()` and
    /// `:nth-last-child()`.
    Nth {
        last: bool,
        of_type: bool,
        a: i64,
        b: i64,
        of: Option<Vec<Complex>>,
    },
    /// `:lang()`: its language ranges.
    Lang(Vec<String>),
    /// Any other functional pseudo-class, whatever its arguments.
    Function,
}

/// Pseudo-elements a single colon introduces.
const SPECIAL_PSEUDO_ELEMENTS: [&str; 4] = ["first-line", "first-letter", "before", "after"];

/// The grammar, counting parts as it reads.
pub(super) struct Reader {
    pub(super) parts: usize,
    /// Inside a `:has()`, where another is a syntax error ("`:has()` is not allowed inside
    /// `:has()`"), at any depth.
    pub(super) in_has: bool,
}

impl Reader {
    /// Counts a simple selector or pseudo-element read, and refuses one past [`MAX_PARTS`].
    fn part(&mut self) -> Result<(), Fail> {
        self.parts += 1;
        if self.parts > MAX_PARTS {
            return Err(Fail::Hard);
        }
        Ok(())
    }

    /// A selector list.
    pub(super) fn group(&mut self, st: &mut Stream) -> Result<Vec<Complex>, Fail> {
        st.skip_ws();
        let mut out = Vec::new();
        loop {
            out.push(self.selector(st, 0)?.0);
            if st.is(',') {
                st.next();
                st.skip_ws();
            } else {
                return Ok(out);
            }
        }
    }

    /// One complex selector, and whether it ends on a pseudo-element.
    fn selector(&mut self, st: &mut Stream, depth: usize) -> Result<(Complex, bool), Fail> {
        let (first, mut pe) = self.compound(st, depth)?;
        let mut parts = vec![(Comb::Descendant, first)];
        loop {
            st.skip_ws();
            if *st.peek() == Tok::Eof || st.is(',') {
                return Ok((Complex(parts), pe));
            }
            if pe {
                return Err(Fail::Invalid);
            }
            let comb = match st.peek() {
                Tok::Delim('>') => Comb::Child,
                Tok::Delim('+') => Comb::Next,
                Tok::Delim('~') => Comb::Later,
                _ => Comb::Descendant,
            };
            if comb != Comb::Descendant {
                st.next();
                st.skip_ws();
            }
            let (next, next_pe) = self.compound(st, depth)?;
            pe = next_pe;
            parts.push((comb, next));
        }
    }

    /// One compound selector, and whether it holds a pseudo-element.
    fn compound(&mut self, st: &mut Stream, depth: usize) -> Result<(Compound, bool), Fail> {
        st.skip_ws();
        let start = st.at;
        let mut simples = Vec::new();
        if matches!(st.peek(), Tok::Ident(_) | Tok::Delim('*' | '|')) {
            self.part()?;
            let first = if st.is('|') {
                None
            } else {
                st.next_ident_or_star()?
            };
            if st.is('|') {
                st.next();
                simples.push(Simple::Type(st.next_ident_or_star()?));
            } else {
                simples.push(Simple::Type(first));
            }
        } else {
            simples.push(Simple::Type(None));
        }
        let mut pe = false;
        loop {
            if matches!(
                st.peek(),
                Tok::S | Tok::Eof | Tok::Delim(',' | '+' | '>' | '~')
            ) {
                break;
            }
            // "Only pseudo-classes can follow a pseudo-element"
            if pe && !st.is(':') {
                return Err(Fail::Invalid);
            }
            self.part()?;
            match st.next() {
                Tok::Hash(id) => simples.push(Simple::Id(id.clone())),
                Tok::Delim('.') => simples.push(Simple::Class(st.next_ident()?)),
                Tok::Delim('[') => simples.push(attrib(st)?),
                Tok::Delim(':') => {
                    let element = st.is(':');
                    if element {
                        st.next();
                    }
                    let name = st.next_ident()?.to_ascii_lowercase();
                    let call = st.is('(');
                    if call {
                        st.next();
                    }
                    if element || (!call && SPECIAL_PSEUDO_ELEMENTS.contains(&name.as_str())) {
                        if call {
                            function_tokens(st)?;
                        }
                        simples.push(Simple::PseudoElement((!call).then_some(name)));
                        pe = true;
                    } else if call {
                        st.skip_ws();
                        simples.push(self.function(st, name, depth)?);
                    } else {
                        simples.push(Simple::Pseudo(name));
                    }
                }
                _ => return Err(Fail::Invalid),
            }
        }
        if st.at == start {
            return Err(Fail::Invalid);
        }
        Ok((Compound(simples), pe))
    }

    /// A functional pseudo-class, after `name(`.
    fn function(&mut self, st: &mut Stream, name: String, depth: usize) -> Result<Simple, Fail> {
        let toks = function_tokens(st)?;
        match name.as_str() {
            "not" => Ok(Simple::Not(self.strict_list(toks, depth)?)),
            "is" | "where" | "matches" => {
                let list = self
                    .list(toks, depth, false, true)?
                    .into_iter()
                    .filter(|(_, _, pe)| !pe)
                    .map(|(_, tree, _)| tree)
                    .collect();
                Ok(Simple::Matching { name, list })
            }
            "has" => {
                if self.in_has {
                    return Err(Fail::Invalid);
                }
                self.in_has = true;
                let read = self.list(toks, depth, true, false);
                self.in_has = false;
                let mut list = Vec::new();
                for (comb, tree, pe) in read? {
                    if pe {
                        return Err(Fail::Invalid);
                    }
                    list.push((comb, tree));
                }
                Ok(Simple::Has(list))
            }
            "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                let of_type = name.ends_with("of-type");
                // `of` after the An+B and white space, in `:nth-child()` and
                // `:nth-last-child()` only (probed in calibre 9.21: `2of` is not An+B).
                let of_at = toks
                    .iter()
                    .position(|t| matches!(t, Tok::Ident(v) if v.eq_ignore_ascii_case("of")))
                    .filter(|&i| !of_type && i > 0 && toks[i - 1] == Tok::S);
                let (anb, of) = match of_at {
                    Some(i) => (&toks[..i], Some(self.strict_list(&toks[i + 1..], depth)?)),
                    None => (toks, None),
                };
                // "Expected an An+B argument"
                let (a, b) = an_plus_b(anb).ok_or(Fail::Invalid)?;
                Ok(Simple::Nth {
                    last: name.starts_with("nth-last"),
                    of_type,
                    a,
                    b,
                    of,
                })
            }
            "lang" => lang_ranges(toks).map(Simple::Lang).ok_or(Fail::Invalid),
            _ => Ok(Simple::Function),
        }
    }

    /// A selector list no part of which may fail: `:not()`, `of`.
    fn strict_list(&mut self, toks: &[Tok], depth: usize) -> Result<Vec<Complex>, Fail> {
        let mut out = Vec::new();
        for (_, tree, pe) in self.list(toks, depth, false, false)? {
            if pe {
                return Err(Fail::Invalid);
            }
            out.push(tree);
        }
        Ok(out)
    }

    /// The selectors of a function's list: each with its leading combinator for a relative one,
    /// and whether it ends on a pseudo-element (which every caller but `:is()` refuses). A
    /// forgiving list leaves out the selectors that do not read. Past [`MAX_NESTING`] levels a
    /// list does not read ("The selector is nested too deeply").
    fn list(
        &mut self,
        toks: &[Tok],
        depth: usize,
        relative: bool,
        forgiving: bool,
    ) -> Result<Vec<(Comb, Complex, bool)>, Fail> {
        if depth + 1 > MAX_NESTING {
            return Err(Fail::Invalid);
        }
        let mut out = Vec::new();
        for chunk in split_list(toks) {
            let mut st = Stream::new(chunk);
            st.skip_ws();
            let mut comb = Comb::Descendant;
            if relative {
                match st.peek() {
                    Tok::Delim('>') => comb = Comb::Child,
                    Tok::Delim('+') => comb = Comb::Next,
                    Tok::Delim('~') => comb = Comb::Later,
                    _ => {}
                }
                if comb != Comb::Descendant {
                    st.next();
                    st.skip_ws();
                }
            }
            match self.selector(&mut st, depth + 1) {
                Ok((tree, pe)) => out.push((comb, tree, pe)),
                Err(Fail::Invalid) if forgiving => {}
                Err(e) => return Err(e),
            }
        }
        if out.is_empty() && !forgiving {
            return Err(Fail::Invalid);
        }
        Ok(out)
    }
}

/// An attribute selector, after `[`.
fn attrib(st: &mut Stream) -> Result<Simple, Fail> {
    st.skip_ws();
    let mut name = st.next_ident_or_star()?;
    if name.is_none() && !st.is('|') {
        return Err(Fail::Invalid);
    }
    let mut op = None;
    if st.is('|') {
        st.next();
        if st.is('=') {
            st.next();
            op = Some(AttrOp::Dash);
        } else {
            name = Some(st.next_ident()?);
        }
    }
    // "Expected an attribute name" (`[*|=b]`)
    let Some(name) = name else {
        return Err(Fail::Invalid);
    };
    let op = match op {
        Some(op) => op,
        None => {
            st.skip_ws();
            // "Expected an attribute operator" (`[a!=b]` among them)
            let op = match st.next() {
                Tok::Delim(']') => {
                    return Ok(Simple::Attr {
                        name,
                        op: AttrOp::Exists,
                        value: String::new(),
                        flag: None,
                    });
                }
                Tok::Delim('=') => return finish_attrib(st, name, AttrOp::Equal),
                Tok::Delim('^') => AttrOp::Prefix,
                Tok::Delim('$') => AttrOp::Suffix,
                Tok::Delim('*') => AttrOp::Substring,
                Tok::Delim('~') => AttrOp::Includes,
                Tok::Delim('|') => AttrOp::Dash,
                _ => return Err(Fail::Invalid),
            };
            if !st.is('=') {
                return Err(Fail::Invalid);
            }
            st.next();
            op
        }
    };
    finish_attrib(st, name, op)
}

/// The value, flag and `]` of an attribute selector.
fn finish_attrib(st: &mut Stream, name: String, op: AttrOp) -> Result<Simple, Fail> {
    st.skip_ws();
    let value = match st.next() {
        Tok::Ident(v) | Tok::Str(v) => v.clone(),
        _ => return Err(Fail::Invalid),
    };
    st.skip_ws();
    let mut next = st.next();
    let mut flag = None;
    if let Tok::Ident(v) = next {
        let v = v.to_ascii_lowercase();
        if v == "i" || v == "s" {
            flag = Some(v);
            st.skip_ws();
            next = st.next();
        }
    }
    if *next != Tok::Delim(']') {
        return Err(Fail::Invalid);
    }
    Ok(Simple::Attr {
        name,
        op,
        value,
        flag,
    })
}

/// A number token's integer, or None for one with a decimal point (`1.0`), or with no sign
/// when `signed`. kgcss holds A and B as 32-bit integers: a
/// larger one stops at -2^31 or 2^31 - 1 (probed in calibre 9.21: `3n-2147483649` takes the
/// 1st, 4th and 7th child, as `3n-2147483648` does; `3n+4294967297` none).
fn integer(s: &str, signed: bool) -> Option<i64> {
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if signed && digits.len() == s.len() {
        return None;
    }
    digits_value(digits, neg)
}

/// The value of ASCII digits (no sign), negated when `neg`, held to an `i32`'s range.
fn digits_value(digits: &str, neg: bool) -> Option<i64> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut v: i64 = 0;
    for b in digits.bytes() {
        v = (v * 10 + i64::from(b - b'0')).min(1 << 31);
    }
    let v = if neg { -v } else { v };
    Some(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)))
}

/// An+B, as kgcss reads it (probed in calibre 9.21, the Task 1e-1 report): the grammar of CSS
/// Syntax 3 without its forms that start with `+` (`+n`, `+n-1`); `odd`, `even` and `n` in any
/// ASCII case; `2 n`, `1 2`, `2n+-1`, `1.0`, `٣` refused. `toks` are the argument's tokens with
/// their white space; a number followed by an identifier with nothing between is one dimension.
fn an_plus_b(toks: &[Tok]) -> Option<(i64, i64)> {
    let mut st = Stream::new(toks);
    st.skip_ws();
    // A, and what follows the number or the sign in the dimension or identifier.
    let (a, unit) = match st.next() {
        Tok::Num(n) => {
            let n = integer(n, false)?;
            match st.peek() {
                Tok::Ident(u) => {
                    st.next();
                    (n, u.to_ascii_lowercase())
                }
                _ => return at_end(&mut st, (0, n)),
            }
        }
        Tok::Ident(v) => {
            let v = v.to_ascii_lowercase();
            match v.as_str() {
                "odd" => return at_end(&mut st, (2, 1)),
                "even" => return at_end(&mut st, (2, 0)),
                _ => match v.strip_prefix('-') {
                    Some(u) => (-1, u.to_owned()),
                    None => (1, v),
                },
            }
        }
        _ => return None,
    };
    let b = match unit.as_str() {
        "n" => {
            st.skip_ws();
            match st.peek() {
                Tok::Eof => 0,
                Tok::Num(n) => {
                    st.next();
                    integer(n, true)?
                }
                Tok::Delim(c @ ('+' | '-')) => {
                    st.next();
                    st.skip_ws();
                    let Tok::Num(n) = st.next() else {
                        return None;
                    };
                    digits_value(n, *c == '-')?
                }
                _ => return None,
            }
        }
        "n-" => {
            st.skip_ws();
            let Tok::Num(n) = st.next() else {
                return None;
            };
            digits_value(n, true)?
        }
        u => digits_value(u.strip_prefix("n-")?, true)?,
    };
    at_end(&mut st, (a, b))
}

/// `value` when only white space is left.
fn at_end(st: &mut Stream, value: (i64, i64)) -> Option<(i64, i64)> {
    st.skip_ws();
    (*st.peek() == Tok::Eof).then_some(value)
}

/// `:lang()`'s ranges: identifiers or strings, one each between commas, white space around
/// them (probed in calibre 9.21: `:lang(en fr)`, `:lang(en,)` and `:lang()` do not read).
fn lang_ranges(toks: &[Tok]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for chunk in toks.split(|t| *t == Tok::Delim(',')) {
        let mut items = chunk.iter().filter(|t| **t != Tok::S);
        match (items.next(), items.next()) {
            (Some(Tok::Ident(v) | Tok::Str(v)), None) => out.push(v.clone()),
            _ => return None,
        }
    }
    Some(out)
}

/// The tokens up to the `)` that closes the function.
fn function_tokens<'a>(st: &mut Stream<'a>) -> Result<&'a [Tok], Fail> {
    let start = st.at;
    let mut depth = 0usize;
    loop {
        match st.next() {
            Tok::Eof => return Err(Fail::Invalid),
            Tok::Delim('(') => depth += 1,
            Tok::Delim(')') if depth == 0 => return Ok(&st.toks[start..st.at - 1]),
            Tok::Delim(')') => depth -= 1,
            _ => {}
        }
    }
}

/// The tokens split on commas outside parentheses; nothing when they are all white space.
fn split_list(toks: &[Tok]) -> Vec<&[Tok]> {
    if toks.iter().all(|t| *t == Tok::S) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut depth = 0i64;
    let mut start = 0;
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Delim('(') => depth += 1,
            Tok::Delim(')') => depth -= 1,
            Tok::Delim(',') if depth == 0 => {
                out.push(&toks[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&toks[start..]);
    out
}

// --- Specificity, as kgcss 1.5.0 counts it --------------------------------------------------

pub(super) type Spec = (u32, u32, u32);
pub(super) const ZERO: Spec = (0, 0, 0);

pub(super) fn add(a: Spec, b: Spec) -> Spec {
    (
        a.0.saturating_add(b.0),
        a.1.saturating_add(b.1),
        a.2.saturating_add(b.2),
    )
}

/// kgcss's count (probed in calibre 9.21, `tests/it/css_select.rs` `specificity_cases`): ids;
/// classes, attributes and pseudo-classes, unknown ones included; types and pseudo-elements.
/// `:not()`, `:is()`, `:matches()` and `:has()` count their most specific selector, compared as
/// tuples, `:where()` nothing; `:nth-child(… of S)` one pseudo-class and S's most specific
/// selector. A branch of `:is()` that does not read, or holds a pseudo-element, is not counted.
pub(super) fn spec_complex(c: &Complex) -> Spec {
    c.0.iter()
        .flat_map(|(_, compound)| &compound.0)
        .fold(ZERO, |acc, s| add(acc, spec_simple(s)))
}

fn spec_max<'a>(list: impl Iterator<Item = &'a Complex>) -> Spec {
    list.map(spec_complex).max().unwrap_or(ZERO)
}

fn spec_simple(s: &Simple) -> Spec {
    match s {
        Simple::Type(None) => ZERO,
        Simple::Type(Some(_)) | Simple::PseudoElement(_) => (0, 0, 1),
        Simple::Id(_) => (1, 0, 0),
        Simple::Class(_)
        | Simple::Attr { .. }
        | Simple::Pseudo(_)
        | Simple::Lang(_)
        | Simple::Function
        | Simple::Nth { of: None, .. } => (0, 1, 0),
        Simple::Not(list) => spec_max(list.iter()),
        Simple::Has(list) => spec_max(list.iter().map(|(_, c)| c)),
        Simple::Matching { name, .. } if name == "where" => ZERO,
        Simple::Matching { list, .. } => spec_max(list.iter()),
        Simple::Nth { of: Some(list), .. } => add((0, 1, 0), spec_max(list.iter())),
    }
}
