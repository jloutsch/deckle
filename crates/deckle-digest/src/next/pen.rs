// SPDX-License-Identifier: GPL-3.0-or-later
//! The paper's own writing. Undated pieces are drafts and never enter a gather.
use super::{
    approval,
    edits::{self, Story},
};
use crate::{Article, Config, Section};
use chrono::NaiveDate;
use deckle_core::state_file;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const LETTER: &str = "pen:letter";
pub const ARTICLES: &str = "pen:articles";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub magazines: Vec<super::magazine::Issue>,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub id: Uuid,
    pub letter: bool,
    pub title: String,
    pub byline: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub photos: Vec<super::photo::Photo>,
    pub date: Option<NaiveDate>,
}

#[derive(Deserialize)]
pub struct Change {
    pub revision: u64,
    pub piece: Piece,
    pub delete: bool,
}

fn path(cfg: &Config) -> std::path::PathBuf {
    edits::path(cfg).with_file_name("editors-pen.json")
}

pub fn load(cfg: &Config) -> Result<Book, String> {
    Ok(state_file::read_secret(&path(cfg))?.unwrap_or_default())
}

pub fn save(cfg: &Config, change: Change) -> Result<Book, String> {
    let mut book = load(cfg)?;
    if change.revision != book.revision {
        return Err("The writing desk changed. Reopen it before saving.".into());
    }
    let mut p = change.piece;
    let complete = p.date.is_some();
    let old = book.pieces.iter().position(|item| item.id == p.id);
    let old_date = old.and_then(|i| book.pieces[i].date);
    if old_date
        .into_iter()
        .chain(p.date)
        .any(|d| approval::exists(cfg, d))
    {
        return Err("Unlock the edition before changing its writing.".into());
    }
    if change.delete {
        book.pieces.remove(old.ok_or("Piece no longer exists.")?);
    } else {
        validate(&mut p, complete)?;
        if complete
            && p.letter
            && book
                .pieces
                .iter()
                .any(|other| other.id != p.id && other.letter && other.date == p.date)
        {
            return Err("This edition already has an editor’s letter.".into());
        }
        if let Some(i) = old {
            book.pieces[i] = p;
        } else if p.id.is_nil() {
            p.id = Uuid::new_v4();
            book.pieces.push(p);
        } else {
            return Err("Piece no longer exists.".into());
        }
    }
    store(cfg, book)
}

pub(super) fn validate(p: &mut Piece, included: bool) -> Result<(), String> {
    super::photo::validate(&p.photos)?;
    p.title = p.title.trim().to_string();
    p.byline = p.byline.trim().to_string();
    if p.title.chars().count() > 240
        || p.byline.chars().count() > 160
        || p.title
            .chars()
            .chain(p.byline.chars())
            .any(char::is_control)
    {
        return Err("Use a single line for the headline and byline.".into());
    }
    if p.body.len() > 400_000 {
        return Err("The manuscript is too long.".into());
    }
    if included {
        complete(p)?;
    }
    Ok(())
}

pub(super) fn complete(p: &Piece) -> Result<(), String> {
    if p.title.is_empty() || crate::print::plain(&markdown(&p.body)).trim().is_empty() {
        return Err("Add a headline and text before including this piece.".into());
    }
    Ok(())
}

pub(super) fn store(cfg: &Config, mut book: Book) -> Result<Book, String> {
    book.revision = book
        .revision
        .checked_add(1)
        .ok_or("Invalid writing revision")?;
    let bytes = serde_json::to_vec_pretty(&book).map_err(|e| e.to_string())?;
    state_file::save_owner::<Book>(&path(cfg), &bytes, true)?;
    Ok(book)
}

/// Text formatting only. Neither webviews nor readers receive user-controlled tags,
/// URLs or image sources. Keep the words inside links and the alt text of images.
pub fn markdown(body: &str) -> String {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd, html};
    let events = Parser::new(body).filter_map(|event| match event {
        Event::Html(text) | Event::InlineHtml(text) => Some(Event::Text(text)),
        Event::Start(Tag::Link { .. } | Tag::Image { .. })
        | Event::End(TagEnd::Link | TagEnd::Image) => None,
        other => Some(other),
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out.retain(|c| {
        matches!(c, '\t' | '\n' | '\r') || c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')
    });
    out
}

pub fn original(a: &Article) -> bool {
    a.extra
        .source
        .as_ref()
        .is_some_and(|s| matches!(s.section.as_str(), LETTER | ARTICLES))
}

impl Piece {
    pub fn story(&self) -> Story {
        Story {
            section: if self.letter { LETTER } else { ARTICLES }.into(),
            id: self.id.to_string(),
            title: self.title.clone(),
        }
    }
    pub fn section(&self) -> &'static str {
        if self.letter {
            "Editor’s letter"
        } else {
            "Original articles"
        }
    }
    pub(super) fn article(&self, show: bool) -> Article {
        let body = markdown(&self.body);
        let byline = (!self.byline.is_empty()).then(|| self.byline.clone());
        let mut article = Article {
            title: self.title.clone(),
            meta: byline.clone(),
            teaser: Some(crate::print::shorten(&crate::print::plain(&body), 240)),
            body,
            extra: crate::Extra {
                source: Some(self.story()),
                byline,
                ..Default::default()
            },
            ..Default::default()
        };
        if show {
            super::photo::compose(&mut article, &self.photos);
        }
        article
    }
}

impl Book {
    pub fn issue(&self, date: NaiveDate) -> impl Iterator<Item = &Piece> {
        [true, false].into_iter().flat_map(move |letter| {
            self.pieces
                .iter()
                .filter(move |p| p.letter == letter && p.date == Some(date))
        })
    }
    pub(crate) fn sections(&self, date: NaiveDate, cfg: &Config) -> Vec<Section> {
        let mut out = Vec::<Section>::new();
        for piece in self.issue(date) {
            let key = piece.story().section;
            if out.last().is_none_or(|s| s.key != key) {
                out.push(Section {
                    key,
                    title: piece.section().into(),
                    ..Default::default()
                });
            }
            out.last_mut()
                .unwrap()
                .articles
                .push(piece.article(cfg.photos));
        }
        out
    }
}
