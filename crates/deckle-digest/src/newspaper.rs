// SPDX-License-Identifier: GPL-3.0-or-later
//! Local context added after the editor has finished.
use crate::{
    Article, Edition, Section, esc, front::is_recurring_feature, next::edits::Edits, print::is_news,
};
use chrono::{Datelike, NaiveDate, Weekday};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug)]
pub struct EarlierStory {
    pub teaser: Option<String>,
    pub date: NaiveDate,
    pub section: String,
    pub title: String,
    pub lead: bool,
}

pub(crate) fn sunday(date: NaiveDate) -> bool {
    date.weekday() == Weekday::Sun
}

pub(crate) fn terms(title: &str) -> HashSet<String> {
    const COMMON: &str = "after before from with into this that over about will have more than says what could news live update latest breaking video photos watch today";
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(str::to_lowercase)
        .filter(|w| !COMMON.split_whitespace().any(|v| v == w))
        .collect()
}

fn overlap(now: &HashSet<String>, old: &HashSet<String>) -> Option<usize> {
    let shared = now.intersection(old).count();
    let total = now.len().max(old.len());
    (shared >= 3 && shared * 5 >= total * 3 && now != old).then(|| shared * 100 / total)
}

pub(crate) fn compose(e: &mut Edition, history: &[EarlierStory], edits: &Edits) {
    if history.is_empty() {
        return;
    }
    let mut week = BTreeMap::new();
    let today: HashSet<_> = e
        .sections
        .iter()
        .filter(|s| is_news(&s.key))
        .flat_map(|s| s.articles.iter().map(|a| a.title.clone()))
        .collect();
    for section in e.sections.iter_mut().filter(|s| is_news(&s.key)) {
        let mut candidates = Vec::new();
        for old in history.iter().filter(|h| h.section == section.key) {
            let age = (e.date - old.date).num_days();
            if !(1..=7).contains(&age)
                || is_recurring_feature(&old.title)
                || edits.omitted(&section.key, &old.title)
                || today.contains(&old.title)
            {
                continue;
            }
            candidates.push((old, terms(&old.title)));
            if sunday(e.date) && age <= 6 && (old.lead || !week.contains_key(&old.date)) {
                week.insert(old.date, (&section.title, old));
            }
        }
        for article in &mut section.articles {
            if article
                .extra
                .coverage
                .as_ref()
                .is_some_and(|c| c.change.is_some())
                || is_recurring_feature(&article.title)
            {
                continue;
            }
            let words = terms(&article.title);
            if let Some((_, old)) = candidates
                .iter()
                .filter_map(|(old, prior)| Some((overlap(&words, prior)?, *old)))
                .max_by_key(|(score, old)| (old.date, *score))
            {
                let line = format!(
                    "Earlier coverage · {} — {}",
                    old.date.format("%a %b %-d"),
                    old.title
                );
                article.extra.earlier = Some(line.into_boxed_str());
            }
        }
    }
    let mut seen = HashSet::new();
    let mut body = String::new();
    for (day, (source, old)) in week {
        if seen.insert(&old.title) {
            body.push_str(&format!(
                "<h3 class=\"subhead\">{} · {}</h3>\n<p>{}</p>\n",
                day.format("%A, %b %-d"),
                esc(source),
                esc(&old.title)
            ));
        }
    }
    if !body.is_empty() {
        e.sections.push(Section {
            key: "week-review".into(),
            title: "The week in review".into(),
            articles: vec![Article {
                title: "From the archive".into(),
                body,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
}
