// SPDX-License-Identifier: GPL-3.0-or-later
use super::edits::Story;
use crate::{Article, Edition};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Size {
    #[default]
    Auto,
    Headline,
    Brief,
    Standard,
    Feature,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Crop {
    #[default]
    Original,
    Wide,
    Square,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub story: Story,
    pub headline: Option<String>,
    pub section: Option<String>,
    pub size: Size,
    pub photo: Option<usize>,
    pub crop: Crop,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub order: Vec<Story>,
    pub sections: Vec<String>,
    pub designs: Vec<Design>,
}

pub fn identity(key: &str, a: &Article) -> Story {
    a.extra.source.clone().unwrap_or_else(|| Story {
        section: key.to_owned(),
        id: a.extra.saved_id.clone().unwrap_or_else(|| a.title.clone()),
        title: a.title.clone(),
    })
}

fn select_photo(a: &mut Article, n: usize, crop: &Crop) {
    use crate::sources::feeds::photo_token;
    if n >= a.photos.len() {
        return;
    }
    let mut jpeg = a.photos[n].clone();
    if *crop != Crop::Original
        && let Ok(img) = image::load_from_memory(&jpeg)
    {
        let (w, h) = (img.width(), img.height());
        let ratio = if *crop == Crop::Wide { 16.0 / 9.0 } else { 1.0 };
        let cw = w.min((h as f64 * ratio) as u32).max(1);
        let ch = h.min((w as f64 / ratio) as u32).max(1);
        let mut out = std::io::Cursor::new(Vec::new());
        if img
            .crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .is_ok()
        {
            jpeg = out.into_inner()
        }
    }
    a.photos[n] = jpeg;
    if *crop != Crop::Original
        && let Some(meta) = a.extra.photos.get_mut(n)
    {
        meta.master = None;
    }
    // Move the entire figure when possible, keeping credit and caption with the image.
    let prefix = format!("<img src=\"{}\"", photo_token(n));
    let img = a
        .body
        .find(&prefix)
        .and_then(|at| a.body[at..].split_once("/>"))
        .map(|(tag, _)| format!("{tag}/>"))
        .unwrap_or_else(|| format!("{prefix} alt=\"\"/>"));
    let mut figure = format!("<div class=\"figure lead\">{img}</div>");
    if let Some(start) = a.body.find(&img) {
        let prefix = &a.body[..start];
        let whole = ["<div class=\"figure\">", "<div class=\"figure lead\">"]
            .into_iter()
            .find_map(|tag| prefix.strip_suffix(tag).map(str::len));
        if let Some(begin) = whole
            && let Some(end) = a.body[start..].find("</div>")
        {
            let end = start + end + "</div>".len();
            figure = format!("<div class=\"figure lead\">{}", &a.body[start..end]);
            a.body.replace_range(begin..end, "");
        } else {
            a.body = crate::article::strip_empty_figures(&a.body.replace(&img, ""));
        }
    }
    a.body = a
        .body
        .replace("<div class=\"figure lead\">", "<div class=\"figure\">");
    a.body.insert_str(0, &format!("{figure}\n"));
}

impl Layout {
    pub fn validate(&self) -> Result<(), String> {
        if self.designs.iter().any(|d| {
            d.headline.as_ref().is_some_and(|h| {
                h.trim().is_empty() || h.chars().count() > 240 || h.chars().any(char::is_control)
            })
        }) {
            return Err("Use a single headline of 1–240 characters.".into());
        }
        Ok(())
    }

    pub(crate) fn apply(&self, e: &mut Edition, news: &[usize], reading: Option<usize>) {
        if *self == Self::default() {
            return;
        }
        let mut moved = Vec::new();
        for i in news.iter().copied().chain(reading) {
            let key = e.sections[i].key.clone();
            let mut kept = Vec::new();
            for mut a in std::mem::take(&mut e.sections[i].articles) {
                let id = identity(&key, &a);
                let matches = |s: &Story| s.matches(&id.section, &id.id);
                a.extra.rank = self.order.iter().position(matches);
                a.extra.source = Some(id.clone());
                if let Some(d) = self.designs.iter().find(|d| matches(&d.story)) {
                    if let Some(title) = &d.headline {
                        a.title = title.clone()
                    }
                    a.extra.size = d.size.clone();
                    if let Some(n) = d.photo {
                        select_photo(&mut a, n, &d.crop)
                    }
                    if Some(i) != reading
                        && let Some(k) = &d.section
                        && k != &key
                        && let Some(&dest) = news.iter().find(|&&j| e.sections[j].key == *k)
                    {
                        moved.push((dest, a));
                        continue;
                    }
                }
                kept.push(a);
            }
            e.sections[i].articles = kept;
        }
        for (i, a) in moved {
            e.sections[i].unavailable = None;
            e.sections[i].articles.push(a);
        }
    }

    /// Preserve the role of each section while moving it. Nudge links are position-dependent.
    pub(crate) fn reorder(&self, g: &mut crate::Gathered) {
        if self.sections.is_empty() {
            return;
        }
        let mut indexed: Vec<_> = std::mem::take(&mut g.edition.sections)
            .into_iter()
            .enumerate()
            .collect();
        indexed.sort_by_key(|(_, s)| {
            if crate::sources::nudges::is_nudge(&s.key) {
                return usize::MAX;
            }
            self.sections
                .iter()
                .position(|key| key == &s.key)
                .unwrap_or(usize::MAX - 1)
        });
        let mut new_index = vec![0; indexed.len()];
        for (i, (old, s)) in indexed.into_iter().enumerate() {
            new_index[old] = i;
            g.edition.sections.push(s);
        }
        for i in g.news.iter_mut().chain(g.reading.iter_mut()) {
            *i = new_index[*i];
        }
        g.news.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::feeds::photo_token;

    #[test]
    fn crop_moves_the_chosen_figure_with_its_credit() {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(32, 20)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        let mut a = Article {
            photos: vec![vec![1], out.into_inner()],
            body: format!(
                "<p>Opening</p><div class=\"figure\"><img src=\"{}\" alt=\"\"/><span class=\"caption\">Photo credit</span></div>",
                photo_token(1)
            ),
            ..Default::default()
        };
        select_photo(&mut a, 1, &Crop::Square);
        assert!(a.body.starts_with("<div class=\"figure lead\">"));
        assert_eq!(a.body.matches("Photo credit").count(), 1);
        assert_eq!(a.body.matches(&photo_token(1)).count(), 1);
        assert_eq!(a.photos[0], [1]);
        let img = image::load_from_memory(&a.photos[1]).unwrap();
        assert_eq!((img.width(), img.height()), (20, 20));
    }
}
