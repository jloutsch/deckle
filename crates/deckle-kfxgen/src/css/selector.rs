// SPDX-License-Identifier: GPL-3.0-only
//! A rule's selectors as calibre 9.21's kgcss 1.5.0 keeps them, each as its own rule, with the
//! text it writes (`Selector` text), probed and listed in `tests/it/css_sheet.rs`: combinators
//! written ` > `, ` + `, ` ~ ` and one space; names and identifiers as the source spells them,
//! escapes kept (`.\31 x`), but function names, in lower case; attribute selectors without
//! spaces, string values in double quotes; `:not()`, `:is()`, `:matches()`, `:where()`,
//! `:has()` holding selector lists; An+B and `:lang()` as [`nth_expression`] and
//! [`lang_ranges`] write them, other functions an expression of identifiers, numbers, strings,
//! `+` and `-`.
//!
//! kgcss keeps every selector of a list, one it cannot read as well: that one is refused at
//! matching, sorted as (0, 0, 0) (probed: `p::before.a, li` styles `li`). A selector this writer
//! does not write (`x|p` with `x` undeclared, `p:lang(en,)`) is kept as its source text, trimmed,
//! which `css::select` reads as kgcss does.

use std::collections::BTreeSet;

use cssparser::{Delimiter, ParseError, Parser, Token};

use super::value::{
    MAX_NESTING, decode_escapes, hex_escape_at_end, serialize_string, string_content,
};

/// Functional pseudo-classes whose argument kgcss reads as a selector list.
const SELECTOR_FUNCTIONS: [&str; 5] = ["not", "is", "matches", "where", "has"];

/// The selectors of a rule's prelude, each as kgcss writes it, or as the source has it where
/// this writer does not write it; `Err` for a prelude of nothing but white space and comments,
/// which kgcss makes no rule of. White space and comments at the start of the prelude are not
/// part of its first selector (probed in calibre 9.21: `/**/, p` is `''` and `p`, `p, /**/` is
/// `p` and `/**/`). `namespaces` are the prefixes the sheet declared.
pub(crate) fn parse_list(
    p: &mut Parser<'_, '_>,
    namespaces: &BTreeSet<String>,
) -> Result<Vec<String>, ()> {
    p.skip_whitespace();
    if p.is_exhausted() {
        return Err(());
    }
    let mut out = Vec::new();
    loop {
        let start = p.position();
        let written = p.parse_until_before(Delimiter::Comma, |p| {
            complex(p, namespaces, 0, false)
                .map(|(text, _)| text)
                .map_err(|()| p.new_custom_error::<(), ()>(()))
        });
        let source = p.slice_from(start).trim_matches(is_css_space);
        let mut text = written.unwrap_or_else(|_| source.to_owned());
        // A hex escape at the end gets the space that ends it (probed: `#x\41{}` is `#x\41 `).
        if hex_escape_at_end(&text) {
            text.push(' ');
        }
        out.push(text);
        if p.next().is_err() {
            return Ok(out);
        }
    }
}

/// CSS white space.
fn is_css_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn list(
    p: &mut Parser<'_, '_>,
    ns: &BTreeSet<String>,
    depth: usize,
    relative: bool,
) -> Result<Vec<String>, ()> {
    let mut out = Vec::new();
    loop {
        let (sel, more) = complex(p, ns, depth, relative)?;
        out.push(sel);
        if !more {
            return Ok(out);
        }
    }
}

/// One selector, up to a comma (`true`) or the end (`false`).
fn complex(
    p: &mut Parser<'_, '_>,
    ns: &BTreeSet<String>,
    depth: usize,
    relative: bool,
) -> Result<(String, bool), ()> {
    let mut out = String::new();
    let mut pending: Option<&str> = None;
    let mut in_compound = false;
    let mut after_pseudo_element = false;
    let mut more = false;
    loop {
        let start = p.position();
        let Ok(tok) = p.next_including_whitespace() else {
            break;
        };
        let tok = tok.clone();
        match tok {
            Token::WhiteSpace(_) => {
                if in_compound && pending.is_none() {
                    pending = Some(" ");
                }
            }
            Token::Comma => {
                more = true;
                break;
            }
            Token::Delim(c @ ('>' | '+' | '~')) => {
                let comb = match c {
                    '>' => " > ",
                    '+' => " + ",
                    _ => " ~ ",
                };
                if !in_compound && out.is_empty() {
                    // A relative selector, inside `:has()` and the like: `> em`.
                    if !relative {
                        return Err(());
                    }
                    out.push_str(comb.trim_start());
                    // Starts the first compound; no further combinator before it.
                    pending = Some("");
                    continue;
                }
                match pending {
                    None | Some(" ") => pending = Some(comb),
                    Some(_) => return Err(()),
                }
            }
            tok => {
                if let Some(c) = pending.take() {
                    out.push_str(c);
                    in_compound = false;
                    after_pseudo_element = false;
                }
                // Only pseudo-classes and pseudo-elements follow a pseudo-element.
                if after_pseudo_element && !matches!(tok, Token::Colon) {
                    return Err(());
                }
                let raw = p.slice_from(start).to_owned();
                simple(
                    p,
                    &tok,
                    &raw,
                    in_compound,
                    &mut after_pseudo_element,
                    &mut out,
                    ns,
                    depth,
                )?;
                in_compound = true;
            }
        }
    }
    // Empty, or ending on a combinator (`p >`).
    if !in_compound || matches!(pending, Some(c) if c != " ") {
        return Err(());
    }
    Ok((out, more))
}

/// One simple selector, starting at `tok`, written to `out`.
#[allow(clippy::too_many_arguments)]
fn simple(
    p: &mut Parser<'_, '_>,
    tok: &Token<'_>,
    raw: &str,
    in_compound: bool,
    after_pseudo_element: &mut bool,
    out: &mut String,
    ns: &BTreeSet<String>,
    depth: usize,
) -> Result<(), ()> {
    match tok {
        Token::Ident(_) | Token::Delim('*') | Token::Delim('|') => {
            // A type or universal selector, with its namespace: only first in a compound.
            if in_compound {
                return Err(());
            }
            if matches!(tok, Token::Delim('|')) {
                out.push('|');
                out.push_str(&type_name(p)?);
                return Ok(());
            }
            let first = if matches!(tok, Token::Delim('*')) {
                "*".to_owned()
            } else {
                raw.to_owned()
            };
            if p.try_parse(|p| match p.next_including_whitespace() {
                Ok(Token::Delim('|')) => Ok(()),
                _ => Err(()),
            })
            .is_ok()
            {
                if first != "*" && !ns.contains(&decode_escapes(&first)) {
                    return Err(());
                }
                out.push_str(&first);
                out.push('|');
                out.push_str(&type_name(p)?);
            } else {
                out.push_str(&first);
            }
            Ok(())
        }
        Token::Delim('.') => {
            let start = p.position();
            match p.next_including_whitespace() {
                Ok(Token::Ident(_)) => {
                    out.push('.');
                    out.push_str(p.slice_from(start));
                    Ok(())
                }
                _ => Err(()),
            }
        }
        Token::IDHash(_) | Token::Hash(_) => {
            out.push_str(raw);
            Ok(())
        }
        Token::SquareBracketBlock => {
            let attr = p
                .parse_nested_block(|p| {
                    attribute(p, ns).map_err(|()| p.new_custom_error::<(), ()>(()))
                })
                .map_err(|_| ())?;
            out.push_str(&attr);
            Ok(())
        }
        Token::Colon => {
            let start = p.position();
            let tok = p.next_including_whitespace().map_err(|_| ())?.clone();
            let (element, start, tok) = if matches!(tok, Token::Colon) {
                let start = p.position();
                let tok = p.next_including_whitespace().map_err(|_| ())?.clone();
                (true, start, tok)
            } else {
                (false, start, tok)
            };
            out.push_str(if element { "::" } else { ":" });
            match tok {
                Token::Ident(_) => out.push_str(p.slice_from(start)),
                Token::Function(name) => {
                    if depth + 1 > MAX_NESTING {
                        return Err(());
                    }
                    let name = name.to_lowercase();
                    let selectors = !element && SELECTOR_FUNCTIONS.contains(&name.as_str());
                    let nth = !element && name.starts_with("nth-");
                    let of = nth && name.ends_with("-child");
                    let lang = !element && name == "lang";
                    let arg = p
                        .parse_nested_block(|p| {
                            if selectors {
                                list(p, ns, depth + 1, true).map(|l| l.join(", "))
                            } else if nth {
                                nth_expression(p, of.then_some((ns, depth)))
                            } else if lang {
                                lang_ranges(p)
                            } else {
                                expression(p)
                            }
                            .map_err(|()| p.new_custom_error::<(), ()>(()))
                        })
                        .map_err(|_: ParseError<'_, ()>| ())?;
                    out.push_str(&name);
                    out.push('(');
                    out.push_str(&arg);
                    out.push(')');
                }
                _ => return Err(()),
            }
            *after_pseudo_element |= element;
            Ok(())
        }
        _ => Err(()),
    }
}

/// The element name after a namespace's `|`: an identifier or `*`.
fn type_name(p: &mut Parser<'_, '_>) -> Result<String, ()> {
    let start = p.position();
    match p.next_including_whitespace() {
        Ok(Token::Ident(_)) => Ok(p.slice_from(start).to_owned()),
        Ok(Token::Delim('*')) => Ok("*".to_owned()),
        _ => Err(()),
    }
}

/// The argument of a functional pseudo-class with no rule of its own (`:foo(a, "b")`, `::x(2)`):
/// identifiers, numbers, strings, `+` and `-`, written as they came with white space before the
/// first kept as one space and after the last dropped.
fn expression(p: &mut Parser<'_, '_>) -> Result<String, ()> {
    let mut out = String::new();
    let mut space = false;
    let mut any = false;
    loop {
        let start = p.position();
        let Ok(tok) = p.next_including_whitespace() else {
            break;
        };
        let item = match tok {
            Token::WhiteSpace(_) => {
                space = true;
                continue;
            }
            Token::QuotedString(_) => {
                serialize_string(&string_content(p.slice_from(start)).ok_or(())?)
            }
            Token::Ident(_)
            | Token::Number { .. }
            | Token::Dimension { .. }
            | Token::Delim('+' | '-') => decode_escapes(p.slice_from(start)),
            _ => return Err(()),
        };
        if space {
            out.push(' ');
            space = false;
        }
        out.push_str(&item);
        any = true;
    }
    if !any {
        return Err(());
    }
    Ok(out)
}

/// The argument of `:nth-child()` and the like as kgcss writes it (probed in calibre 9.21):
/// its tokens as the source spells them, comments kept, with white space at the ends dropped
/// and inside kept as one space, and a space on each side of a `+` or `-` that stands alone
/// (`+n` is `+ n`, `2n+-1` is `2n + -1`, `2n+1` stays). With `of` given (`:nth-child()`,
/// `:nth-last-child()`), an `of` after white space ends An+B and the selector list after it is
/// read with those namespaces and depth, its selectors joined with `, `
/// (`:nth-child( 2n + 1 of .k,.j )` is `:nth-child(2n + 1 of .k, .j)`).
fn nth_expression(
    p: &mut Parser<'_, '_>,
    of: Option<(&BTreeSet<String>, usize)>,
) -> Result<String, ()> {
    let mut out = String::new();
    let mut space = false;
    let mut after_sign = false;
    loop {
        let start = p.position();
        let Ok(tok) = p.next_including_whitespace_and_comments() else {
            break;
        };
        let sign = matches!(tok, Token::Delim('+' | '-'));
        match tok {
            Token::WhiteSpace(_) => {
                space = !out.is_empty();
                continue;
            }
            Token::Ident(v) if space && v.eq_ignore_ascii_case("of") => {
                if let Some((ns, depth)) = of {
                    // `of` as the source spells it (`2 OF .k` stays so).
                    let word = p.slice_from(start).to_owned();
                    let selectors = list(p, ns, depth + 1, false)?;
                    return Ok(format!("{out} {word} {}", selectors.join(", ")));
                }
            }
            Token::Ident(_)
            | Token::Number { .. }
            | Token::Dimension { .. }
            | Token::QuotedString(_)
            | Token::Comment(_)
            | Token::Delim('+' | '-') => {}
            _ => return Err(()),
        }
        if !out.is_empty() && (space || sign || after_sign) {
            out.push(' ');
        }
        out.push_str(p.slice_from(start));
        space = false;
        after_sign = sign;
    }
    if out.is_empty() {
        return Err(());
    }
    Ok(out)
}

/// The argument of `:lang()` as kgcss writes it (probed in calibre 9.21): its ranges joined with
/// `, `, an identifier as spelt, a string in double quotes (`:lang( en ,'fr' )` is
/// `:lang(en, "fr")`).
fn lang_ranges(p: &mut Parser<'_, '_>) -> Result<String, ()> {
    let mut out = String::new();
    loop {
        p.skip_whitespace();
        let start = p.position();
        match p.next_including_whitespace().map_err(|_| ())? {
            Token::Ident(_) => out.push_str(p.slice_from(start)),
            Token::QuotedString(_) => out.push_str(&serialize_string(
                &string_content(p.slice_from(start)).ok_or(())?,
            )),
            _ => return Err(()),
        }
        p.skip_whitespace();
        match p.next_including_whitespace() {
            Err(_) => return Ok(out),
            Ok(Token::Comma) => out.push_str(", "),
            Ok(_) => return Err(()),
        }
    }
}

/// The inside of `[ … ]`: `[ns|name]`, `[name op value]`, as kgcss writes it.
fn attribute(p: &mut Parser<'_, '_>, ns: &BTreeSet<String>) -> Result<String, ()> {
    let mut out = String::from("[");
    p.skip_whitespace();
    let start = p.position();
    let first = p.next_including_whitespace().map_err(|_| ())?.clone();
    match first {
        Token::Delim('|') => {
            out.push('|');
            out.push_str(&attr_name(p)?);
        }
        Token::Delim('*') => {
            match p.next_including_whitespace() {
                Ok(Token::Delim('|')) => {}
                _ => return Err(()),
            }
            out.push_str("*|");
            out.push_str(&attr_name(p)?);
        }
        Token::Ident(_) => {
            let name = p.slice_from(start).to_owned();
            let prefixed = p
                .try_parse(|p| match p.next_including_whitespace() {
                    Ok(Token::Delim('|')) => Ok(()),
                    _ => Err(()),
                })
                .is_ok();
            if prefixed {
                if !ns.contains(&decode_escapes(&name)) {
                    return Err(());
                }
                out.push_str(&name);
                out.push('|');
                out.push_str(&attr_name(p)?);
            } else {
                out.push_str(&name);
            }
        }
        _ => return Err(()),
    }
    p.skip_whitespace();
    if p.is_exhausted() {
        out.push(']');
        return Ok(out);
    }
    let op = match p.next().map_err(|_| ())? {
        Token::Delim('=') => "=",
        Token::IncludeMatch => "~=",
        Token::DashMatch => "|=",
        Token::PrefixMatch => "^=",
        Token::SuffixMatch => "$=",
        Token::SubstringMatch => "*=",
        _ => return Err(()),
    };
    out.push_str(op);
    p.skip_whitespace();
    let start = p.position();
    let value = match p.next_including_whitespace().map_err(|_| ())? {
        Token::Ident(_) => p.slice_from(start).to_owned(),
        Token::QuotedString(_) => serialize_string(&string_content(p.slice_from(start)).ok_or(())?),
        _ => return Err(()),
    };
    out.push_str(&value);
    // The `i` or `s` flag, as kgcss writes it: after one space when white space comes before
    // it, its letter as the source spells it (probed in calibre 9.21: `[title="X"   i]` is
    // `[title="X" i]`, `[title="X" I]` and `[title="X"i]` stay so).
    let before = p.position();
    p.skip_whitespace();
    let spaced = p.position() != before;
    if !p.is_exhausted() {
        let start = p.position();
        match p.next_including_whitespace() {
            Ok(Token::Ident(flag))
                if flag.eq_ignore_ascii_case("i") || flag.eq_ignore_ascii_case("s") => {}
            _ => return Err(()),
        }
        if spaced {
            out.push(' ');
        }
        out.push_str(p.slice_from(start));
        p.skip_whitespace();
        if !p.is_exhausted() {
            return Err(());
        }
    }
    out.push(']');
    Ok(out)
}

fn attr_name(p: &mut Parser<'_, '_>) -> Result<String, ()> {
    let start = p.position();
    match p.next_including_whitespace() {
        Ok(Token::Ident(_)) => Ok(p.slice_from(start).to_owned()),
        _ => Err(()),
    }
}
