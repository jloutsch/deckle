// SPDX-License-Identifier: GPL-3.0-only
//! The `font` shorthand as calibre 9.21 expands it: kgcss 1.5.0's `kgcss.shorthands`
//! `expand_font`, which reads the value with `kgcss.fonts.parse_font` and writes the families
//! back with `serialize_font_family`. Read from kgcss's bytecode in calibre 9.21 and checked
//! against it (`tests/it/css_normalize.rs`).

use super::grammar::{
    Component, Kind, MathType, components, is_angle, is_length_percentage, is_number, keyword,
    math_type,
};

/// `FONT_LONGHANDS` with calibre's `SHORTHAND_INITIAL_VALUES` for them, in their order.
const FONT_INITIAL: [(&str, &str); 7] = [
    ("font-style", "normal"),
    ("font-variant", "normal"),
    ("font-weight", "normal"),
    ("font-stretch", "normal"),
    ("font-size", "medium"),
    ("line-height", "normal"),
    ("font-family", "serif"),
];

/// `SYSTEM_FONTS`: a `font` of one of these alone sets every part to its initial value.
const SYSTEM_FONTS: [&str; 6] = [
    "caption",
    "icon",
    "menu",
    "message-box",
    "small-caption",
    "status-bar",
];

/// `BEFORE_SIZE`: the parts that may come before the size, in their order.
const BEFORE_SIZE: [&str; 4] = ["font-style", "font-variant", "font-weight", "font-stretch"];

/// `BEFORE_SIZE_KEYWORDS`.
fn before_size_keyword(k: &str) -> Option<&'static str> {
    Some(match k {
        "italic" | "left" | "right" => "font-style",
        "small-caps" => "font-variant",
        "bold" | "bolder" | "lighter" => "font-weight",
        "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed"
        | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded" => "font-stretch",
        _ => return None,
    })
}

const FONT_SIZES: [&str; 10] = [
    "large",
    "larger",
    "medium",
    "small",
    "smaller",
    "x-large",
    "x-small",
    "xx-large",
    "xx-small",
    "xxx-large",
];
const NOT_FAMILY_WORDS: [&str; 6] = [
    "default",
    "inherit",
    "initial",
    "revert",
    "revert-layer",
    "unset",
];
const GENERIC_FAMILIES: [&str; 6] = [
    "serif",
    "sans-serif",
    "sansserif",
    "cursive",
    "fantasy",
    "monospace",
];

/// `font_weight`: `bold`, `bolder`, `lighter`, `normal`, a math function giving a number, or a
/// number from 1 to 1000.
fn font_weight(c: &Component) -> bool {
    keyword(c).is_some_and(|k| matches!(k.as_str(), "bold" | "bolder" | "lighter" | "normal"))
        || math_type(c) == Some(MathType::Number)
        || matches!(c.kind, Kind::Number { value } if (1.0..=1000.0).contains(&value))
}

/// `font_size`.
fn font_size(c: &Component) -> bool {
    keyword(c).is_some_and(|k| FONT_SIZES.contains(&k.as_str()) || k == "math")
        || is_length_percentage(c, true)
}

/// `line_height`.
fn line_height(c: &Component) -> bool {
    keyword(c).is_some_and(|k| k == "normal") || is_number(c, true) || is_length_percentage(c, true)
}

/// `font_family`: the families between commas each a string alone or identifiers none of
/// which is a reserved word; no other separator.
fn font_family(items: &[Component]) -> bool {
    if items
        .iter()
        .any(|c| matches!(c.kind, Kind::Separator(s) if s != ','))
    {
        return false;
    }
    items
        .split(|c| matches!(c.kind, Kind::Separator(_)))
        .all(|name| match name {
            [
                Component {
                    kind: Kind::String(_),
                    ..
                },
            ] => true,
            [] => false,
            _ => name.iter().all(|c| {
                matches!(c.kind, Kind::Ident(_))
                    && !keyword(c).is_some_and(|k| NOT_FAMILY_WORDS.contains(&k.as_str()))
            }),
        })
}

/// What `parse_font` reads: the parts found before the size, the size, the line height and
/// the families.
type Parts = Vec<(&'static str, String)>;

/// `kgcss.fonts.parse_font`: `None` where the value is not a `font` (`{}`).
fn parse_font(text: &str) -> Option<(Parts, Vec<String>)> {
    let items = components(text);
    let text_of = |c: &Component| keyword(c).unwrap_or_else(|| c.css_text.clone());
    let mut found: Parts = Vec::new();
    let has = |found: &Parts, name: &str| found.iter().any(|(n, _)| *n == name);
    let mut normals = 0usize;
    let mut pos = 0;
    while pos < items.len() {
        let c = &items[pos];
        let k = keyword(c);
        if k.as_deref() == Some("normal") {
            normals += 1;
        } else if k.as_deref() == Some("oblique") && !has(&found, "font-style") {
            if items.get(pos + 1).is_some_and(|a| is_angle(a, 90.0)) {
                pos += 1;
                found.push(("font-style", format!("oblique {}", items[pos].css_text)));
            } else {
                found.push(("font-style", "oblique".to_owned()));
            }
        } else {
            let name = match &k {
                Some(k) => before_size_keyword(k),
                None => font_weight(c).then_some("font-weight"),
            };
            match name {
                Some(name) if !has(&found, name) => found.push((name, text_of(c))),
                _ => break,
            }
        }
        pos += 1;
    }
    if found.len() + normals > 4 {
        return None;
    }
    let mut ans: Parts = Vec::new();
    for name in BEFORE_SIZE {
        if let Some((_, v)) = found.iter().find(|(n, _)| *n == name) {
            ans.push((name, v.clone()));
        } else if normals > 0 {
            normals -= 1;
            ans.push((name, "normal".to_owned()));
        }
    }
    let size = items.get(pos).filter(|c| font_size(c))?;
    ans.push(("font-size", text_of(size)));
    pos += 1;
    if items
        .get(pos)
        .is_some_and(|c| matches!(c.kind, Kind::Separator('/')))
    {
        let height = items.get(pos + 1).filter(|c| line_height(c))?;
        ans.push(("line-height", text_of(height)));
        pos += 2;
    }
    let family = &items[pos.min(items.len())..];
    if family.is_empty() || !font_family(family) {
        return None;
    }
    let names = family
        .split(|c| matches!(c.kind, Kind::Separator(_)))
        .map(|name| match name {
            [
                Component {
                    kind: Kind::String(s),
                    ..
                },
            ] => s.clone(),
            _ => name
                .iter()
                .filter_map(|c| match &c.kind {
                    Kind::Ident(v) => Some(v.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect();
    Some((ans, names))
}

/// `serialize_single_font_family`: a generic family in lower case (`sansserif` as
/// `sans-serif`), a plain name (`[a-zA-Z][a-zA-Z0-9_-]*`, not a reserved word) as it is, any
/// other as a string.
fn serialize_family(name: &str) -> String {
    let lower = name.to_lowercase();
    if GENERIC_FAMILIES.contains(&lower.as_str()) {
        return if lower == "sansserif" {
            "sans-serif".to_owned()
        } else {
            lower
        };
    }
    let b = name.as_bytes();
    let simple = b.first().is_some_and(u8::is_ascii_alphabetic)
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-');
    if simple && !NOT_FAMILY_WORDS.contains(&lower.as_str()) {
        name.to_owned()
    } else {
        serialize_string(name)
    }
}

/// `kgcss.escaping.serialize_string`: in double quotes, `"` and `\` escaped, a control
/// character written as its code (`\a `), NUL as U+FFFD.
fn serialize_string(s: &str) -> String {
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

/// `expand_font(text, items, initial)`: the seven parts of `font`, in their order, or `None`
/// where kgcss cannot read the value (the declaration is then kept whole). `items` are the
/// value's components without separators.
pub(crate) fn expand_font(text: &str, items: &[Component]) -> Option<Vec<(String, String)>> {
    let initial = || {
        FONT_INITIAL
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<Vec<_>>()
    };
    if let [c] = items
        && keyword(c).is_some_and(|k| SYSTEM_FONTS.contains(&k.as_str()))
    {
        return Some(initial());
    }
    let (parts, names) = parse_font(text)?;
    let mut out = initial();
    for (name, value) in parts {
        if let Some(slot) = out.iter_mut().find(|(k, _)| k == name) {
            slot.1 = value;
        }
    }
    let family = names
        .iter()
        .map(|n| serialize_family(n))
        .collect::<Vec<_>>()
        .join(", ");
    if let Some(slot) = out.iter_mut().find(|(k, _)| k == "font-family") {
        slot.1 = family;
    }
    Some(out)
}
