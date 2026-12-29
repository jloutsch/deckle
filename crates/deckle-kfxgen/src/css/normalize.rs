// SPDX-License-Identifier: GPL-3.0-only
//! A rule's declarations as Calibre's Stylizer keeps them (`stylizer.py`
//! `StylizerRules.flatten_style`, with `normalize_css.py`'s normalizers): shorthands expanded,
//! font-size keywords turned into `rem`, `-epub-` properties copied (phase 2 plan, Task 6).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use cssparser::{Parser, ParserInput, Token};
use regex::Regex;

use super::font_shorthand::expand_font;
use super::grammar::{CSS_WIDE_KEYWORDS, Component, Kind, components, keyword, matches};
use super::{Decl, Decls};

/// The output profile Calibre's Stylizer measures with: font sizes and the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// The base font size, in points.
    pub fbase: f64,
    pub dpi: f64,
    /// The screen in pixels (`width`, `height`): what `Style.width` and `Style.height` give
    /// where a size does not read, as they are, not in points.
    pub width_px: f64,
    pub height_px: f64,
    pub width_pts: f64,
    pub height_pts: f64,
    /// The font-size keywords, `xx-small` to `xx-large`, in points.
    pub fnames: [(&'static str, f64); 7],
    /// The sizes of HTML's `<font size="1">` to `size="7"`, in points.
    pub fnums: [f64; 7],
}

/// Calibre's `default` output profile, which the Stylizer uses whatever the conversion's
/// output profile is (`Stylizer.__init__`): `customize/profiles.py` `Plugin`'s `fbase`,
/// `font_sizes` zipped with `FONT_SIZES`, and a 1600 × 1200 screen at 100 dpi in points.
pub const DEFAULT_PROFILE: Profile = Profile {
    fbase: 12.0,
    dpi: 100.0,
    width_px: 1600.0,
    height_px: 1200.0,
    width_pts: 1152.0,
    height_pts: 864.0,
    fnames: [
        ("xx-small", 5.0),
        ("x-small", 7.0),
        ("small", 9.0),
        ("medium", 12.0),
        ("large", 13.5),
        ("x-large", 17.0),
        ("xx-large", 20.0),
    ],
    fnums: [5.0, 9.0, 12.0, 13.5, 17.0, 20.0, 22.0],
};

/// The most declarations [`normalize`] makes of one declaration of `name`: its parts for a
/// shorthand, the `-webkit-` and unprefixed copies for an `-epub-` one, else 1.
pub(crate) fn expanded_len(name: &str) -> usize {
    match name {
        "border" => 12,
        "font" => 7,
        "margin" | "padding" | "border-style" | "border-width" | "border-color" => 4,
        "border-top" | "border-right" | "border-bottom" | "border-left" | "list-style" => 3,
        "-epub-writing-mode"
        | "-epub-text-emphasis"
        | "-epub-text-emphasis-color"
        | "-epub-text-emphasis-position"
        | "-epub-text-emphasis-style" => 2,
        _ => 1,
    }
}

/// `StylizerRules.flatten_style` applied to declarations [`super::parse_sheet`] or
/// [`super::parse_style_attr`] read:
///
/// - `margin`, `padding`, `border`, `border-{top,right,bottom,left}`, `border-style`,
///   `border-width`, `border-color`, `list-style` and `font` become their parts, as calibre
///   9.21's `normalize_shorthand` (kgcss's `expand_shorthand`) gives them; one kgcss cannot read
///   (`font: 12pt`, `margin: foo`) is kept whole, and `background`, `text-decoration` and
///   `outline` always are.
///   A part takes the place of an earlier declaration of it, and is `!important` when its
///   shorthand is or when an earlier declaration of it was (Calibre's set of important names
///   only grows).
/// - A `font-size` keyword (`normal` read as `medium`, `smallest` as `xx-small`) becomes
///   `{:.1}rem` of the profile's size over `fbase`; the test is case-sensitive, so `LARGE`
///   stays.
/// - `-epub-writing-mode` and `-epub-text-emphasis*` move to the end as their `-webkit-` and
///   unprefixed names, where those are not set (`cleanup_epub_prefixed_properties`).
///
/// A longhand's value no rule reads (`margin-left: foo`) is kept as it is. `decls` hold each name once,
/// as [`super::parse_sheet`] and [`super::parse_style_attr`] give them.
pub fn normalize(decls: Decls, profile: &Profile) -> Decls {
    debug_assert!(
        decls
            .iter()
            .map(|(k, _)| k)
            .collect::<std::collections::HashSet<_>>()
            .len()
            == decls.len(),
        "normalize takes each name once"
    );
    let mut style = Style::default();
    for (name, d) in decls {
        match expand(&name, &d.value) {
            Some(parts) => {
                for (k, v) in parts {
                    style.set(k, v, d.important);
                }
            }
            None => style.set(name, d.value, d.important),
        }
    }
    if let Some(&i) = style.at.get("font-size") {
        let size = style.v[i].1.value.as_str();
        let size = match size {
            "normal" => "medium",
            "smallest" => "xx-small",
            s => s,
        };
        if let Some((_, pts)) = profile.fnames.iter().find(|(n, _)| *n == size) {
            style.v[i].1.value = format!("{:.1}rem", pts / profile.fbase);
        }
    }
    style.cleanup_epub_prefixed();
    style.v
}

/// The names a shorthand or an `-epub-` property becomes: the only names [`normalize`] can set
/// twice, since its input holds each name once.
static PART_NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| {
    const EDGES: [&str; 4] = ["top", "right", "bottom", "left"];
    let mut names = HashSet::new();
    for edge in EDGES {
        names.insert(format!("margin-{edge}"));
        names.insert(format!("padding-{edge}"));
        for part in ["color", "style", "width"] {
            names.insert(format!("border-{edge}-{part}"));
        }
    }
    for name in [
        "list-style-type",
        "list-style-position",
        "list-style-image",
        "font-style",
        "font-variant",
        "font-weight",
        "font-size",
        "line-height",
        "font-family",
        "font-stretch",
    ] {
        names.insert(name.to_owned());
    }
    for name in EPUB_PREFIXED {
        names.insert(name.to_owned());
        names.insert(format!("-webkit-{name}"));
    }
    names
});

/// The properties `cleanup_epub_prefixed_properties` copies from their `-epub-` names.
const EPUB_PREFIXED: [&str; 5] = [
    "writing-mode",
    "text-emphasis",
    "text-emphasis-color",
    "text-emphasis-position",
    "text-emphasis-style",
];

/// A Python dict of declarations: a name set again keeps its place. Only [`PART_NAMES`] can be
/// set again, so only they are looked up; any other name is added at the end.
#[derive(Default)]
struct Style {
    v: Decls,
    at: HashMap<String, usize>,
}

impl Style {
    fn set(&mut self, name: String, value: String, important: bool) {
        if !PART_NAMES.contains(&name) {
            self.v.push((name, Decl { value, important }));
            return;
        }
        match self.at.get(&name) {
            Some(&i) => {
                let d = &mut self.v[i].1;
                d.value = value;
                d.important |= important;
            }
            None => {
                self.at.insert(name.clone(), self.v.len());
                self.v.push((name, Decl { value, important }));
            }
        }
    }

    /// `stylizer.py` `cleanup_epub_prefixed_properties`.
    fn cleanup_epub_prefixed(&mut self) {
        let found: Vec<String> = self
            .v
            .iter()
            .map(|(k, _)| k)
            .filter(|k| {
                k.strip_prefix("-epub-")
                    .is_some_and(|u| EPUB_PREFIXED.contains(&u))
            })
            .cloned()
            .collect();
        for x in found {
            let Some(pos) = self.v.iter().position(|(k, _)| *k == x) else {
                continue;
            };
            let (_, d) = self.v.remove(pos);
            self.at = self
                .v
                .iter()
                .enumerate()
                .filter(|(_, (k, _))| PART_NAMES.contains(k))
                .map(|(i, (k, _))| (k.clone(), i))
                .collect();
            let unprefixed = &x["-epub-".len()..];
            for key in [format!("-webkit-{unprefixed}"), unprefixed.to_owned()] {
                if !self.at.contains_key(&key) {
                    // A plain dict assignment: not marked important.
                    self.set(key, d.value.clone(), false);
                }
            }
        }
    }
}

/// `SHORTHAND_INITIAL_VALUES` (calibre's `normalize_css.py`) for the parts a border side and
/// `list-style` leave out.
fn initial(name: &str) -> &'static str {
    if name.ends_with("-width") {
        "medium"
    } else if name.ends_with("-style") {
        "none"
    } else if name.ends_with("-color") {
        "currentColor"
    } else {
        match name {
            "list-style-type" => "disc",
            "list-style-position" => "outside",
            _ => "none",
        }
    }
}

const EDGES: [&str; 4] = ["top", "right", "bottom", "left"];
const BORDER_PARTS: [&str; 3] = ["width", "style", "color"];

/// `kgcss.shorthands.expand_shorthand(name, value, SHORTHAND_INITIAL_VALUES, initial=True,
/// quirks_mode=True)`, as calibre 9.21's `normalize_shorthand` calls it: the parts a
/// shorthand sets, in kgcss's order, or `None` for a property that is not one of the
/// shorthands below or a value kgcss cannot read as it (the declaration is then kept whole).
fn expand(name: &str, value: &str) -> Option<Vec<(String, String)>> {
    let names = longhands(name)?;
    let parsed = components(value);
    if name != "font" && parsed.iter().any(|c| matches!(c.kind, Kind::Separator(_))) {
        return None;
    }
    let items: Vec<Component> = parsed
        .into_iter()
        .filter(|c| !matches!(c.kind, Kind::Separator(_)))
        .collect();
    if items.is_empty() {
        return None;
    }
    if items.iter().any(|c| {
        matches!(&c.kind, Kind::Function { name, .. }
            if ["var", "env", "attr"].iter().any(|f| name.eq_ignore_ascii_case(f)))
    }) {
        return None;
    }
    let wide = |c: &Component| keyword(c).filter(|k| CSS_WIDE_KEYWORDS.contains(&k.as_str()));
    if let [c] = items.as_slice()
        && let Some(k) = wide(c)
    {
        return Some(names.into_iter().map(|n| (n, k.clone())).collect());
    }
    if items.iter().any(|c| wide(c).is_some()) {
        return None;
    }
    match name {
        "margin" | "padding" | "border-style" | "border-width" | "border-color" => {
            expand_edges(name, &names, &items)
        }
        "border" => expand_border_edge(&EDGES, &items),
        "list-style" => expand_list_style(&items),
        "font" => expand_font(value, &items),
        _ => {
            let side = name.strip_prefix("border-")?;
            expand_border_edge(&[side], &items)
        }
    }
}

/// `LONGHANDS[name]`: the parts of each shorthand kgcss expands.
fn longhands(name: &str) -> Option<Vec<String>> {
    Some(match name {
        "margin" | "padding" => EDGES.iter().map(|e| format!("{name}-{e}")).collect(),
        "border-style" | "border-width" | "border-color" => {
            let part = &name["border-".len()..];
            EDGES.iter().map(|e| format!("border-{e}-{part}")).collect()
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            BORDER_PARTS.iter().map(|p| format!("{name}-{p}")).collect()
        }
        "border" => EDGES
            .iter()
            .flat_map(|e| BORDER_PARTS.iter().map(move |p| format!("border-{e}-{p}")))
            .collect(),
        "list-style" => ["list-style-type", "list-style-position", "list-style-image"]
            .map(str::to_owned)
            .to_vec(),
        "font" => [
            "font-style",
            "font-variant",
            "font-weight",
            "font-stretch",
            "font-size",
            "line-height",
            "font-family",
        ]
        .map(str::to_owned)
        .to_vec(),
        _ => return None,
    })
}

/// `matches(name, c)`, `false` for a name with no grammar.
fn fits(name: &str, c: &Component) -> bool {
    matches(name, c) == Some(true)
}

/// `matches_longhand(name, c, quirks_mode=True)`: what `name` takes, or, outside `list-style`,
/// `border-` and `font-`, any bare number.
fn fits_longhand(name: &str, c: &Component) -> bool {
    fits(name, c)
        || (matches!(c.kind, Kind::Number { .. })
            && !["list-style", "border-", "font-"]
                .iter()
                .any(|p| name.starts_with(p)))
}

/// `matches_width(name, c, quirks_mode=True)`: what `name` takes, or, for a width, a bare
/// number not below zero.
fn fits_width(name: &str, c: &Component) -> bool {
    fits(name, c)
        || (name.ends_with("-width") && matches!(c.kind, Kind::Number { value } if value >= 0.0))
}

/// `expand_edges`: one to four values for the four sides, each one the first side's grammar
/// takes; two give top and bottom, then left and right; three top, sides, bottom.
fn expand_edges(
    name: &str,
    names: &[String],
    items: &[Component],
) -> Option<Vec<(String, String)>> {
    if !(1..=4).contains(&items.len()) {
        return None;
    }
    let first = &names[0];
    let ok = |c: &Component| {
        if name == "border-width" {
            fits_width(first, c)
        } else {
            fits_longhand(first, c)
        }
    };
    if !items.iter().all(ok) {
        return None;
    }
    let mut t: Vec<&str> = items.iter().map(|c| c.css_text.as_str()).collect();
    while t.len() < 4 {
        let from = if t.len() == 3 { 1 } else { 0 };
        t.push(t[from]);
    }
    Some(
        names
            .iter()
            .cloned()
            .zip(t.into_iter().map(str::to_owned))
            .collect(),
    )
}

/// `assign(names, items, check)`: each item given to the first name not yet given one that
/// takes it; `None` when one is taken by no name.
fn assign<'n>(
    names: &[&'n str],
    items: &[&Component],
    check: impl Fn(&str, &Component) -> bool,
) -> Option<Vec<(&'n str, String)>> {
    let mut ans: Vec<(&str, String)> = Vec::new();
    for c in items {
        let name = names
            .iter()
            .find(|n| !ans.iter().any(|(a, _)| a == *n) && check(n, c))?;
        ans.push((name, c.css_text.clone()));
    }
    Some(ans)
}

/// `expand_border_edge(edges, items)`: one to three of a width, a style and a colour in any
/// order, given to each side in `edges` (width, style, colour), the rest initial.
fn expand_border_edge(edges: &[&str], items: &[Component]) -> Option<Vec<(String, String)>> {
    if !(1..=3).contains(&items.len()) {
        return None;
    }
    let refs: Vec<&Component> = items.iter().collect();
    let parts = assign(&BORDER_PARTS, &refs, |p, c| {
        fits_width(&format!("border-top-{p}"), c)
    })?;
    Some(
        edges
            .iter()
            .flat_map(|e| {
                let parts = &parts;
                BORDER_PARTS.iter().map(move |p| {
                    let name = format!("border-{e}-{p}");
                    let value = parts
                        .iter()
                        .find(|(n, _)| n == p)
                        .map_or_else(|| initial(&name).to_owned(), |(_, v)| v.clone());
                    (name, value)
                })
            })
            .collect(),
    )
}

/// `expand_list_style`: a position, an image and a type in any order, up to three; each
/// `none` fills the image or the type not given (both when one `none` is left for two).
fn expand_list_style(items: &[Component]) -> Option<Vec<(String, String)>> {
    const NAMES: [&str; 3] = ["list-style-position", "list-style-image", "list-style-type"];
    let is_none = |c: &Component| keyword(c).as_deref() == Some("none");
    let nones = items.iter().filter(|c| is_none(c)).count();
    let rest: Vec<&Component> = items.iter().filter(|c| !is_none(c)).collect();
    let mut ans = assign(&NAMES, &rest, fits)?;
    if items.len() > 3 {
        return None;
    }
    let free: Vec<&str> = ["list-style-image", "list-style-type"]
        .into_iter()
        .filter(|n| !ans.iter().any(|(a, _)| a == n))
        .collect();
    if nones > free.len() {
        return None;
    }
    if nones > 0 {
        for n in free {
            ans.push((n, "none".to_owned()));
        }
    }
    Some(
        ["list-style-type", "list-style-position", "list-style-image"]
            .iter()
            .map(|n| {
                let v = ans
                    .iter()
                    .find(|(a, _)| a == n)
                    .map_or_else(|| initial(n).to_owned(), |(_, v)| v.clone());
                ((*n).to_owned(), v)
            })
            .collect(),
    )
}

/// The items of a value css_parser wrote, as its `PropertyValue` lists them: each top-level
/// value (a function or `url()` whole), without the commas and slashes between them.
pub(crate) fn primitives(value: &str) -> Vec<&str> {
    let mut input = ParserInput::new(value);
    let mut p = Parser::new(&mut input);
    let mut out = Vec::new();
    loop {
        p.skip_whitespace();
        let start = p.position();
        let Ok(tok) = p.next_including_whitespace() else {
            break;
        };
        if matches!(tok, Token::Comma | Token::Delim('/')) {
            continue;
        }
        if matches!(
            tok,
            Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock
        ) {
            let _ = p.parse_nested_block(|_| Ok::<(), cssparser::ParseError<'_, ()>>(()));
        }
        out.push(p.slice_from(start));
    }
    out
}

/// A css_parser profile pattern, matched whole and without regard to case.
fn pattern(body: &str) -> Regex {
    crate::fixed_regex(&format!("(?i)^(?:{body})$"))
}

/// css_parser 1.1.1's macros, as its `profile` object holds them (`_TOKEN_MACROS`, the CSS
/// Color Module Level 3 `color`).
const NUM: &str = r"-?\d+|-?\d*\.\d+";
const NAMED_COLOR: &str = "currentcolor|transparent|aqua|black|blue|fuchsia|gray|green|lime|maroon|navy|olive|orange|purple|red|silver|teal|white|yellow";
const X11_COLOR: &str = "aliceblue|antiquewhite|aqua|aquamarine|azure|beige|bisque|black|blanchedalmond|blue|blueviolet|brown|burlywood|cadetblue|chartreuse|chocolate|coral|cornflowerblue|cornsilk|crimson|cyan|darkblue|darkcyan|darkgoldenrod|darkgray|darkgreen|darkgrey|darkkhaki|darkmagenta|darkolivegreen|darkorange|darkorchid|darkred|darksalmon|darkseagreen|darkslateblue|darkslategray|darkslategrey|darkturquoise|darkviolet|deeppink|deepskyblue|dimgray|dimgrey|dodgerblue|firebrick|floralwhite|forestgreen|fuchsia|gainsboro|ghostwhite|gold|goldenrod|gray|green|greenyellow|grey|honeydew|hotpink|indianred|indigo|ivory|khaki|lavender|lavenderblush|lawngreen|lemonchiffon|lightblue|lightcoral|lightcyan|lightgoldenrodyellow|lightgray|lightgreen|lightgrey|lightpink|lightsalmon|lightseagreen|lightskyblue|lightslategray|lightslategrey|lightsteelblue|lightyellow|lime|limegreen|linen|magenta|maroon|mediumaquamarine|mediumblue|mediumorchid|mediumpurple|mediumseagreen|mediumslateblue|mediumspringgreen|mediumturquoise|mediumvioletred|midnightblue|mintcream|mistyrose|moccasin|navajowhite|navy|oldlace|olive|olivedrab|orange|orangered|orchid|palegoldenrod|palegreen|paleturquoise|palevioletred|papayawhip|peachpuff|peru|pink|plum|powderblue|purple|red|rosybrown|royalblue|saddlebrown|salmon|sandybrown|seagreen|seashell|sienna|silver|skyblue|slateblue|slategray|slategrey|snow|springgreen|steelblue|tan|teal|thistle|tomato|turquoise|violet|wheat|white|whitesmoke|yellow|yellowgreen";

static BORDER_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    let int = r"-?\d+";
    let w = r"\s*";
    let rgb = format!(
        r"rgb\({w}{int}{w},{w}{int}{w},{w}{int}{w}\)|rgb\({w}(?:{NUM})%{w},{w}(?:{NUM})%{w},{w}(?:{NUM})%{w}\)"
    );
    let rgba = format!(
        r"rgba\({w}{int}{w},{w}{int}{w},{w}{int}{w},{w}(?:{NUM}){w}\)|rgba\({w}(?:{NUM})%{w},{w}(?:{NUM})%{w},{w}(?:{NUM})%{w},{w}(?:{NUM}){w}\)"
    );
    let hsl = format!(
        r"hsl\({w}{int}{w},{w}(?:{NUM})%{w},{w}(?:{NUM})%{w}\)|hsla\({w}{int}{w},{w}(?:{NUM})%{w},{w}(?:{NUM})%{w},{w}(?:{NUM}){w}\)"
    );
    pattern(&format!(
        "{NAMED_COLOR}|#[0-9a-f]{{3}}|#[0-9a-f]{{6}}|{rgb}|{rgba}|{hsl}|{X11_COLOR}|inherit"
    ))
});
/// Calibre's `validate_color` (`stylizer.py`): css_parser's CSS 2.1 profile reads `value` as
/// a `color`. That profile's pattern is the one above (checked in Calibre 9.18); Python's `$`
/// also matches before a final line feed.
pub(crate) fn is_color(value: &str) -> bool {
    BORDER_COLOR.is_match(value.strip_suffix('\n').unwrap_or(value))
}
