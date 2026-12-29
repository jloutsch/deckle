// SPDX-License-Identifier: GPL-3.0-only
//! The value grammar calibre 9.21 checks a shorthand's parts with: kgcss 1.5.0's
//! `kgcss.cssom.values` components and the `kgcss.grammar` checks `kgcss.shorthands` asks
//! (`matches`, `is_length`, `math_type`, …), and `kgcss.colors.parse_rgba` as far as whether a
//! colour reads. kgcss ships compiled in calibre; what is ported here was read from its
//! bytecode and checked against it with `calibre-debug` (`tests/it/css_normalize.rs`).

use cssparser::{Parser, ParserInput, Token};

use super::value::MAX_NESTING;

/// A component of a value as kgcss's `parse_value` types it. White space and comments are
/// not components.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind {
    /// The name with its escapes resolved.
    Ident(String),
    Number {
        value: f64,
    },
    Dimension {
        value: f64,
        /// The unit with its escapes resolved, as written.
        unit: String,
    },
    Percentage(f64),
    Hash(String),
    /// The text, unquoted.
    String(String),
    Url,
    Function {
        name: String,
        /// The arguments, without their commas and slashes (kgcss's `arguments`).
        args: Vec<Component>,
    },
    /// `,` or `/`.
    Separator(char),
    /// Any other single character: `+`, `*`, `!`, `:`, `=` …
    Operator,
    /// `(…)`, `[…]` or `{…}`.
    Block {
        paren: bool,
        content: Vec<Component>,
    },
    Other,
}

/// A component and its text as written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Component {
    pub kind: Kind,
    pub css_text: String,
}

/// kgcss's `parse_value(text).items`: the components of `text`, separators included.
pub(crate) fn components(text: &str) -> Vec<Component> {
    let mut input = ParserInput::new(text);
    let mut p = Parser::new(&mut input);
    read(&mut p, 0)
}

fn read(p: &mut Parser<'_, '_>, depth: usize) -> Vec<Component> {
    let mut out = Vec::new();
    loop {
        p.skip_whitespace();
        let start = p.position();
        let Ok(tok) = p.next_including_whitespace() else {
            break;
        };
        let tok = tok.clone();
        let nested = |p: &mut Parser<'_, '_>| -> Vec<Component> {
            if depth + 1 > MAX_NESTING {
                let _ = p.parse_nested_block(|_| Ok::<(), cssparser::ParseError<'_, ()>>(()));
                return Vec::new();
            }
            p.parse_nested_block(|p| Ok::<_, cssparser::ParseError<'_, ()>>(read(p, depth + 1)))
                .unwrap_or_default()
        };
        let kind = match &tok {
            Token::Ident(v) => Kind::Ident(v.to_string()),
            Token::Number { .. } => Kind::Number {
                value: number_value(p.slice_from(start)),
            },
            Token::Dimension { unit, .. } => Kind::Dimension {
                value: number_value(p.slice_from(start)),
                unit: unit.to_string(),
            },
            Token::Percentage { .. } => Kind::Percentage(number_value(p.slice_from(start))),
            Token::Hash(v) | Token::IDHash(v) => Kind::Hash(v.to_string()),
            Token::QuotedString(v) => Kind::String(v.to_string()),
            Token::UnquotedUrl(_) => Kind::Url,
            Token::Function(name) => {
                let name = name.to_string();
                let args: Vec<Component> = nested(p)
                    .into_iter()
                    .filter(|c| !matches!(c.kind, Kind::Separator(_)))
                    .collect();
                if name.eq_ignore_ascii_case("url")
                    && matches!(
                        args.as_slice(),
                        [Component {
                            kind: Kind::String(_),
                            ..
                        }]
                    )
                {
                    Kind::Url
                } else {
                    Kind::Function { name, args }
                }
            }
            Token::ParenthesisBlock => Kind::Block {
                paren: true,
                content: nested(p),
            },
            Token::SquareBracketBlock | Token::CurlyBracketBlock => Kind::Block {
                paren: false,
                content: nested(p),
            },
            Token::Comma => Kind::Separator(','),
            Token::Delim('/') => Kind::Separator('/'),
            Token::Semicolon => Kind::Other,
            Token::Delim(_) | Token::Colon => Kind::Operator,
            _ => Kind::Other,
        };
        out.push(Component {
            kind,
            css_text: p.slice_from(start).to_owned(),
        });
    }
    out
}

/// The length of the number at the start of `raw`, as CSS reads one: a sign, digits with an
/// optional fraction (or a fraction alone), then an exponent where a digit follows the `e`.
pub(crate) fn number_len(raw: &str) -> usize {
    let b = raw.as_bytes();
    let digits = |i: usize| {
        b[i.min(b.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    i += digits(i);
    if b.get(i) == Some(&b'.') && digits(i + 1) > 0 {
        i += 1 + digits(i + 1);
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        let exp = digits(i + 1 + sign);
        if exp > 0 {
            i += 1 + sign + exp;
        }
    }
    i
}

/// The value of the number at the start of `raw` as Python's `float` reads it: past the
/// largest double it is infinite.
fn number_value(raw: &str) -> f64 {
    raw[..number_len(raw)].parse().unwrap_or(0.0)
}

/// `kgcss.grammar.keyword`: an identifier's name in lower case, when it is ASCII.
pub(crate) fn keyword(c: &Component) -> Option<String> {
    match &c.kind {
        Kind::Ident(v) if v.is_ascii() => Some(v.to_ascii_lowercase()),
        _ => None,
    }
}

pub(crate) const CSS_WIDE_KEYWORDS: [&str; 5] =
    ["inherit", "initial", "revert", "revert-layer", "unset"];

/// `kgcss.grammar.LENGTH_UNITS`.
const LENGTH_UNITS: [&str; 49] = [
    "cap", "ch", "cm", "cqb", "cqh", "cqi", "cqmax", "cqmin", "cqw", "dvb", "dvh", "dvi", "dvmax",
    "dvmin", "dvw", "em", "ex", "ic", "in", "lh", "lvb", "lvh", "lvi", "lvmax", "lvmin", "lvw",
    "mm", "pc", "pt", "px", "q", "rcap", "rch", "rem", "rex", "ric", "rlh", "svb", "svh", "svi",
    "svmax", "svmin", "svw", "vb", "vh", "vi", "vmax", "vmin", "vw",
];
const ANGLE_UNITS: [(&str, f64); 4] = [
    ("deg", 1.0),
    ("grad", 0.9),
    ("rad", 57.295_779_513_082_32),
    ("turn", 360.0),
];
const TIME_UNITS: [&str; 2] = ["ms", "s"];
const FREQUENCY_UNITS: [&str; 2] = ["hz", "khz"];
const MATH_FUNCTIONS: [&str; 23] = [
    "-moz-calc",
    "-webkit-calc",
    "abs",
    "acos",
    "asin",
    "atan",
    "atan2",
    "calc",
    "clamp",
    "cos",
    "exp",
    "hypot",
    "log",
    "max",
    "min",
    "mod",
    "pow",
    "rem",
    "round",
    "sign",
    "sin",
    "sqrt",
    "tan",
];
const MATH_IDENTS: [&str; 9] = [
    "-infinity",
    "down",
    "e",
    "infinity",
    "nan",
    "nearest",
    "pi",
    "to-zero",
    "up",
];
const NUMBER_RESULT_FUNCTIONS: [&str; 8] =
    ["cos", "exp", "log", "pow", "sign", "sin", "sqrt", "tan"];
const ANGLE_RESULT_FUNCTIONS: [&str; 4] = ["acos", "asin", "atan", "atan2"];

fn is_length_unit(unit: &str) -> bool {
    let u = unit.to_ascii_lowercase();
    unit.is_ascii() && LENGTH_UNITS.contains(&u.as_str())
}

/// What a math function gives (`kgcss.grammar.math_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MathType {
    Number,
    Length,
    Percentage,
    LengthPercentage,
    Angle,
    Time,
    Frequency,
}

/// `math_type`: for a math function (`calc()`, `min()` …), the type its arguments give;
/// `None` for anything else or arguments that do not add up to one type.
pub(crate) fn math_type(c: &Component) -> Option<MathType> {
    let Kind::Function { name, args } = &c.kind else {
        return None;
    };
    let name = name.to_ascii_lowercase();
    if !MATH_FUNCTIONS.contains(&name.as_str()) {
        return None;
    }
    let mut kinds = Vec::new();
    if !math_kinds(args, &mut kinds) {
        return None;
    }
    if NUMBER_RESULT_FUNCTIONS.contains(&name.as_str()) {
        return Some(MathType::Number);
    }
    if ANGLE_RESULT_FUNCTIONS.contains(&name.as_str()) {
        return Some(MathType::Angle);
    }
    kinds.sort_by_key(|k| *k as u8);
    kinds.dedup();
    match kinds.as_slice() {
        [] => Some(MathType::Number),
        [MathType::Length, MathType::Percentage] => Some(MathType::LengthPercentage),
        [one] => Some(*one),
        _ => None,
    }
}

/// `collect_math_kinds`: the types `items` hold, `false` where one cannot be in a math
/// function.
fn math_kinds(items: &[Component], kinds: &mut Vec<MathType>) -> bool {
    for c in items {
        match &c.kind {
            Kind::Number { .. } | Kind::Operator | Kind::Separator(_) => {}
            Kind::Percentage(_) => kinds.push(MathType::Percentage),
            Kind::Dimension { unit, .. } => {
                let u = unit.to_ascii_lowercase();
                let kind = if is_length_unit(unit) {
                    MathType::Length
                } else if ANGLE_UNITS.iter().any(|(a, _)| *a == u) {
                    MathType::Angle
                } else if TIME_UNITS.contains(&u.as_str()) {
                    MathType::Time
                } else if FREQUENCY_UNITS.contains(&u.as_str()) {
                    MathType::Frequency
                } else {
                    return false;
                };
                kinds.push(kind);
            }
            Kind::Ident(_) => {
                if !keyword(c).is_some_and(|k| MATH_IDENTS.contains(&k.as_str())) {
                    return false;
                }
            }
            Kind::Function { .. } => match math_type(c) {
                None => return false,
                Some(MathType::LengthPercentage) => {
                    kinds.push(MathType::Length);
                    kinds.push(MathType::Percentage);
                }
                Some(MathType::Number) => {}
                Some(k) => kinds.push(k),
            },
            Kind::Block {
                paren: true,
                content,
            } => {
                if !math_kinds(content, kinds) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// `is_length`: a length with a unit (not below zero with `non_negative`), a bare zero, or a
/// math function that gives a length.
pub(crate) fn is_length(c: &Component, non_negative: bool) -> bool {
    match &c.kind {
        Kind::Dimension { value, unit } => is_length_unit(unit) && !(non_negative && *value < 0.0),
        Kind::Number { value } => *value == 0.0,
        _ => math_type(c) == Some(MathType::Length),
    }
}

/// `is_length_percentage`.
pub(crate) fn is_length_percentage(c: &Component, non_negative: bool) -> bool {
    match &c.kind {
        Kind::Percentage(v) => !(non_negative && *v < 0.0),
        Kind::Function { .. } => matches!(
            math_type(c),
            Some(MathType::Length | MathType::Percentage | MathType::LengthPercentage)
        ),
        _ => is_length(c, non_negative),
    }
}

/// `is_number`.
pub(crate) fn is_number(c: &Component, non_negative: bool) -> bool {
    match &c.kind {
        Kind::Number { value } => !(non_negative && *value < 0.0),
        _ => math_type(c) == Some(MathType::Number),
    }
}

/// `is_angle(c, max_degrees)`.
pub(crate) fn is_angle(c: &Component, max_degrees: f64) -> bool {
    match &c.kind {
        Kind::Dimension { value, unit } => {
            let u = unit.to_ascii_lowercase();
            ANGLE_UNITS
                .iter()
                .find(|(a, _)| *a == u)
                .is_some_and(|(_, f)| (value * f).abs() <= max_degrees)
        }
        _ => math_type(c) == Some(MathType::Angle),
    }
}

const LINE_STYLES: [&str; 10] = [
    "none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset",
];
const SYSTEM_COLORS: [&str; 42] = [
    "accentcolor",
    "accentcolortext",
    "activeborder",
    "activecaption",
    "activetext",
    "appworkspace",
    "background",
    "buttonborder",
    "buttonface",
    "buttonhighlight",
    "buttonshadow",
    "buttontext",
    "canvas",
    "canvastext",
    "captiontext",
    "field",
    "fieldtext",
    "graytext",
    "highlight",
    "highlighttext",
    "inactiveborder",
    "inactivecaption",
    "inactivecaptiontext",
    "infobackground",
    "infotext",
    "linktext",
    "mark",
    "marktext",
    "menu",
    "menutext",
    "scrollbar",
    "selecteditem",
    "selecteditemtext",
    "threeddarkshadow",
    "threedface",
    "threedhighlight",
    "threedlightshadow",
    "threedshadow",
    "visitedtext",
    "window",
    "windowframe",
    "windowtext",
];
const NOT_COUNTER_STYLES: [&str; 9] = [
    "default",
    "inherit",
    "initial",
    "inside",
    "none",
    "outside",
    "revert",
    "revert-layer",
    "unset",
];
const IMAGE_FUNCTIONS: [&str; 19] = [
    "-moz-element",
    "-webkit-cross-fade",
    "-webkit-gradient",
    "-webkit-image-set",
    "-webkit-linear-gradient",
    "-webkit-radial-gradient",
    "-webkit-repeating-linear-gradient",
    "-webkit-repeating-radial-gradient",
    "conic-gradient",
    "cross-fade",
    "element",
    "image",
    "image-set",
    "linear-gradient",
    "paint",
    "radial-gradient",
    "repeating-conic-gradient",
    "repeating-linear-gradient",
    "repeating-radial-gradient",
];

fn is_keyword(c: &Component, set: &[&str]) -> bool {
    keyword(c).is_some_and(|k| set.contains(&k.as_str()))
}

/// `kgcss.grammar.matches(name, c)` for the longhands a shorthand expands to: whether `c`
/// alone is a value of `name`. `None` for a name this port has no grammar for.
pub(crate) fn matches(name: &str, c: &Component) -> Option<bool> {
    // A CSS-wide keyword or a `var()` never reaches here: `expand_shorthand` returns first.
    if let Some(rest) = name.strip_prefix("border-") {
        let part = rest.rsplit_once('-').map(|(_, p)| p);
        return match part {
            Some("width") => {
                Some(is_keyword(c, &["thin", "medium", "thick"]) || is_length(c, true))
            }
            Some("style") => Some(is_keyword(c, &LINE_STYLES)),
            Some("color") => Some(is_color_component(c)),
            _ => None,
        };
    }
    if name.starts_with("margin-") {
        return Some(is_keyword(c, &["auto"]) || is_length_percentage(c, false));
    }
    if name.starts_with("padding-") {
        return Some(is_length_percentage(c, true));
    }
    match name {
        "list-style-type" => Some(
            match &c.kind {
                Kind::String(_) => true,
                Kind::Function { name, .. } => name.eq_ignore_ascii_case("symbols"),
                Kind::Ident(v) => {
                    !keyword(c).is_some_and(|k| NOT_COUNTER_STYLES.contains(&k.as_str()))
                        && !v.starts_with("--")
                }
                _ => false,
            } || is_keyword(c, &["none"]),
        ),
        "list-style-position" => Some(is_keyword(c, &["inside", "outside"])),
        "list-style-image" => Some(
            is_keyword(c, &["none"])
                || match &c.kind {
                    Kind::Url => true,
                    Kind::Function { name, .. } => {
                        let n = name.to_ascii_lowercase();
                        IMAGE_FUNCTIONS.contains(&n.as_str())
                    }
                    _ => false,
                },
        ),
        _ => None,
    }
}

/// `is_color_component`: a system colour's name, or an identifier, hash or function
/// `parse_rgba` reads.
fn is_color_component(c: &Component) -> bool {
    is_keyword(c, &SYSTEM_COLORS)
        || (matches!(
            c.kind,
            Kind::Ident(_) | Kind::Hash(_) | Kind::Function { .. }
        ) && is_color(&c.css_text))
}

/// The colour names `parse_rgba` reads: CSS's named colours, `transparent` and
/// `currentcolor`, without regard to case.
const NAMED_COLORS: [&str; 150] = [
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "currentcolor",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "transparent",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

/// `color()`'s colour spaces.
const COLOR_SPACES: [&str; 9] = [
    "srgb",
    "srgb-linear",
    "display-p3",
    "a98-rgb",
    "prophoto-rgb",
    "rec2020",
    "xyz",
    "xyz-d50",
    "xyz-d65",
];

/// `kgcss.is_color(text)`, `kgcss.colors.parse_rgba(text) is not None`: whether `text` is
/// one colour. Legacy `rgb()` and `hsl()` take commas between three or four arguments, the
/// three channels all numbers or all percentages for `rgb()`, a hue then two percentages for
/// `hsl()`; every function takes the modern form, three channels (a number, a percentage or
/// `none`; a hue a number, an angle or `none`) and an optional `/ alpha`. A value past the
/// largest double does not read.
pub(crate) fn is_color(text: &str) -> bool {
    let items = components(text);
    let [c] = items.as_slice() else {
        return false;
    };
    match &c.kind {
        Kind::Ident(v) => NAMED_COLORS.contains(&v.to_ascii_lowercase().as_str()),
        Kind::Hash(v) => {
            matches!(v.len(), 3 | 4 | 6 | 8) && v.bytes().all(|b| b.is_ascii_hexdigit())
        }
        Kind::Function { name, .. } => {
            // INFALLIBLE: `(` is one byte, so `i + 1` is a char boundary at most the length.
            let Some(body) = c
                .css_text
                .find('(')
                .map(|i| &c.css_text[i + 1..])
                // A function the text leaves open (`rgb(1,2,3`) is read as closed.
                .map(|b| b.strip_suffix(')').unwrap_or(b))
            else {
                return false;
            };
            color_function(&name.to_ascii_lowercase(), &components(body))
        }
        _ => false,
    }
}

/// A colour channel's type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Channel {
    Number,
    Percentage,
    Angle,
    None,
}

fn channel(c: &Component) -> Option<Channel> {
    match &c.kind {
        Kind::Number { value } if value.is_finite() => Some(Channel::Number),
        Kind::Percentage(v) if v.is_finite() => Some(Channel::Percentage),
        Kind::Dimension { value, unit }
            if value.is_finite()
                && ANGLE_UNITS
                    .iter()
                    .any(|(a, _)| a.eq_ignore_ascii_case(unit)) =>
        {
            Some(Channel::Angle)
        }
        Kind::Ident(v) if v.eq_ignore_ascii_case("none") => Some(Channel::None),
        _ => None,
    }
}

fn color_function(name: &str, args: &[Component]) -> bool {
    use Channel::{Angle, None as Missing, Number, Percentage};
    let mut args = args;
    let hue_at = match name {
        "rgb" | "rgba" | "lab" | "oklab" => None,
        "hsl" | "hsla" | "hwb" => Some(0),
        "lch" | "oklch" => Some(2),
        "color" => {
            let Some((first, rest)) = args.split_first() else {
                return false;
            };
            if !keyword(first).is_some_and(|k| COLOR_SPACES.contains(&k.as_str())) {
                return false;
            }
            args = rest;
            None
        }
        _ => return false,
    };
    let legacy = name != "color" && args.iter().any(|c| c.kind == Kind::Separator(','));
    if legacy {
        if !matches!(name, "rgb" | "rgba" | "hsl" | "hsla") {
            return false;
        }
        let parts: Vec<&[Component]> = args.split(|c| c.kind == Kind::Separator(',')).collect();
        if !matches!(parts.len(), 3 | 4) {
            return false;
        }
        let mut kinds = Vec::new();
        for part in parts {
            let [c] = part else {
                return false;
            };
            match channel(c) {
                Some(Missing) | None => return false,
                Some(k) => kinds.push(k),
            }
        }
        // `parts` held 3 or 4 items, so `kinds` does.
        let ([a, b, c], alpha) = match kinds.as_slice() {
            [a, b, c] => ([*a, *b, *c], None),
            [a, b, c, d] => ([*a, *b, *c], Some(*d)),
            _ => return false,
        };
        let channels_ok = if name.starts_with("rgb") {
            [a, b, c].iter().all(|k| *k == Number) || [a, b, c].iter().all(|k| *k == Percentage)
        } else {
            matches!(a, Number | Angle) && b == Percentage && c == Percentage
        };
        return channels_ok && alpha.is_none_or(|k| matches!(k, Number | Percentage));
    }
    let channels = match args.iter().position(|c| c.kind == Kind::Separator('/')) {
        Some(i) => {
            // INFALLIBLE: `i` is the index of an item, so `i + 1` is at most the length.
            let [alpha] = &args[i + 1..] else {
                return false;
            };
            if !matches!(channel(alpha), Some(Number | Percentage | Missing)) {
                return false;
            }
            &args[..i]
        }
        None => args,
    };
    if channels.len() != 3 {
        return false;
    }
    channels.iter().enumerate().all(|(i, c)| match channel(c) {
        Some(Angle) => hue_at == Some(i),
        Some(Percentage) => hue_at != Some(i),
        Some(Number | Missing) => true,
        None => false,
    })
}
