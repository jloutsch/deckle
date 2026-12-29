// SPDX-License-Identifier: GPL-3.0-or-later
//! The cover: a front page in miniature, so the Kindle library tile is today's paper.
//! Fonts are bundled (OFL): UnifrakturMaguntia for the masthead unless the `masthead` setting
//! says otherwise, Old Standard for the rest.
//!
//! Layout, top to bottom: ears (edition number, place), masthead, a black date band sized to
//! stay legible on a library tile, the weather line, the lead story with its opening
//! paragraph, a two-column grid of headlines with section labels, and the "Inside" index.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{GrayImage, Luma};

use crate::masthead::Masthead;
use crate::{Gathered, long_date};

pub const WIDTH: u32 = 1264;
pub const HEIGHT: u32 = 1680;
const MARGIN: f32 = 64.0;
/// Headlines considered for the lead plus the grid.
const HEADLINES: usize = 12;
/// Saved articles shown in the cover's grid.
const SAVED_ON_COVER: usize = 2;
const BLACK: u8 = 0;
const WHITE: u8 = 255;

const SERIF: &[u8] = include_bytes!("../fonts/OldStandard-Regular.ttf");
const SERIF_BOLD: &[u8] = include_bytes!("../fonts/OldStandard-Bold.ttf");
const SERIF_ITALIC: &[u8] = include_bytes!("../fonts/OldStandard-Italic.ttf");

struct Fonts<'a> {
    // `'static`: the fonts are bundled bytes.
    black: FontRef<'a>,
    serif: FontRef<'a>,
    bold: FontRef<'a>,
    italic: FontRef<'a>,
}

pub(crate) struct Canvas {
    pub(crate) img: GrayImage,
}

pub(crate) fn width_of(font: &FontRef, size: f32, text: &str) -> f32 {
    let f = font.as_scaled(PxScale::from(size));
    let mut w = 0.0;
    let mut prev = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            w += f.kern(p, id);
        }
        w += f.h_advance(id);
        prev = Some(id);
    }
    w
}

/// The largest size up to `max` at which `text` fits in `width`.
fn fit(font: &FontRef, max: f32, text: &str, width: f32) -> f32 {
    let w = width_of(font, max, text);
    if w <= width { max } else { max * width / w }
}

/// Greedy word wrap to `max_width`, at most `max_lines` lines (the last ends in "…" when cut).
fn wrap(font: &FontRef, size: f32, text: &str, max_width: f32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width_of(font, size, &candidate) <= max_width || line.is_empty() {
            line = candidate;
            continue;
        }
        lines.push(std::mem::take(&mut line));
        line = word.to_owned();
        if lines.len() == max_lines {
            let last = lines.last_mut().expect("just pushed");
            while !last.is_empty() && width_of(font, size, &format!("{last}…")) > max_width {
                last.pop();
            }
            last.push('…');
            return lines;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

impl Canvas {
    /// Draws `text` in `ink` with its baseline at `y`, starting at `x`.
    pub(crate) fn text(&mut self, font: &FontRef, size: f32, x: f32, y: f32, text: &str, ink: u8) {
        let scale = PxScale::from(size);
        let f = font.as_scaled(scale);
        let mut caret = x;
        let mut prev = None;
        for c in text.chars() {
            let id = f.glyph_id(c);
            if let Some(p) = prev {
                caret += f.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, point(caret, y));
            caret += f.h_advance(id);
            prev = Some(id);
            let Some(outlined) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i64 + i64::from(gx);
                let py = bounds.min.y as i64 + i64::from(gy);
                if px < 0
                    || py < 0
                    || px >= i64::from(self.img.width())
                    || py >= i64::from(self.img.height())
                {
                    return;
                }
                let p = self.img.get_pixel_mut(px as u32, py as u32);
                let a = coverage.clamp(0.0, 1.0);
                p.0[0] = (f32::from(p.0[0]) * (1.0 - a) + f32::from(ink) * a).round() as u8;
            });
        }
    }

    pub(crate) fn centered(&mut self, font: &FontRef, size: f32, y: f32, text: &str, ink: u8) {
        let w = width_of(font, size, text);
        self.text(
            font,
            size,
            (self.img.width() as f32 - w) / 2.0,
            y,
            text,
            ink,
        );
    }

    fn right(&mut self, font: &FontRef, size: f32, y: f32, text: &str) {
        let w = width_of(font, size, text);
        let x = self.img.width() as f32 - MARGIN - w;
        self.text(font, size, x, y, text, BLACK);
    }

    pub(crate) fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, ink: u8) {
        let (w, h) = self.img.dimensions();
        for y in y0.max(0.0) as u32..(y1 as u32).min(h) {
            for x in x0.max(0.0) as u32..(x1 as u32).min(w) {
                self.img.put_pixel(x, y, Luma([ink]));
            }
        }
    }

    /// A full-width horizontal rule with its top at `y`.
    fn rule(&mut self, y: f32, thickness: f32) {
        let right = self.img.width() as f32 - MARGIN;
        self.fill(MARGIN, y, right, y + thickness, BLACK);
    }

    /// A blank white canvas.
    pub(crate) fn new(width: u32, height: u32) -> Canvas {
        Canvas {
            img: GrayImage::from_pixel(width, height, Luma([WHITE])),
        }
    }

    /// A stroke from `(x0, y0)` to `(x1, y1)`, `thickness` wide with round ends and soft
    /// edges, in `ink`. Strokes only ever darken, so overlapping ones don't build up.
    pub(crate) fn line(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32, ink: u8) {
        let (w, h) = self.img.dimensions();
        let r = thickness / 2.0;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let len = dx.hypot(dy);
        let steps = (len * 2.0).ceil().max(1.0) as u32;
        let reach = (r + 1.0).ceil() as i64;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (cx, cy) = (from.0 + dx * t, from.1 + dy * t);
            for py in (cy as i64 - reach)..=(cy as i64 + reach) {
                for px in (cx as i64 - reach)..=(cx as i64 + reach) {
                    if px < 0 || py < 0 || px >= i64::from(w) || py >= i64::from(h) {
                        continue;
                    }
                    let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy);
                    let a = (r + 0.5 - d).clamp(0.0, 1.0);
                    if a <= 0.0 {
                        continue;
                    }
                    let shade = (f32::from(WHITE) * (1.0 - a) + f32::from(ink) * a).round() as u8;
                    let p = self.img.get_pixel_mut(px as u32, py as u32);
                    p.0[0] = p.0[0].min(shade);
                }
            }
        }
    }
}

/// Paragraph text: lines of `size` with `leading`, returns the y after the last line.
fn paragraph(
    c: &mut Canvas,
    font: &FontRef,
    size: f32,
    x: f32,
    mut y: f32,
    lines: &[String],
    leading: f32,
) -> f32 {
    for line in lines {
        y += size * leading;
        c.text(font, size, x, y, line, BLACK);
    }
    y
}

fn fonts(masthead: Masthead) -> Result<Fonts<'static>, String> {
    let font = |b| FontRef::try_from_slice(b).map_err(|e| e.to_string());
    Ok(Fonts {
        black: font(masthead.bytes())?,
        serif: font(SERIF)?,
        bold: font(SERIF_BOLD)?,
        italic: font(SERIF_ITALIC)?,
    })
}

/// The canvas as a grayscale PNG: lossless, so thin rules stay crisp on e-ink.
pub(crate) fn png(c: Canvas) -> Vec<u8> {
    let mut out = Vec::new();
    c.img
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("a PNG encodes into memory");
    out
}

fn jpeg(c: Canvas) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::DynamicImage::ImageLuma8(c.img)
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 90,
        ))
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// A long read's cover (save-to-paper §5): "Deckle Reads" in the masthead face, the title
/// large, then the byline, outlet and reading time (then `via`, how it came).
pub fn render_reads(
    title: &str,
    byline: Option<&str>,
    outlet: &str,
    minutes: usize,
    via: Option<&str>,
) -> Result<Vec<u8>, String> {
    let f = fonts(Masthead::default())?;
    let inner = WIDTH as f32 - 2.0 * MARGIN;
    let mut c = Canvas::new(WIDTH, HEIGHT);
    let mut y = 220.0;
    c.centered(&f.black, 120.0, y, "Deckle Reads", BLACK);
    y += 50.0;
    c.rule(y, 6.0);
    c.rule(y + 12.0, 2.0);
    let size = 96.0;
    let lines = wrap(&f.bold, size, title, inner, 6);
    // Title, byline and outlet centered in the space between the rules.
    let block =
        size * 1.15 * lines.len() as f32 + 40.0 + if byline.is_some() { 70.0 } else { 0.0 } + 40.0;
    let foot = HEIGHT as f32 - 110.0;
    y = (y + 12.0 + foot) / 2.0 - block / 2.0 + size;
    for line in &lines {
        c.centered(&f.bold, size, y, line, BLACK);
        y += size * 1.15;
    }
    y += 40.0;
    if let Some(b) = byline {
        c.centered(&f.italic, 46.0, y, b, BLACK);
        y += 70.0;
    }
    c.centered(&f.serif, 38.0, y, outlet, BLACK);
    c.rule(foot, 2.0);
    c.centered(
        &f.serif,
        34.0,
        foot + 60.0,
        &match via {
            Some(v) => format!("About {minutes} min · {v}"),
            None => format!("About {minutes} min"),
        },
        BLACK,
    );
    jpeg(c)
}

/// The cookbook's cover (cookbook design §6.3), 1600 x 2560: the engraved dish near the top,
/// the title large, the count spelled out in italics and "Last added" over a rule at the foot.
pub fn render_cookbook(
    title: &str,
    subtitle: &str,
    count: usize,
    last_added: Option<&str>,
) -> Result<Vec<u8>, String> {
    const W: u32 = 1600;
    const H: u32 = 2560;
    let f = fonts(Masthead::default())?;
    let inner = W as f32 - 2.0 * MARGIN;
    let mut c = Canvas::new(W, H);
    crate::cookbook::ornament::draw(&mut c, W as f32 / 2.0, 640.0, 1.0);
    let mut y = 740.0;
    c.rule(y, 6.0);
    c.rule(y + 12.0, 2.0);
    let size = 150.0;
    let lines = wrap(&f.bold, size, title, inner, 6);
    let subtitle = crate::cookbook::subtitle_line(subtitle, count);
    // Title and subtitle centered in the space between the rules.
    let block = size * 1.15 * lines.len() as f32 + 70.0 + 70.0;
    let foot = H as f32 - 170.0;
    y = (y + 12.0 + foot) / 2.0 - block / 2.0 + size;
    for line in &lines {
        let s = fit(&f.bold, size, line, inner);
        c.centered(&f.bold, s, y, line, BLACK);
        y += size * 1.15;
    }
    y += 70.0;
    let s = fit(&f.italic, 64.0, &subtitle, inner);
    c.centered(&f.italic, s, y, &subtitle, BLACK);
    if let Some(last) = last_added {
        c.rule(foot, 2.0);
        let text = format!("Last added · {last}");
        let text = wrap(&f.serif, 48.0, &text, inner, 1)
            .into_iter()
            .next()
            .unwrap_or_default();
        let s = fit(&f.serif, 48.0, &text, inner);
        c.centered(&f.serif, s, foot + 84.0, &text, BLACK);
    }
    jpeg(c)
}

/// A puzzle book's cover (puzzle book bundle design §2), 600 x 800 for the reader's shelf:
/// the title page's text in the bundled faces, with the kind over a rule at the head and
/// "Made with Deckle" at the foot, as the PDF's title page has it.
pub fn render_puzzle_book(
    kind: &str,
    title: &str,
    subtitle: &str,
    date: &str,
) -> Result<Vec<u8>, String> {
    const W: u32 = 600;
    const H: u32 = 800;
    const SIDE: f32 = 48.0;
    let f = fonts(Masthead::default())?;
    let inner = W as f32 - 2.0 * SIDE;
    let mut c = Canvas::new(W, H);
    c.fill(SIDE, 60.0, W as f32 - SIDE, 63.0, BLACK);
    c.centered(&f.bold, 22.0, 98.0, &kind.to_uppercase(), BLACK);
    c.fill(SIDE, 112.0, W as f32 - SIDE, 113.0, BLACK);
    let size = 64.0;
    let lines = wrap(&f.bold, size, title, inner, 4);
    let lead = size * 1.15;
    // the last line sits where a one-line title would, as on the PDF's title page
    let mut y = H as f32 * 0.42 - lead * (lines.len().saturating_sub(1)) as f32;
    for line in &lines {
        let s = fit(&f.bold, size, line, inner);
        c.centered(&f.bold, s, y, line, BLACK);
        y += lead;
    }
    y = H as f32 * 0.42 + 48.0;
    let s = fit(&f.italic, 26.0, subtitle, inner);
    c.centered(&f.italic, s, y, subtitle, BLACK);
    y += 40.0;
    c.centered(&f.serif, 22.0, y, date, BLACK);
    c.fill(
        SIDE,
        H as f32 - 70.0,
        W as f32 - SIDE,
        H as f32 - 69.0,
        BLACK,
    );
    c.centered(&f.serif, 18.0, H as f32 - 40.0, "Made with Deckle", BLACK);
    jpeg(c)
}

/// The outlet in a story's meta line ("By Sentinel Staff · Sandhills Sentinel · Oct 20"):
/// the first part that isn't a byline.
fn outlet_of(meta: &str) -> Option<&str> {
    meta.split(" · ").find(|p| !p.starts_with("By "))
}

/// The lead story, `(section, article)`, by [`crate::front::lead`].
pub fn lead_of(g: &Gathered) -> Option<(usize, usize)> {
    let c = crate::front::candidates(g);
    c.iter()
        .position(|x| {
            g.edition.sections[x.section].articles[x.article]
                .extra
                .chosen_lead
        })
        .or_else(|| {
            c.iter().position(|x| {
                g.edition.sections[x.section].articles[x.article]
                    .extra
                    .coverage
                    .as_ref()
                    .is_some_and(|c| c.following.is_some())
            })
        })
        .or_else(|| crate::front::lead(&c))
        .map(|i| (c[i].section, c[i].article))
}

/// The cover as a JPEG.
pub fn render(g: &Gathered) -> Result<Vec<u8>, String> {
    let f = fonts(g.edition.masthead)?;
    let e = &g.edition;
    let inner = WIDTH as f32 - 2.0 * MARGIN;
    let mut c = Canvas::new(WIDTH, HEIGHT);

    // Ears and masthead.
    let mut y = 78.0;
    c.text(
        &f.bold,
        26.0,
        MARGIN,
        y,
        &format!("NO. {}", e.number()),
        BLACK,
    );
    if !e.place.is_empty() {
        c.right(&f.bold, 26.0, y, &e.place.to_uppercase());
    }
    c.centered(
        &f.italic,
        26.0,
        y,
        if crate::newspaper::sunday(e.date) {
            "Sunday edition"
        } else {
            "Printed this morning"
        },
        BLACK,
    );
    y += 18.0;
    c.rule(y, 2.0);
    let size = fit(&f.black, 200.0, &e.paper, inner);
    y += size * 0.95;
    c.centered(&f.black, size, y, &e.paper, BLACK);
    y += size * 0.3;

    // The date band: the one thing that must read on a library tile.
    c.fill(MARGIN, y, WIDTH as f32 - MARGIN, y + 140.0, BLACK);
    let date = long_date(e.date).to_uppercase();
    let size = fit(&f.bold, 84.0, &date, inner - 60.0);
    c.centered(&f.bold, size, y + 70.0 + size * 0.36, &date, WHITE);
    y += 140.0;

    if let Some(w) = &e.weather_line {
        y += 54.0;
        c.centered(&f.bold, 38.0, y, &format!("TODAY  ·  {w}"), BLACK);
        y += 22.0;
        c.rule(y, 2.0);
        c.rule(y + 8.0, 6.0);
        y += 14.0;
    } else {
        y += 10.0;
    }

    let heads = crate::front::news_headlines(g, HEADLINES);
    let label = |s: usize, a: usize| {
        let section = &e.sections[s];
        match section.articles[a]
            .meta
            .as_deref()
            .and_then(|m| outlet_of(m))
        {
            // Briefs carry their outlet as the first meta part (Local: "WXII · Oct 20").
            Some(src) if section.title == "Local" => format!("LOCAL · {}", src.to_uppercase()),
            _ if Some(s) == g.reading => "YOUR READING".to_owned(),
            _ => section.title.to_uppercase(),
        }
    };
    let footer_top = HEIGHT as f32 - 110.0;

    // Lead story: the front page's rule (Local, else the first section with a story).
    let lead = lead_of(g);
    if let Some((s, a)) = lead {
        let art = &e.sections[s].articles[a];
        y += 52.0;
        c.text(&f.bold, 26.0, MARGIN, y, &label(s, a), BLACK);
        let lines = wrap(&f.bold, 76.0, &art.title, inner, 3);
        y = paragraph(&mut c, &f.bold, 76.0, MARGIN, y, &lines, 1.12);
        if let Some(t) = &art.teaser {
            y += 12.0;
            let lines = wrap(&f.italic, 34.0, t, inner, 3);
            y = paragraph(&mut c, &f.italic, 34.0, MARGIN, y, &lines, 1.35);
        }
        y += 34.0;
        c.rule(y, 2.0);
    }

    // Two columns of the remaining headlines, each item going to the shorter column.
    let gutter = 48.0;
    let col_w = (inner - gutter) / 2.0;
    let top = y + 6.0;
    let mut col_y = [top, top];
    let mut drawn = [false, false];
    // Up to two saved articles take the first grid spots (skipping one that leads), then the
    // news.
    let saved = g.reading.map(|r| {
        (0..e.sections[r].articles.len())
            .map(move |a| (r, a))
            .filter(|h| Some(*h) != lead)
            .take(SAVED_ON_COVER)
    });
    let grid: Vec<(usize, usize)> = saved
        .into_iter()
        .flatten()
        .chain(heads.iter().copied().filter(|h| Some(*h) != lead))
        .collect();
    for &(s, a) in &grid {
        let col = if col_y[0] <= col_y[1] { 0 } else { 1 };
        let x = MARGIN + col as f32 * (col_w + gutter);
        let lines = wrap(&f.bold, 40.0, &e.sections[s].articles[a].title, col_w, 3);
        let needed = 30.0 + 22.0 + 40.0 * 1.15 * lines.len() as f32 + 26.0;
        if col_y[col] + needed > footer_top - 10.0 {
            // This column is full; try the other one once.
            let other = 1 - col;
            if col_y[other] + needed > footer_top - 10.0 {
                break;
            }
            col_y[col] = f32::MAX;
            continue;
        }
        let mut cy = col_y[col];
        if drawn[col] {
            c.fill(x, cy, x + col_w, cy + 1.0, BLACK);
        }
        cy += 52.0;
        c.text(&f.bold, 22.0, x, cy, &label(s, a), BLACK);
        cy = paragraph(&mut c, &f.bold, 40.0, x, cy, &lines, 1.15);
        col_y[col] = cy + 26.0;
        drawn[col] = true;
    }
    if drawn[0] && drawn[1] {
        let bottom = col_y
            .iter()
            .copied()
            .filter(|v| *v < f32::MAX)
            .fold(top, f32::max);
        let x = MARGIN + col_w + gutter / 2.0;
        c.fill(x, top + 24.0, x + 1.0, bottom, BLACK);
    }

    // Footer index.
    c.rule(footer_top, 6.0);
    c.rule(footer_top + 12.0, 2.0);
    let inside: Vec<&str> = e.sections.iter().map(|s| s.title.as_str()).collect();
    let line = format!("INSIDE  ·  {}", inside.join("  ·  ").to_uppercase());
    let size = fit(&f.serif, 28.0, &line, inner);
    c.centered(&f.serif, size, footer_top + 64.0, &line, BLACK);

    jpeg(c)
}

/// A bound run, with the dates and imprint of the reader's own paper.
pub(crate) fn serial(
    title: &str,
    author: &str,
    paper: &str,
    span: &str,
    count: usize,
    catch_up: Option<&str>,
) -> Result<Vec<u8>, String> {
    let f = fonts(Masthead::default())?;
    let mut c = Canvas::new(WIDTH, HEIGHT);
    let width = WIDTH as f32 - 2.0 * MARGIN;
    let mut center = |face: &FontRef, size, y, text: &str| {
        c.centered(face, fit(face, size, text, width), y, text, BLACK)
    };
    center(&f.black, 128., 225., "The Serial");
    if let Some(label) = catch_up {
        center(&f.bold, 50., 320., &label.to_uppercase());
    } else {
        center(&f.serif, 38., 320., "C O L L E C T E D   E D I T I O N");
    }
    let lines = wrap(&f.bold, 100., title, width, 6);
    let mut y = 820. - (lines.len() as f32 - 1.) * 56.;
    for line in lines {
        center(&f.bold, 100., y, &line);
        y += 112.;
    }
    center(&f.italic, 58., y + 32., author);
    center(&f.bold, 46., 1410., paper);
    center(
        &f.serif,
        38.,
        1490.,
        &format!("{count} installments  ·  {span}"),
    );
    for y in [385., 1300.] {
        c.rule(y, 5.);
        c.rule(y + 13., 2.);
    }
    jpeg(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outlet_label_skips_the_byline() {
        assert_eq!(
            outlet_of("By Sentinel Staff · Sandhills Sentinel · Oct 20, 6:52 PM"),
            Some("Sandhills Sentinel")
        );
        assert_eq!(outlet_of("WXII · Oct 20, 4:04 PM"), Some("WXII"));
    }
}
