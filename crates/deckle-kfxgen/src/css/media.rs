// SPDX-License-Identifier: GPL-3.0-only
//! Media queries: which `@media` rules, `@import`s and `media` attributes calibre 9.21 keeps
//! (`stylizer.py` `media_ok`, with kgcss 1.5.0's Media Queries 4 reader, `kgcss.media`
//! `media_matches`, read from its bytecode in calibre 9.21 and checked against it in
//! `tests/it/css_sheet.rs`).

use cssparser::{ParseError, Parser, ParserInput, Token};

use super::value::{MAX_NESTING, url_closed};

/// `stylizer.py` `ALLOWED_MEDIA_TYPES`.
const ALLOWED_MEDIA_TYPES: [&str; 4] = ["screen", "all", "aural", "amzn-kf8"];

/// `stylizer.py` `IGNORED_MEDIA_FEATURES`: features that make a query fail.
const IGNORED_MEDIA_FEATURES: [&str; 33] = [
    "width",
    "min-width",
    "max-width",
    "height",
    "min-height",
    "max-height",
    "device-width",
    "min-device-width",
    "max-device-width",
    "device-height",
    "min-device-height",
    "max-device-height",
    "aspect-ratio",
    "min-aspect-ratio",
    "max-aspect-ratio",
    "device-aspect-ratio",
    "min-device-aspect-ratio",
    "max-device-aspect-ratio",
    "color",
    "min-color",
    "max-color",
    "color-index",
    "min-color-index",
    "max-color-index",
    "monochrome",
    "min-monochrome",
    "max-monochrome",
    "-webkit-min-device-pixel-ratio",
    "resolution",
    "min-resolution",
    "max-resolution",
    "scan",
    "grid",
];

/// Whether Calibre applies CSS under this media query (`stylizer.py` `media_ok`): an empty
/// query does, `amzn-mobi` does not, and otherwise kgcss's `media_matches`: a list with no
/// queries matches, as does one in which any comma-separated query matches. A query matches
/// when its media type (in any case) is `screen`, `all`, `aural` or `amzn-kf8` and its
/// condition is true, a feature being true unless it is one of the size, colour or resolution
/// features; `not` turns a known answer round; a condition kgcss cannot read (`(foo bar)`, a
/// function) is unknown, and an unknown answer or a malformed query does not match.
pub fn media_ok(query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if query == "amzn-mobi" {
        return false;
    }
    let items = items(query);
    let mut parts: Vec<&[Item]> = items.split(|i| matches!(i, Item::Comma)).collect();
    if let [only] = parts.as_slice()
        && only.is_empty()
    {
        parts.clear();
    }
    parts.is_empty() || parts.into_iter().any(query_matches)
}

/// A part of a media query as kgcss's `parse_component_value_list` reads it, white space and
/// comments left out (`significant`).
enum Item {
    /// An identifier, lower-cased as kgcss's `keyword` gives it.
    Ident(String),
    Number(f32),
    Dimension,
    /// A delimiter, and whether white space or a comment comes right before it.
    Delim(char, bool),
    Colon,
    Comma,
    /// `( … )`, with its parts; empty past [`MAX_NESTING`] levels.
    Paren(Vec<Item>),
    /// Another block (`[ ]`, `{ }`).
    Block,
    /// A function, and whether the text closes it.
    Function(bool),
    Other,
}

/// The parts of a query or of a block, `depth` levels of brackets down.
fn items(text: &str) -> Vec<Item> {
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    read_items(&mut p, 0)
}

fn read_items(p: &mut Parser<'_, '_>, depth: usize) -> Vec<Item> {
    let mut out = Vec::new();
    let mut spaced = false;
    while let Ok(tok) = p.next_including_whitespace_and_comments() {
        let item = match tok {
            Token::WhiteSpace(_) | Token::Comment(_) => {
                spaced = true;
                continue;
            }
            Token::Ident(v) => Item::Ident(v.to_lowercase()),
            Token::Number { value, .. } => Item::Number(*value),
            Token::Dimension { .. } => Item::Dimension,
            Token::Delim(c) => Item::Delim(*c, spaced),
            Token::Colon => Item::Colon,
            Token::Comma => Item::Comma,
            Token::ParenthesisBlock => {
                let inner = p
                    .parse_nested_block(|p| {
                        // Deeper brackets are read as unknown (DIVERGENCES.md, "CSS nested
                        // past 32 levels").
                        Ok::<_, ParseError<'_, ()>>(if depth < MAX_NESTING {
                            read_items(p, depth + 1)
                        } else {
                            Vec::new()
                        })
                    })
                    .unwrap_or_default();
                Item::Paren(inner)
            }
            Token::SquareBracketBlock | Token::CurlyBracketBlock => Item::Block,
            Token::Function(_) => {
                let start = p.position();
                let _ = p.parse_nested_block(|p| {
                    while p.next().is_ok() {}
                    Ok::<_, ParseError<'_, ()>>(())
                });
                let closed = url_closed(p.slice_from(start));
                Item::Function(closed)
            }
            _ => Item::Other,
        };
        spaced = false;
        out.push(item);
    }
    out
}

/// kgcss's `keyword`: an identifier's lower-cased text.
fn keyword(item: Option<&Item>) -> Option<&str> {
    match item {
        Some(Item::Ident(v)) => Some(v),
        _ => None,
    }
}

/// The value of a condition: true, false, or unknown (`None`), kgcss's `Truth`.
type Truth = Option<bool>;

/// The query is malformed (kgcss's `Malformed`).
struct Malformed;

/// `parse_query` and `MediaQuery.matches`: whether one query of the list matches.
fn query_matches(items: &[Item]) -> bool {
    parse_query(items).unwrap_or(false)
}

fn parse_query(items: &[Item]) -> Result<bool, Malformed> {
    let mut p = Reader { items, pos: 0 };
    if items.is_empty() {
        return Err(Malformed);
    }
    let first = keyword(p.peek());
    let second = keyword(items.get(1));
    if first.is_none() || (first == Some("not") && second.is_none()) {
        let whole = p.condition(true)?;
        if !p.at_end() {
            return Err(Malformed);
        }
        return Ok(whole == Some(true));
    }
    let negated = first == Some("not");
    if matches!(first, Some("not" | "only")) {
        p.pos += 1;
        if second.is_none() {
            return Err(Malformed);
        }
    }
    let media_type = keyword(Some(p.next()?)).unwrap_or_default();
    if matches!(media_type, "only" | "not" | "and" | "or" | "layer") {
        return Err(Malformed);
    }
    let mut condition = None;
    if !p.at_end() {
        if keyword(Some(p.next()?)) != Some("and") {
            return Err(Malformed);
        }
        condition = Some(p.condition(false)?);
        if !p.at_end() {
            return Err(Malformed);
        }
    }
    let mut ans = Some(ALLOWED_MEDIA_TYPES.contains(&media_type));
    if ans == Some(true)
        && let Some(c) = condition
    {
        ans = c;
    }
    if negated {
        ans = ans.map(|a| !a);
    }
    Ok(ans == Some(true))
}

/// kgcss's media query `Parser`, evaluating each condition as it is read (`evaluate`, with
/// Calibre's `media_feature_ok`).
struct Reader<'a> {
    items: &'a [Item],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<&'a Item> {
        self.items.get(self.pos)
    }

    fn next(&mut self) -> Result<&'a Item, Malformed> {
        let item = self.items.get(self.pos).ok_or(Malformed)?;
        self.pos += 1;
        Ok(item)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.items.len()
    }

    /// `condition`: `not` and one condition in brackets, or conditions in brackets joined by
    /// `and` or by `or` (not both; `or` only where `allow_or`).
    fn condition(&mut self, allow_or: bool) -> Result<Truth, Malformed> {
        if keyword(self.peek()) == Some("not") {
            self.pos += 1;
            return Ok(self.in_parens()?.map(|v| !v));
        }
        let first = self.in_parens()?;
        let op = match keyword(self.peek()) {
            Some(op @ ("and" | "or")) => op.to_owned(),
            _ => return Ok(first),
        };
        if op == "or" && !allow_or {
            return Err(Malformed);
        }
        let mut values = vec![first];
        while let Some(k @ ("and" | "or")) = keyword(self.peek()) {
            if k != op {
                return Err(Malformed);
            }
            self.pos += 1;
            values.push(self.in_parens()?);
        }
        Ok(if op == "and" {
            // `MediaAnd`: false if any is false, else unknown if any is unknown.
            if values.contains(&Some(false)) {
                Some(false)
            } else if values.contains(&None) {
                None
            } else {
                Some(true)
            }
        } else if values.contains(&Some(true)) {
            Some(true)
        } else if values.contains(&None) {
            None
        } else {
            Some(false)
        })
    }

    /// `in_parens`: a condition or a feature in brackets; a function, or brackets holding
    /// neither, is unknown (`GeneralEnclosed`).
    fn in_parens(&mut self) -> Result<Truth, Malformed> {
        let content = match self.next()? {
            Item::Function(_) => return Ok(None),
            Item::Paren(content) => content,
            _ => return Err(Malformed),
        };
        let mut inner = Reader {
            items: content,
            pos: 0,
        };
        if let Ok(ans) = inner.condition(true)
            && inner.at_end()
        {
            return Ok(ans);
        }
        Ok(media_feature(content).map(|name| !IGNORED_MEDIA_FEATURES.contains(&name)))
    }
}

/// kgcss's `media_feature`: the name of the feature the brackets' contents test, `(name)`,
/// `(name: value)` or a range (`(name < 10px)`, `(10px < name <= 20px)`); `None` where they
/// are not one.
fn media_feature(items: &[Item]) -> Option<&str> {
    match items {
        [] => return None,
        [one] => return keyword(Some(one)),
        [name, Item::Colon, value @ ..] => {
            let name = keyword(Some(name))?;
            return media_value(value).then_some(name);
        }
        _ => {}
    }
    let mut segments: Vec<&[Item]> = Vec::new();
    let mut ops = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < items.len() {
        match comparison(items, i) {
            None => i += 1,
            Some((op, next)) => {
                segments.push(&items[start..i]);
                ops.push(op);
                start = next;
                i = next;
            }
        }
    }
    segments.push(&items[start..]);
    if segments.iter().any(|s| s.is_empty()) {
        return None;
    }
    fn name(s: &[Item]) -> Option<&str> {
        match s {
            [one] => keyword(Some(one)),
            _ => None,
        }
    }
    match (segments.as_slice(), ops.as_slice()) {
        ([a, b], [_]) => match name(a) {
            Some(n) if media_value(b) => Some(n),
            _ => name(b).filter(|_| media_value(a)),
        },
        ([low, mid, high], [x, y]) => {
            let lt = [x, y].iter().all(|o| o.starts_with('<'));
            let gt = [x, y].iter().all(|o| o.starts_with('>'));
            name(mid).filter(|_| (lt || gt) && media_value(low) && media_value(high))
        }
        _ => None,
    }
}

/// kgcss's `comparison`: the operator at `items[i]` (`=`, `<`, `>`, `<=`, `>=`, the `=` right
/// after its `<` or `>`) and where what follows it starts.
fn comparison(items: &[Item], i: usize) -> Option<(&'static str, usize)> {
    let Item::Delim(c, _) = items.get(i)? else {
        return None;
    };
    let glued_eq = matches!(items.get(i + 1), Some(Item::Delim('=', false)));
    match (c, glued_eq) {
        ('=', _) => Some(("=", i + 1)),
        ('<', true) => Some(("<=", i + 2)),
        ('>', true) => Some((">=", i + 2)),
        ('<', false) => Some(("<", i + 1)),
        ('>', false) => Some((">", i + 1)),
        _ => None,
    }
}

/// kgcss's `media_value`: a number, a dimension, an identifier, a function the text closes,
/// or a ratio of two numbers not below zero (`16/9`).
fn media_value(items: &[Item]) -> bool {
    match items {
        [Item::Number(_) | Item::Dimension | Item::Ident(_) | Item::Function(true)] => true,
        [Item::Number(a), Item::Delim('/', _), Item::Number(b)] => *a >= 0.0 && *b >= 0.0,
        _ => false,
    }
}
