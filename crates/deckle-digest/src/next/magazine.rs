// SPDX-License-Identifier: GPL-3.0-or-later
//! Dated supplements share the paper's private writing book and revision.
use super::{
    approval,
    pen::{self, Book, Piece},
    photo::Width,
};
use crate::{Config, Section};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub date: NaiveDate,
    pub included: bool,
    pub cover: Cover,
    pub stories: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub name: String,
    pub headline: String,
    pub lines: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub piece: Piece,
    pub layout: Layout,
    pub column: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Feature,
    Essay,
    Column,
}

#[derive(Deserialize)]
pub struct Change {
    pub revision: u64,
    pub date: NaiveDate,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    Cover { cover: Cover },
    Include { included: bool },
    Write { entry: Entry },
    Remove { id: Uuid },
    Move { id: Uuid, up: bool },
}

pub fn save(cfg: &Config, change: Change) -> Result<Book, String> {
    let mut book = pen::load(cfg)?;
    let date = change.date;
    if book.revision != change.revision {
        return Err("The writing desk changed. Reopen it before saving.".into());
    }
    if !crate::newspaper::sunday(date) {
        return Err("Choose a Sunday.".into());
    }
    if approval::exists(cfg, date) {
        return Err("Unlock this edition before editing the magazine.".into());
    }
    let i = book
        .magazines
        .iter()
        .position(|m| m.date == date)
        .unwrap_or_else(|| {
            book.magazines.push(Issue {
                date,
                included: false,
                cover: Cover {
                    name: "Sunday Magazine".into(),
                    headline: String::new(),
                    lines: String::new(),
                },
                stories: vec![],
            });
            book.magazines.len() - 1
        });
    let issue = &mut book.magazines[i];
    let stories = &mut issue.stories;
    let index = |id| {
        stories
            .iter()
            .position(|s| s.piece.id == id)
            .ok_or("Story no longer exists.")
    };
    match change.action {
        Action::Cover { mut cover } => {
            cover.name = cover.name.trim().into();
            cover.headline = cover.headline.trim().into();
            cover.lines = cover.lines.trim().into();
            if cover.name.is_empty()
                || cover.name.chars().count() > 80
                || cover.headline.chars().count() > 240
                || cover.lines.chars().count() > 400
                || cover
                    .name
                    .chars()
                    .chain(cover.headline.chars())
                    .any(char::is_control)
                || cover.lines.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err("Check the cover name, headline and lines.".into());
            }
            issue.cover = cover;
        }
        Action::Include { included } => issue.included = included,
        Action::Write { mut entry } => {
            entry.column = entry.column.trim().into();
            if entry.layout == Layout::Column
                && (entry.column.is_empty()
                    || entry.column.chars().count() > 80
                    || entry.column.chars().any(char::is_control))
            {
                return Err("Enter a column name.".into());
            }
            if entry.layout != Layout::Column {
                entry.column.clear();
            }
            entry.piece.letter = false;
            entry.piece.date = None;
            pen::validate(&mut entry.piece, false)?;
            if entry.piece.id.is_nil() {
                entry.piece.id = Uuid::new_v4();
                stories.push(entry);
            } else {
                let at = index(entry.piece.id)?;
                stories[at] = entry;
            }
        }
        Action::Remove { id } => {
            stories.remove(index(id)?);
        }
        Action::Move { id, up } => {
            let at = index(id)?;
            let to = if up {
                at.saturating_sub(1)
            } else {
                (at + 1).min(stories.len() - 1)
            };
            stories.swap(at, to);
        }
    }
    if issue.included {
        if stories.is_empty() {
            return Err("Add a story before including the magazine.".into());
        }
        for story in stories {
            pen::complete(&story.piece)?;
            if story.layout == Layout::Essay && story.piece.photos.is_empty() {
                return Err("Add a photo to each photo essay.".into());
            }
        }
    }
    pen::store(cfg, book)
}

/// The cover body has one optional Photo Desk figure followed by plain cover lines.
/// Insert the headline between them in both print formats.
pub(crate) fn cover_parts(body: &str) -> (&str, &str) {
    body.split_at(body.find("<p>").unwrap_or(body.len()))
}

impl Book {
    pub(crate) fn supplement(&self, date: NaiveDate, cfg: &Config) -> Vec<Section> {
        let Some(issue) = self
            .magazines
            .iter()
            .find(|m| m.date == date && m.included && crate::newspaper::sunday(date))
        else {
            return vec![];
        };
        let Some(first) = issue.stories.first() else {
            return vec![];
        };
        let mut cover = first.piece.clone();
        // Keep the cover figure distinct from the story in the PDF anchor map.
        cover.id = Uuid::nil();
        cover.photos.truncate(1);
        if let Some(p) = cover.photos.first_mut() {
            p.width = Some(Width::Full);
        }
        if !issue.cover.headline.is_empty() {
            cover.title.clone_from(&issue.cover.headline);
        }
        cover.byline.clear();
        cover.body.clear();
        let mut article = cover.article(cfg.photos);
        article.extra.source = None;
        for line in issue.cover.lines.lines() {
            article
                .body
                .push_str(&format!("<p>{}</p>", crate::esc(line)));
        }
        let mut sections = vec![Section {
            key: "magazine:cover".into(),
            title: issue.cover.name.clone(),
            kicker: Some(date.format("%B %-d, %Y").to_string()),
            articles: vec![article],
            ..Default::default()
        }];
        for story in &issue.stories {
            let mut piece = story.piece.clone();
            let (kind, title) = match story.layout {
                Layout::Feature => ("feature", "Feature"),
                Layout::Essay => {
                    for photo in &mut piece.photos {
                        photo.width = Some(Width::Full);
                    }
                    ("essay", "Photo essay")
                }
                Layout::Column => ("column", story.column.as_str()),
            };
            let mut article = piece.article(cfg.photos);
            article.extra.source = None;
            sections.push(Section {
                key: format!("magazine:{kind}:{}", piece.id),
                title: title.into(),
                articles: vec![article],
                ..Default::default()
            });
        }
        sections
    }
}
