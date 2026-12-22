// SPDX-License-Identifier: GPL-3.0-or-later
//! One issue's editorial choices, separate from recurring section settings.
use crate::Config;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

const FILE: &str = "edition-edits.json";
type Issues = BTreeMap<NaiveDate, Edits>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Story {
    pub section: String,
    // The live cache has headlines but no URLs. Saved pages have a durable queue id.
    pub id: String,
    pub title: String,
}

impl Story {
    pub fn news(section: &str, title: &str) -> Self {
        Self {
            section: section.into(),
            id: title.into(),
            title: title.into(),
        }
    }
    pub fn matches(&self, section: &str, id: &str) -> bool {
        self.section == section && self.id == id
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edits {
    #[serde(default)]
    pub layout: super::layout::Layout,
    pub lead: Option<Story>,
    pub omitted: Vec<Story>,
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Lead(Story),
    Omit(Story),
    Restore(Story),
    Limit(Option<usize>),
    Automatic,
    Reset,
    Replace(Edits),
    Lock { snapshot: u64, edits: Edits },
    Unlock,
}

pub(crate) fn path(cfg: &Config) -> PathBuf {
    cfg.state_file(FILE)
        .unwrap_or_else(|| cfg.press_state().with_file_name(FILE))
}

pub fn load(cfg: &Config, date: NaiveDate) -> Result<Edits, String> {
    Ok(deckle_core::state_file::read::<Issues>(&path(cfg))?
        .and_then(|mut issues| issues.remove(&date))
        .unwrap_or_default())
}

pub fn update(
    cfg: &Config,
    today: NaiveDate,
    draft: &super::plan::NextPaper,
    change: Change,
) -> Result<(), String> {
    if super::approval::exists(cfg, draft.date) {
        return Err("Unlock the edition before editing.".into());
    }
    let path = path(cfg);
    let mut issues = deckle_core::state_file::read::<Issues>(&path)?.unwrap_or_default();
    issues.retain(|d, _| *d >= today);
    let edits = issues.entry(draft.date).or_default();
    if *edits != draft.edits {
        return Err("This edition changed. Refresh the paper.".into());
    }
    if let Change::Lead(s) | Change::Omit(s) = &change
        && !draft
            .lead
            .iter()
            .chain(&draft.tiles)
            .chain(&draft.inside)
            .any(|t| t.story.as_ref() == Some(s))
    {
        return Err("This headline is no longer in the draft.".into());
    }
    match change {
        Change::Replace(next) => {
            next.layout.validate()?;
            if next.limit == Some(0) {
                return Err("Choose at least one news story.".into());
            }
            *edits = next;
        }
        Change::Lock { .. } | Change::Unlock => {
            return Err("Use the live preview to lock this edition.".into());
        }
        Change::Reset => *edits = Edits::default(),
        Change::Automatic => edits.lead = None,
        Change::Lead(s) => edits.lead = Some(s),
        Change::Omit(s) => {
            if edits.is_lead(&s.section, &s.id) {
                edits.lead = None;
            }
            edits.omitted.push(s);
        }
        Change::Restore(s) => edits.omitted.retain(|item| item != &s),
        Change::Limit(Some(0)) => return Err("Choose at least one news story.".into()),
        Change::Limit(n) => edits.limit = n,
    }
    issues.retain(|_, e| *e != Edits::default());
    let bytes = serde_json::to_vec_pretty(&issues).map_err(|e| e.to_string())?;
    deckle_core::state_file::save_owner::<Issues>(&path, &bytes, true)
}

impl Edits {
    pub fn is_lead(&self, section: &str, id: &str) -> bool {
        self.lead.as_ref().is_some_and(|s| s.matches(section, id))
    }
    pub fn omitted(&self, section: &str, id: &str) -> bool {
        self.omitted.iter().any(|s| s.matches(section, id))
    }
    /// Reserve a place only if the chosen headline actually survived source filtering.
    pub fn budget<'a>(&self, mut stories: impl Iterator<Item = (&'a str, &'a str)>) -> Budget<'_> {
        let reserved = stories.any(|(k, id)| self.is_lead(k, id));
        Budget {
            edits: self,
            left: self
                .limit
                .unwrap_or(usize::MAX)
                .saturating_sub(usize::from(reserved)),
            reserved,
        }
    }
}

pub struct Budget<'a> {
    edits: &'a Edits,
    left: usize,
    reserved: bool,
}

impl Budget<'_> {
    pub fn keep(&mut self, key: &str, title: &str) -> bool {
        if self.edits.omitted(key, title) {
            return false;
        }
        if self.reserved && self.edits.is_lead(key, title) {
            self.reserved = false;
            return true;
        }
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        true
    }
    pub fn remaining(&self) -> usize {
        self.left
    }
}

impl Edits {
    pub(crate) fn apply(
        &self,
        edition: &mut crate::Edition,
        news: &mut Vec<usize>,
        reading: &mut Option<usize>,
        desk: &crate::desk::Desk,
        history: &[crate::newspaper::EarlierStory],
    ) {
        if *self == Self::default() && desk.is_default() {
            return;
        }
        if let Some(index) = *reading {
            let section = &mut edition.sections[index];
            let saved = &mut section.articles;
            let before = saved.len();
            saved.retain(|a| {
                !a.extra
                    .saved_id
                    .as_ref()
                    .is_some_and(|id| self.omitted("reading", id))
            });
            if before != saved.len() {
                section.kicker = Some(crate::sources::reading::saved_count(saved.len()));
            }
            for a in saved {
                a.extra.chosen_lead = a
                    .extra
                    .saved_id
                    .as_deref()
                    .is_some_and(|id| self.is_lead("reading", id));
            }
        }
        let mut budget = self.budget(news.iter().flat_map(|&i| {
            let s = &edition.sections[i];
            s.articles
                .iter()
                .map(|a| (s.key.as_str(), a.title.as_str()))
        }));
        // Remove only sections emptied by the reader. Preserve unavailable source notices.
        let mut empty = Vec::new();
        for &index in news.iter() {
            let s = &mut edition.sections[index];
            if s.articles.is_empty() {
                continue;
            }
            s.articles.retain_mut(|a| {
                if let Some(story) = a.extra.source.as_ref().filter(|_| super::pen::original(a)) {
                    a.extra.chosen_lead = self.is_lead(&story.section, &story.id);
                    return !self.omitted(&story.section, &story.id);
                }
                a.extra.chosen_lead = self.is_lead(&s.key, &a.title);
                if desk.is_default() {
                    budget.keep(&s.key, &a.title)
                } else {
                    !self.omitted(&s.key, &a.title)
                }
            });
        }
        self.layout.apply(edition, news, *reading);
        if !desk.is_default() {
            desk.select(edition, news, self, history);
        }
        for &i in news.iter() {
            let section = &edition.sections[i];
            if section.articles.is_empty() && section.unavailable.is_none() {
                empty.push(i)
            }
        }
        if let Some(i) = *reading
            && edition.sections[i].articles.is_empty()
            && edition.sections[i].unavailable.is_none()
        {
            *reading = None;
            empty.push(i);
        }
        empty.sort_unstable();
        for index in empty.into_iter().rev() {
            edition.sections.remove(index);
            news.retain(|i| *i != index);
            for i in news.iter_mut().chain(reading.iter_mut()) {
                if *i > index {
                    *i -= 1;
                }
            }
        }
    }
}
