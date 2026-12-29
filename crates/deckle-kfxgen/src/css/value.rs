// SPDX-License-Identifier: GPL-3.0-only
//! Declarations and their values as calibre 9.21's CSS parser, kgcss 1.5.0, reads and writes
//! them.
//!
//! kgcss is not part of Calibre's source; what is ported here was read from it inside calibre
//! (`calibre-debug`) and is listed in `tests/it/css_sheet.rs`. A declaration list is read as
//! CSS Syntax 3 reads a block's contents: `!important` at the end, a `{}` block only as a whole
//! value, white space and comments at either end left out, and in a style rule a nested rule
//! ending the rule's own declarations. Each value is written back by kgcss's `TokenWriter`:
//! tokens as the text has them but for numbers, strings, addresses and colours, which it writes
//! in its own form, white space as one space, one space after a comma, and brackets and strings
//! the text leaves open closed.

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserInput, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, SourcePosition, Token,
};

use super::budget::{Budget, decl_units};
use super::grammar::number_len;
use super::{Decl, Decls};

/// How deep blocks and functions may nest in a value (`f(g(h()))`). kgcss writes any depth (a
/// value of 2,000 nested functions was kept); a deeper value is dropped (DIVERGENCES.md, "CSS
/// nested past 32 levels").
pub(crate) const MAX_NESTING: usize = 32;

/// A value as calibre 9.21 writes it (kgcss's `value_to_css`): `.5em` as `0.5em`, `1e3PX` as
/// `1000PX`, a zero length at the top as `0`, strings in double quotes, `#aabbcc` as `#abc`,
/// white space as one space, anything else as written. Returns an empty string for an empty
/// value and for one nested past [`MAX_NESTING`].
pub fn serialize_value(tokens: &str) -> String {
    let (from, to) = trim_value(tokens);
    write(&tokens[from..], to - from, true, None).unwrap_or_default()
}

/// Where `text` starts and ends without the white space and comments at either end, which
/// kgcss leaves out of a declaration's value.
fn trim_value(text: &str) -> (usize, usize) {
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    let (mut first, mut end) = (None, 0);
    loop {
        let start = p.position().byte_index();
        match p.next_including_whitespace_and_comments() {
            Err(_) => break,
            Ok(Token::WhiteSpace(_) | Token::Comment(_)) => continue,
            Ok(
                Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock,
            ) => {
                // Read past the block, so its end is known.
                let _ = p.parse_nested_block(|_| Ok::<(), ParseError<'_, ()>>(()));
            }
            Ok(_) => {}
        }
        first.get_or_insert(start);
        end = p.position().byte_index();
    }
    first.map_or((0, 0), |f| (f, end))
}

/// kgcss's `python_write_values` for the value at the start of `text`, `len` bytes long (what
/// follows it is read only as the tokenizer reads ahead: a `\` before a line break is a lone
/// backslash, not an escape): `normalize` for a property's value; a custom property's is
/// written as the text has it (`mode='verbatim'`). Leading and trailing white space is left
/// out; a hex escape at the end gets the space that ends it.
fn write(
    text: &str,
    len: usize,
    normalize: bool,
    urls: Option<&dyn Fn(&str) -> String>,
) -> Option<String> {
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    let mut w = Writer {
        src: text,
        len,
        urls,
        normalize,
        out: String::with_capacity(text.len()),
        last: 0,
        pending_space: false,
        at_start: true,
        need_newline: false,
        last_needs_newline: false,
        first: None,
        end: 0,
    };
    w.items(&mut p, 0, false).ok()?;
    let start = w.first.unwrap_or(w.out.len());
    let mut s = w.out[start..w.end.max(start)].to_owned();
    if hex_escape_at_end(&s) {
        s.push(' ');
    }
    if w.last_needs_newline {
        s.push('\n');
    }
    Some(s)
}

/// The state of kgcss's `TokenWriter.write`.
struct Writer<'a> {
    src: &'a str,
    /// Where the value ends in `src`.
    len: usize,
    urls: Option<&'a dyn Fn(&str) -> String>,
    normalize: bool,
    out: String,
    /// Where the last piece written starts (`out[-1]`).
    last: usize,
    pending_space: bool,
    /// Right after the start of the value or of a block.
    at_start: bool,
    /// After a bad string or a lone backslash: what follows starts on a new line.
    need_newline: bool,
    last_needs_newline: bool,
    /// Where the first piece that is not white space starts, and where the last one ends.
    first: Option<usize>,
    end: usize,
}

impl Writer<'_> {
    /// The items of one level, the value's top (`depth` 0) or a block's; `addresses` when its
    /// strings are addresses (in `image-set()`).
    fn items<'i>(
        &mut self,
        p: &mut Parser<'i, '_>,
        depth: usize,
        addresses: bool,
    ) -> Result<(), ()> {
        loop {
            let start = p.state();
            if depth == 0 && start.position().byte_index() >= self.len {
                return Ok(());
            }
            let Ok(tok) = p.next_including_whitespace_and_comments() else {
                return Ok(());
            };
            let tok = tok.clone();
            let raw = p.slice_from(start.position());
            match &tok {
                Token::WhiteSpace(_) => {
                    if !self.normalize {
                        self.emit(raw, false);
                    } else if self.need_newline {
                        self.emit("\n", false);
                    } else {
                        self.pending_space = true;
                    }
                }
                Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock => {
                    if depth + 1 > MAX_NESTING {
                        return Err(());
                    }
                    self.block(p, start.position(), &tok, raw, depth)?;
                }
                _ => {
                    let right = self
                        .src
                        .get(p.position().byte_index()..)
                        .and_then(|rest| rest.chars().next());
                    let text = self.token_text(&tok, raw, right, depth == 0, addresses);
                    if self.normalize && matches!(tok, Token::Comma) {
                        self.emit(",", true);
                        self.pending_space = true;
                        self.at_start = false;
                        continue;
                    }
                    self.space_if_pending();
                    self.emit(&text, true);
                    self.pending_space = false;
                    self.at_start = false;
                    self.need_newline = matches!(tok, Token::BadString(_) | Token::Delim('\\'));
                    self.last_needs_newline = self.need_newline;
                }
            }
        }
    }

    /// A function or a bracket block, its opening token just read: `url(` holding one string
    /// written as an address; any other as its name, its items and the closing bracket, which
    /// is written where the text leaves the block open too.
    fn block<'i>(
        &mut self,
        p: &mut Parser<'i, '_>,
        start: SourcePosition,
        tok: &Token<'i>,
        raw: &'i str,
        depth: usize,
    ) -> Result<(), ()> {
        self.space_if_pending();
        let (open, close, url, addresses) = match tok {
            Token::Function(name) => {
                let lower = name.to_ascii_lowercase();
                // A name written with escapes keeps them; a plain ASCII one is lower-cased.
                let open = if self.normalize
                    && name.is_ascii()
                    && !name.starts_with("--")
                    && raw.strip_suffix('(') == Some(name.as_ref())
                {
                    format!("{lower}(")
                } else {
                    raw.to_owned()
                };
                let url = name.is_ascii() && lower == "url";
                let image_set = lower == "image-set" || lower == "-webkit-image-set";
                (open, ")", url, image_set)
            }
            Token::ParenthesisBlock => ("(".to_owned(), ")", false, false),
            Token::SquareBracketBlock => ("[".to_owned(), "]", false, false),
            _ => ("{".to_owned(), "}", false, false),
        };
        let mut address = None;
        let mut inner_end = None;
        p.parse_nested_block(|p| {
            if url {
                let at = p.state();
                address = url_argument(p);
                if address.is_some() {
                    inner_end = Some(p.position());
                    return Ok(());
                }
                p.reset(&at);
            }
            self.emit(&open, true);
            self.pending_space = false;
            self.at_start = true;
            self.items(p, depth + 1, addresses)
                .map_err(|()| p.new_custom_error::<(), ()>(()))
        })
        .map_err(|_: ParseError<'_, ()>| ())?;
        let text = match address {
            None => close.to_owned(),
            Some((address, string_closed)) => {
                // kgcss's `url_function`: the address as `replace_urls` gives it, written
                // `url(…)` (`format_url`). Written as the text has it, an address
                // `replace_urls` leaves alone is kept as written, unless the function or the
                // string is left open.
                let closed = inner_end.is_some_and(|end| p.position() != end);
                let mapped = self.map(&address);
                if self.normalize || mapped != address {
                    format_url(&mapped)
                } else if !closed || !string_closed {
                    format!("url({})", serialize_string(&address))
                } else {
                    p.slice_from(start).to_owned()
                }
            }
        };
        self.emit(&text, true);
        self.pending_space = false;
        self.at_start = false;
        Ok(())
    }

    /// An address as `replace_urls` gives it.
    fn map(&self, address: &str) -> String {
        match self.urls {
            Some(map) => map(address),
            None => address.to_owned(),
        }
    }

    /// The text of a token (not white space, a function or a block): kgcss's
    /// `normalized_token`, or `verbatim_token` when not normalizing. `right` is the character
    /// after it in the text, `top` whether it is outside any block.
    fn token_text(
        &self,
        tok: &Token<'_>,
        raw: &str,
        right: Option<char>,
        top: bool,
        addresses: bool,
    ) -> String {
        if let Token::Comment(c) = tok {
            return format!("/*{c}*/");
        }
        if !self.normalize {
            let mapped = match tok {
                Token::UnquotedUrl(v) => Some((self.map(v), v, true)),
                Token::QuotedString(v) if addresses => Some((self.map(v), v, false)),
                _ => None,
            };
            return match mapped {
                Some((m, v, url)) if m != v.as_ref() => {
                    if url {
                        format_url(&m)
                    } else {
                        serialize_string(&m)
                    }
                }
                _ => self.verbatim_text(tok, raw),
            };
        }
        match tok {
            Token::QuotedString(v) if addresses => serialize_string(&self.map(v)),
            Token::QuotedString(v) => serialize_string(v),
            Token::UnquotedUrl(v) => format_url(&self.map(v)),
            Token::Number { .. } | Token::Percentage { .. } | Token::Dimension { .. } => {
                // A number kgcss writes in its own form only where it cannot run into what
                // is written before it or the text after it (`1.2.3px` stays as it is).
                let left = self.at_start
                    || self.pending_space
                    || !self.out[self.last..]
                        .chars()
                        .next_back()
                        .is_some_and(|c| could_merge(c, false));
                if left && !right.is_some_and(|c| could_merge(c, true)) {
                    let unit = match tok {
                        Token::Dimension { unit, .. } => Some(unit.as_ref()),
                        _ => None,
                    };
                    format_number(raw, unit, top)
                } else {
                    self.verbatim_text(tok, raw)
                }
            }
            Token::Hash(v) | Token::IDHash(v) => {
                shorten_color(raw, v).unwrap_or_else(|| self.verbatim_text(tok, raw))
            }
            _ => self.verbatim_text(tok, raw),
        }
    }

    /// kgcss's `verbatim_text`: a token as the text has it, a string or address the text
    /// leaves open written closed, and an identifier, at-keyword, hash or dimension ending in
    /// a lone backslash (an escape of the end of the text) given `\fffd ` in its place.
    fn verbatim_text(&self, tok: &Token<'_>, raw: &str) -> String {
        match tok {
            Token::QuotedString(v) if !string_closed(raw) => serialize_string(v),
            Token::UnquotedUrl(v) if !url_closed(raw) => format_url(v),
            Token::BadUrl(_) if !url_closed(raw) => format!("{raw})"),
            Token::Ident(_)
            | Token::AtKeyword(_)
            | Token::Hash(_)
            | Token::IDHash(_)
            | Token::Dimension { .. }
                if trailing_backslashes(raw) % 2 == 1 =>
            {
                format!("{}\\fffd ", &raw[..raw.len() - 1])
            }
            _ => raw.to_owned(),
        }
    }

    /// `emit`: a piece of the output, `significant` unless it is white space.
    fn emit(&mut self, text: &str, significant: bool) {
        if self.need_newline {
            self.need_newline = false;
            if !text.starts_with(['\n', '\r', '\x0c']) {
                self.out.push('\n');
                self.pending_space = false;
            }
        }
        if significant && self.first.is_none() {
            self.first = Some(self.out.len());
        }
        self.last = self.out.len();
        self.out.push_str(text);
        if significant {
            self.end = self.out.len();
            self.last_needs_newline = false;
        }
    }

    /// `space`, where white space was read and something follows it: one space, two after a
    /// hex escape (one of them ends the escape).
    fn space_if_pending(&mut self) {
        if !self.normalize || !self.pending_space || self.at_start || self.need_newline {
            return;
        }
        let sep = if hex_escape_at_end(&self.out[self.last..]) {
            "  "
        } else {
            " "
        };
        self.last = self.out.len();
        self.out.push_str(sep);
    }
}

/// The arguments of a `url(` as kgcss's `url_function` reads them: one string, white space
/// and comments aside, is an address (its text, and whether its closing quote is written);
/// anything else is not.
fn url_argument(p: &mut Parser<'_, '_>) -> Option<(String, bool)> {
    let mut found = None;
    loop {
        let start = p.state();
        match p.next_including_whitespace_and_comments() {
            Err(_) => return found,
            Ok(Token::WhiteSpace(_) | Token::Comment(_)) => {}
            Ok(Token::QuotedString(v)) if found.is_none() => {
                let v = v.to_string();
                found = Some((v, string_closed(p.slice_from(start.position()))));
            }
            Ok(_) => return None,
        }
    }
}

/// The number of backslashes `s` ends with.
fn trailing_backslashes(s: &str) -> usize {
    s.bytes().rev().take_while(|&b| b == b'\\').count()
}

/// Whether a string token's text has its closing quote.
fn string_closed(raw: &str) -> bool {
    let Some(q) = raw.chars().next() else {
        return false;
    };
    raw.len() >= 2
        && raw.ends_with(q)
        && trailing_backslashes(&raw[..raw.len() - 1]).is_multiple_of(2)
}

/// Whether the text of a `url(` token or of a function ends with its closing parenthesis.
pub(crate) fn url_closed(raw: &str) -> bool {
    raw.ends_with(')') && trailing_backslashes(&raw[..raw.len() - 1]).is_multiple_of(2)
}

/// kgcss's `HEX_ESCAPE_AT_END`: `s` ends with a hex escape (`\` and one to six hex digits, the
/// backslash not itself escaped), which a space must end before anything else follows.
pub(crate) fn hex_escape_at_end(s: &str) -> bool {
    let b = s.as_bytes();
    let hex = b.iter().rev().take_while(|c| c.is_ascii_hexdigit()).count();
    (1..=6).contains(&hex) && trailing_backslashes(&s[..s.len() - hex]) % 2 == 1
}

/// kgcss's `shorten_color`: a hash of six or eight hex digits written without escapes, each
/// pair of one digit twice (`#aabbcc`, `#AABBCCDD`), as one of each pair. `None` for any
/// other.
fn shorten_color(raw: &str, value: &str) -> Option<String> {
    let b = value.as_bytes();
    let short = raw.strip_prefix('#') == Some(value)
        && matches!(b.len(), 6 | 8)
        && b.iter().all(u8::is_ascii_hexdigit)
        && b.chunks(2).all(|p| p[0] == p[1]);
    short.then(|| {
        let digits: String = b.chunks(2).map(|p| char::from(p[0])).collect();
        format!("#{digits}")
    })
}

/// kgcss's `could_merge`: whether `c` could run into a number written next to it (before
/// it, or, with `after`, after it).
fn could_merge(c: char, after: bool) -> bool {
    c.is_alphanumeric()
        || !c.is_ascii()
        || matches!(c, '-' | '_' | '\\' | '.' | '+')
        || (after && c == '%')
}

/// The units kgcss's serializer drops from a zero at the top of a value (`0PX` is written
/// `0`): its `LENGTH_UNITS`.
const ZERO_LENGTH_UNITS: [&str; 31] = [
    "px", "em", "rem", "ex", "rex", "ch", "rch", "cap", "rcap", "ic", "ric", "lh", "rlh", "pt",
    "pc", "in", "cm", "mm", "q", "vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "lvw",
    "lvh", "dvw", "dvh",
];

/// kgcss 1.5.0's `format_number` (`kgcss.serializer`): a number token, `raw` as written,
/// `unit` its unit with escapes resolved (a dimension's), `top_level` outside any function.
/// An integer is written as Python's `int` (`007` as `7`); a decimal that is whole and below
/// 10¹⁶ as an integer (`1e3` as `1000`), any other as Python's `repr` (`.5` as `0.5`), or as
/// written where that `repr` would have an exponent (`1e-7`) or the number is not finite; a
/// zero as `0`. A `+` written stays. The unit follows as written, letters in their case; a
/// zero length at the top of a value loses it.
fn format_number(raw: &str, unit: Option<&str>, top_level: bool) -> String {
    let n = number_len(raw);
    let (rep, unit_text) = raw.split_at(n);
    let digits = rep.trim_start_matches(['+', '-']);
    let (s, positive) = if !rep.contains(['.', 'e', 'E']) {
        let d = digits.trim_start_matches('0');
        if d.is_empty() {
            ("0".to_owned(), false)
        } else if rep.starts_with('-') {
            (format!("-{d}"), false)
        } else {
            (d.to_owned(), true)
        }
    } else {
        let v: f64 = rep.parse().unwrap_or(f64::NAN);
        let s = if !v.is_finite() {
            rep.to_owned()
        } else if v == 0.0 {
            "0".to_owned()
        } else if v.fract() == 0.0 && v.abs() < 1e16 {
            format!("{v:.0}")
        } else if !(1e-4..1e16).contains(&v.abs()) {
            // Python's `repr` writes these with an exponent.
            rep.to_owned()
        } else {
            format!("{v}")
        };
        (s, v > 0.0)
    };
    let s = if s != rep && rep.starts_with('+') && positive {
        format!("+{s}")
    } else {
        s
    };
    match unit {
        None => format!("{s}{unit_text}"),
        Some(unit) => {
            let u = unit_text.as_bytes();
            let exponent_like = matches!(u.first(), Some(b'e' | b'E'))
                && (u.get(1).is_some_and(u8::is_ascii_digit)
                    || (matches!(u.get(1), Some(b'+' | b'-'))
                        && u.get(2).is_some_and(u8::is_ascii_digit)));
            if exponent_like {
                return raw.to_owned();
            }
            if s == "0"
                && top_level
                && unit.is_ascii()
                && ZERO_LENGTH_UNITS.contains(&unit.to_ascii_lowercase().as_str())
            {
                return s;
            }
            format!("{s}{unit_text}")
        }
    }
}

/// Text with CSS hex escapes resolved, for the selector writer's checks of a namespace prefix
/// and an `:nth-*()` argument: `\` and one to six hex digits, and one white space after them,
/// become that character; any other escape is kept as written (`a\:b`). Read left to right, so
/// in `\\31` the first backslash is kept and `\31` resolved. A code point past U+10FFFF is
/// kept as written; a surrogate, which Rust cannot hold, becomes U+FFFD. The selectors written
/// with it are kgcss's in calibre 9.21 (probed: `\61|p` under `@namespace a`, `\62|p` with no
/// such prefix, `:nth-child(\32 n+1)`, `:nth-child(\110000)`, `:nth-child(\d800)`).
pub(crate) fn decode_escapes(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        if b[i] == b'\\' {
            let hex = b[i + 1..]
                .iter()
                .take(6)
                .take_while(|c| c.is_ascii_hexdigit())
                .count();
            if hex > 0 {
                let mut end = i + 1 + hex;
                let cp = u32::from_str_radix(&s[i + 1..end], 16).unwrap_or(u32::MAX);
                if s[end..].starts_with("\r\n") {
                    end += 2;
                } else if matches!(b.get(end), Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0c)) {
                    end += 1;
                }
                if cp > 0x10_FFFF {
                    out.push_str(&s[i..end]);
                } else {
                    out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                }
                i = end;
                continue;
            }
        }
        let c = s[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// The text of a quoted string token as CSS Syntax 3 reads it (escapes resolved, an escaped
/// line break dropped, a NUL, a surrogate or a code point past U+10FFFF as U+FFFD). `None` for
/// a string with no closing quote.
pub(crate) fn string_content(raw: &str) -> Option<String> {
    let mut input = ParserInput::new(raw);
    let mut p = Parser::new(&mut input);
    match p.next_including_whitespace_and_comments() {
        Ok(Token::QuotedString(s)) if string_closed(raw) => Some(s.to_string()),
        _ => None,
    }
}

/// `kgcss.escaping.serialize_string`: in double quotes, `"` and `\` escaped, a control
/// character written as its code (`\a `), NUL as U+FFFD.
pub(crate) fn serialize_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\0' => out.push('\u{FFFD}'),
            '\u{1}'..='\u{1f}' | '\u{7f}' => out.push_str(&format!("\\{:x} ", c as u32)),
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// kgcss's `format_url`: `url(address)`, the address as a string where it is empty or holds
/// white space, a control character, a quote, a parenthesis or a backslash.
fn format_url(address: &str) -> String {
    let unsafe_char = |c: char| {
        matches!(
            c,
            '\0'..='\u{1f}' | '\u{7f}' | ' ' | '"' | '\'' | '(' | ')' | '\\'
        )
    };
    if !address.is_empty() && !address.chars().any(unsafe_char) {
        format!("url({address})")
    } else {
        format!("url({})", serialize_string(address))
    }
}

/// Whether `href` starts with a URL scheme, as Python's `urlparse` reads one: a letter, then
/// letters, digits, `+`, `-` or `.`, then `:`.
fn has_scheme(href: &str) -> bool {
    let Some((scheme, _)) = href.split_once(':') else {
        return false;
    };
    scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Python's `posixpath.normpath`: `.` and empty segments dropped, `..` taken back where it
/// can be, `.` for nothing.
fn normpath(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_owned(),
        (false, false) => joined,
    }
}

/// The directory part of an href, `""` for none.
fn dirname(href: &str) -> &str {
    href.rsplit_once('/').map_or("", |(d, _)| d)
}

/// `url` made book-absolute from the sheet at `sheet_href` (`base.py`
/// `Manifest.Item.abshref`): an address with a scheme is kept, a bare fragment names the
/// sheet, and a sheet at the root leaves the address as written.
pub(crate) fn abshref(sheet_href: &str, url: &str) -> String {
    if has_scheme(url) {
        return url.to_owned();
    }
    let (path, frag) = match url.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (url, None),
    };
    if path.is_empty() {
        return match frag {
            Some(f) if !f.is_empty() => format!("{sheet_href}#{f}"),
            _ => sheet_href.to_owned(),
        };
    }
    if !sheet_href.contains('/') {
        return url.to_owned();
    }
    if url.starts_with('/') {
        return normpath(url);
    }
    normpath(&format!("{}/{url}", dirname(sheet_href)))
}

/// `href`, written relative to the sheet at `base`, made relative to the sheet `base` is
/// relative to: how kgcss's `resolve_imports` rewrites an imported sheet's addresses and
/// nested imports (`urljoin` with the import's address).
pub(crate) fn rel_join(base: &str, href: &str) -> String {
    if has_scheme(href) || href.starts_with('/') || href.starts_with('#') {
        return href.to_owned();
    }
    let dir = dirname(base);
    if dir.is_empty() {
        return href.to_owned();
    }
    normpath(&format!("{dir}/{href}"))
}

/// An `@import`'s address relative to the top sheet, written one way: `./p.css`, `a/../p.css`
/// and `p.css` are the same sheet (kgcss resolves each against the importing sheet's
/// address to `p.css`, probed in calibre 9.21). An address with a scheme is kept as written.
pub(crate) fn import_key(href: &str) -> String {
    if has_scheme(href) {
        href.to_owned()
    } else {
        normpath(href)
    }
}

/// What a declaration list does after a rule nested in it. In a style rule the declarations
/// that follow belong to a nested declarations rule, which Calibre's `StylizerRules` does not
/// read; in an `@font-face` or `@page` rule and a `style` attribute they go on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterRule {
    Dropped,
    Kept,
}

/// A declaration list (a rule's block, a `style` attribute) read into kgcss's form, each
/// address passed through `urls`. With a `budget`, each declaration is charged as it is read
/// and reading stops when the budget runs out (the caller then refuses the sheet).
pub(crate) fn declarations(
    input: &mut Parser<'_, '_>,
    budget: Option<&Budget>,
    urls: Option<&dyn Fn(&str) -> String>,
    after_rule: AfterRule,
) -> Decls {
    let mut list = Vec::new();
    let mut collector = Collector {
        out: &mut list,
        budget,
        urls,
        drop_after_rule: after_rule == AfterRule::Dropped,
        after_rule: false,
    };
    let mut items = RuleBodyParser::new(input, &mut collector);
    while items.next().is_some() {
        if budget.is_some_and(Budget::over) {
            // The sheet is refused: what was read is not needed.
            return Decls::new();
        }
    }
    dedupe(list)
}

/// A property name as kgcss keeps it (`normalize_name`): an ASCII name in lower case, a
/// custom property's (`--X`) and one with other letters (`CÖLOR`) as written.
fn property_name(name: &str) -> String {
    if name.starts_with("--") || !name.is_ascii() {
        name.to_owned()
    } else {
        name.to_ascii_lowercase()
    }
}

/// A declaration's value as CSS Syntax 3's "consume a declaration" reads it, `input` just past
/// the colon: where its text starts and ends, with white space and comments at either end and
/// a final `!important` (any spacing or comments around the `!`, the word in any ASCII case)
/// left out, and whether it is important. `Err` where it is not a declaration: a `{}` block
/// beside anything else in a property that is not custom (cssparser then reads the text as a
/// nested rule).
pub(crate) fn read_value<'i>(
    input: &mut Parser<'i, '_>,
    custom: bool,
) -> Result<(SourcePosition, SourcePosition, bool), ()> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum What {
        Bang,
        Important,
        Other,
    }
    let here = input.position();
    // The last three items that are not white space or comments: where each starts and ends.
    let mut last = [(here, here, What::Other); 3];
    let mut count = 0usize;
    let mut first = None;
    let mut curly = false;
    loop {
        let start = input.position();
        let Ok(tok) = input.next_including_whitespace_and_comments() else {
            break;
        };
        let what = match tok {
            Token::WhiteSpace(_) | Token::Comment(_) => continue,
            Token::Delim('!') => What::Bang,
            Token::Ident(word) if word.eq_ignore_ascii_case("important") => What::Important,
            _ => What::Other,
        };
        curly |= matches!(tok, Token::CurlyBracketBlock);
        if matches!(
            tok,
            Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock
        ) {
            // Read past the block now, so its end is known. `cssparser` skips a block without
            // recursion.
            let _ = input.parse_nested_block(|_| Ok::<(), ParseError<'i, ()>>(()));
        }
        first.get_or_insert(start);
        last = [last[1], last[2], (start, input.position(), what)];
        count += 1;
    }
    let important = count >= 2 && last[1].2 == What::Bang && last[2].2 == What::Important;
    let kept = if important { count - 2 } else { count };
    if curly && kept > 1 && !custom {
        return Err(());
    }
    let start = first.unwrap_or(here);
    let end = match (kept, important) {
        (0, _) => start,
        (_, true) => last[0].1,
        (_, false) => last[2].1,
    };
    Ok((start, end, important))
}

/// The declarations of a `style` attribute as Calibre reads them (`stylizer.py`
/// `Style._apply_style_attr`): kgcss's `parse_style`, then every property whose name starts
/// with `mso-`, `panose-`, `text-underline` or `tab-interval` (`Style.MS_PAT`, matched on the
/// name kgcss keeps) removed.
pub fn parse_style_attr(text: &str) -> Decls {
    style_attr(text, None)
}

/// [`parse_style_attr`], each address made book-absolute from the document at `href`, as
/// `_apply_style_attr` does with `replace_urls(style, item.abshref)`.
pub(crate) fn style_attr_in(text: &str, href: &str) -> Decls {
    style_attr(text, Some(&|u: &str| abshref(href, u)))
}

fn style_attr(text: &str, urls: Option<&dyn Fn(&str) -> String>) -> Decls {
    const MS: [&str; 4] = ["mso-", "panose-", "text-underline", "tab-interval"];
    let text = before_stray_brace(text);
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    let mut decls = declarations(&mut p, None, urls, AfterRule::Kept);
    decls.retain(|(name, _)| !MS.iter().any(|m| name.starts_with(m)));
    decls
}

/// `text` up to its first `}` outside any block, string or comment: there kgcss's
/// `parse_style`, which reads a block's contents, stops.
fn before_stray_brace(text: &str) -> &str {
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    loop {
        let at = p.position();
        match p.next_including_whitespace_and_comments() {
            Err(_) => return text,
            Ok(Token::CloseCurlyBracket) => return &text[..at.byte_index()],
            Ok(_) => {}
        }
    }
}

/// A declaration list as `flatten_style` reads kgcss's (probed in calibre 9.21): each name
/// once, in the order of its last declaration, with its last `!important` value, else its
/// last value. In place, names not copied: the positions sorted by name (stably) give each
/// name's declarations in order.
fn dedupe(mut list: Decls) -> Decls {
    if list.len() < 2 {
        return list;
    }
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| list[a].0.cmp(&list[b].0));
    let mut keep = vec![false; list.len()];
    // (an earlier `!important` declaration, the last of its name) where the first wins.
    let mut moves = Vec::new();
    for group in order.chunk_by(|&a, &b| list[a].0 == list[b].0) {
        let last = group[group.len() - 1];
        if let Some(&from) = group.iter().rev().find(|&&i| list[i].1.important)
            && from != last
        {
            moves.push((from, last));
        }
        keep[last] = true;
    }
    for (from, last) in moves {
        let value = std::mem::take(&mut list[from].1.value);
        list[last].1 = Decl {
            value,
            important: true,
        };
    }
    let mut i = 0;
    list.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    list
}

/// Gathers the declarations of a declaration list, in order, repeats included.
struct Collector<'a> {
    out: &'a mut Decls,
    budget: Option<&'a Budget>,
    urls: Option<&'a dyn Fn(&str) -> String>,
    drop_after_rule: bool,
    /// A nested rule has been read.
    after_rule: bool,
}

impl<'i> DeclarationParser<'i> for Collector<'_> {
    type Declaration = ();
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
        _start: &ParserState,
    ) -> Result<(), ParseError<'i, ()>> {
        let name = property_name(&name);
        let custom = name.starts_with("--");
        let all = input.position();
        let (from, to, important) =
            read_value(input, custom).map_err(|()| input.new_custom_error(()))?;
        if let Some(budget) = self.budget
            && !budget.charge(0, decl_units(&name, input.slice_from(all).len()))
        {
            return Ok(());
        }
        if self.after_rule && self.drop_after_rule {
            return Ok(());
        }
        // A value nested too deep is dropped.
        let text = input.slice(from..input.position());
        let len = to.byte_index() - from.byte_index();
        if let Some(value) = write(text, len, !custom, self.urls) {
            self.out.push((name, Decl { value, important }));
        }
        Ok(())
    }
}

/// A rule nested in the list, which Calibre does not read: its text is skipped.
impl<'i> AtRuleParser<'i> for Collector<'_> {
    type Prelude = ();
    type AtRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        _name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        while input.next().is_ok() {}
        Ok(())
    }

    fn rule_without_block(&mut self, _prelude: (), _start: &ParserState) -> Result<(), ()> {
        self.after_rule = true;
        Ok(())
    }

    fn parse_block<'t>(
        &mut self,
        _prelude: (),
        _start: &ParserState,
        _input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        self.after_rule = true;
        Ok(())
    }
}

impl<'i> QualifiedRuleParser<'i> for Collector<'_> {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude<'t>(&mut self, input: &mut Parser<'i, 't>) -> Result<(), ParseError<'i, ()>> {
        while input.next().is_ok() {}
        Ok(())
    }

    fn parse_block<'t>(
        &mut self,
        _prelude: (),
        _start: &ParserState,
        _input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        self.after_rule = true;
        Ok(())
    }
}

impl<'i> RuleBodyItemParser<'i, (), ()> for Collector<'_> {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}
