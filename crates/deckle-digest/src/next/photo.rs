// SPDX-License-Identifier: GPL-3.0-or-later
//! User-supplied images stay with their manuscript. Only rendered crops enter an edition.
use crate::{Article, PhotoExtra, esc, sources::feeds::photo_token};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, codecs::jpeg::JpegEncoder};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Width {
    #[default]
    Full,
    Column,
    Inset,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Original,
    Wide,
    Square,
    Portrait,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Photo {
    pub jpeg: String,
    pub caption: String,
    pub credit: String,
    pub alt: String,
    pub shape: Shape,
    pub width: Option<Width>,
    pub x: u8,
    pub y: u8,
}

fn encode(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&img.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Tauri drops provide a path instead of a browser File. Return only decoded pixels.
pub fn import(bytes: &[u8]) -> Result<String, String> {
    if !matches!(
        image::guess_format(bytes),
        Ok(image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP)
    ) {
        return Err("Choose a JPEG, PNG or WebP photo.".into());
    }
    let img = crate::article::decode_upright(bytes).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > 2000 {
        img.thumbnail(2000, 2000)
    } else {
        img
    };
    Ok(STANDARD.encode(encode(&img, 90)?))
}

impl Photo {
    fn decode(&self) -> Result<DynamicImage, String> {
        if self.jpeg.len() > 440_000
            || self.x > 100
            || self.y > 100
            || [&self.caption, &self.alt, &self.credit]
                .iter()
                .any(|s| s.chars().count() > 500 || s.chars().any(char::is_control))
        {
            return Err("Invalid photo settings or metadata.".into());
        }
        let data = STANDARD.decode(&self.jpeg).map_err(|_| "Invalid photo")?;
        let (w, h) =
            image::ImageReader::with_format(std::io::Cursor::new(&data), image::ImageFormat::Jpeg)
                .into_dimensions()
                .map_err(|_| "Invalid JPEG")?;
        if w.max(h) > 2000 || w.min(h) == 0 {
            return Err("Invalid photo dimensions.".into());
        }
        deckle_core::image_cap::load(&data).map_err(|_| "Unreadable photo.".into())
    }
    fn render(&self) -> Result<Vec<u8>, String> {
        let img = self.decode()?;
        let ratio = match self.shape {
            Shape::Original => return encode(&img, 90),
            Shape::Wide => 16.0 / 9.0,
            Shape::Portrait => 4.0 / 5.0,
            Shape::Square => 1.0,
        };
        let (w, h) = (img.width(), img.height());
        let cw = w.min((h as f64 * ratio).round() as u32).max(1);
        let ch = h.min((w as f64 / ratio).round() as u32).max(1);
        let offset = |margin: u32, pos: u8| (margin * u32::from(pos) + 50) / 100;
        encode(
            &img.crop_imm(offset(w - cw, self.x), offset(h - ch, self.y), cw, ch),
            90,
        )
    }
}

pub fn validate(photos: &[Photo]) -> Result<(), String> {
    if photos.len() > 3 {
        return Err("Choose up to three photos.".into());
    }
    for photo in photos {
        photo.decode()?;
    }
    Ok(())
}

impl Width {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Self::Full => "pen-full",
            Self::Column => "pen-column",
            Self::Inset => "pen-inset",
        }
    }
}

pub(crate) fn compose(a: &mut Article, photos: &[Photo]) {
    if photos.is_empty() {
        return;
    }
    let Some(source) = &a.extra.source else {
        return;
    };
    let ends = crate::print::paragraph_ends(&a.body);
    let mut figures = Vec::new();
    for (i, p) in photos.iter().enumerate() {
        let bytes = p.render().unwrap_or_default();
        let field = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
        let meta = PhotoExtra {
            caption: field(&p.caption),
            credit: field(&p.credit),
            alt: field(&p.alt),
            master: None,
        };
        let caption = meta
            .caption
            .iter()
            .chain(&meta.credit)
            .map(|s| esc(s))
            .collect::<Vec<_>>()
            .join(" · ");
        let lead = if i == 0 { " lead" } else { "" };
        let class = p.width.map_or("pen-auto", Width::class);
        let mut figure = format!(
            r#"<div class="figure{lead}"><img src="{}" alt="{}" class="{class}" id="pen-{}-{i}"/>"#,
            photo_token(i),
            esc(&p.alt),
            source.id
        );
        if !caption.is_empty() {
            figure.push_str(&format!(r#"<span class="caption">{caption}</span>"#));
        }
        figure.push_str("</div>\n");
        let at = if i == 0 {
            0
        } else if ends.is_empty() {
            a.body.len()
        } else {
            ends[(i * ends.len()).div_ceil(photos.len()) - 1]
        };
        figures.push((at, figure));
        a.photos.push(bytes);
        a.extra.photos.push(meta);
    }
    for (at, figure) in figures.into_iter().rev() {
        a.body.insert_str(at, &figure);
    }
}

/// These figures contain image-specific captions and credits. Hide those too.
pub fn hide(article: &mut Article) {
    for n in 0..article.photos.len() {
        for name in ["figure", "figure lead"] {
            let prefix = format!(r#"<div class="{name}"><img src="{}""#, photo_token(n));
            if let Some(start) = article.body.find(&prefix)
                && let Some(len) = article.body[start..].find("</div>")
            {
                article.body.replace_range(start..start + len + 6, "");
            }
        }
    }
    article.photos.clear();
    article.extra.photos.clear();
}
