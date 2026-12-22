// SPDX-License-Identifier: GPL-3.0-or-later
//! Local editorial selection. A desk rule never requests a page or consumes a queue entry.
use crate::{
    Article, Edition,
    front::is_recurring_feature,
    newspaper::{EarlierStory, terms},
    next::edits::Edits,
    print::{plain, shorten},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const WORDS_PER_MINUTE: usize = 220;

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Desk {
    pub group: bool,
    pub updates: bool,
    pub balanced: bool,
    /// Zero keeps the whole news selection.
    pub minutes: u16,
    pub following: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub title: String,
    pub source: String,
    pub duplicate: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comparison {
    pub previous: String,
    pub current: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Coverage {
    pub reports: Vec<Report>,
    pub secondary: bool,
    pub change: Option<Comparison>,
    pub following: Option<String>,
}

impl crate::Extra {
    pub fn secondary(&self) -> bool {
        self.coverage.as_ref().is_some_and(|c| c.secondary)
    }
    pub(crate) fn desk_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(c) = &self.coverage {
            if let Some(change) = &c.change {
                lines.push(format!("Yesterday · {}", change.previous));
                lines.push(format!("Today · {}", change.current));
            }
            for report in &c.reports {
                let label = if report.duplicate {
                    "Also published by"
                } else {
                    "Related coverage"
                };
                lines.push(format!("{label} · {} — {}", report.source, report.title));
            }
        }
        lines
    }
}

fn normalized(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn related(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let shared = a.intersection(b).count();
    shared >= 3 && shared * 5 >= 3 * a.len().max(b.len())
}

pub(crate) fn canonical(link: &str) -> Option<String> {
    let mut url = crate::url::Url::parse(link).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    url.set_fragment(None);
    let pairs: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| !key.starts_with("utm_") && !matches!(key.as_ref(), "fbclid" | "gclid"))
        .map(|p| (p.0.into_owned(), p.1.into_owned()))
        .collect();
    url.set_query(None);
    if !pairs.is_empty() {
        url.query_pairs_mut().extend_pairs(pairs);
    }
    (url.path() != "/" || url.query().is_some()).then(|| url.to_string())
}

fn story_text(a: &Article) -> String {
    plain(
        a.body
            .split("<p class=\"source\">")
            .next()
            .unwrap_or_default(),
    )
}

pub fn words(a: &Article) -> usize {
    story_text(a)
        .split_whitespace()
        .count()
        .max(a.title.split_whitespace().count())
}

fn comparison(
    a: &Article,
    keys: &HashSet<String>,
    past: &[(&EarlierStory, HashSet<String>)],
) -> Option<Comparison> {
    let title = source_title(a);
    let (prior, _) = past
        .iter()
        .filter(|(old, k)| old.title == title || related(keys, k))
        .max_by_key(|(old, k)| (old.title == title, keys.intersection(k).count()))?;
    if normalized(&prior.title) != normalized(title) {
        return Some(Comparison {
            previous: prior.title.clone(),
            current: title.to_owned(),
        });
    }
    let before = prior.teaser.as_deref()?;
    let after = a.teaser.as_deref()?;
    let previous = shorten(before, 220);
    let current = shorten(after, 220);
    (!previous.is_empty() && !current.is_empty() && normalized(&previous) != normalized(&current))
        .then_some(Comparison { previous, current })
}

fn source_title(a: &Article) -> &str {
    a.extra.source.as_ref().map_or(&a.title, |s| &s.title)
}

#[derive(Debug)]
struct Candidate {
    section: usize,
    index: usize,
    terms: HashSet<String>,
    followed: Option<String>,
}

impl Desk {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    /// Run after explicit omissions and moves, before empty sections are removed.
    pub(crate) fn select(
        &self,
        e: &mut Edition,
        news: &[usize],
        edits: &Edits,
        history: &[EarlierStory],
    ) {
        let topics: Vec<_> = self
            .following
            .iter()
            .map(|s| (s, normalized(s), terms(s)))
            .filter(|(_, s, _)| !s.is_empty())
            .collect();
        let past: Vec<_> = history
            .iter()
            .filter(|old| {
                self.updates
                    && (e.date - old.date).num_days() == 1
                    && !edits.omitted(&old.section, &old.title)
                    && !is_recurring_feature(&old.title)
            })
            .map(|old| (old, terms(&old.title)))
            .collect();
        let mut candidates = Vec::new();
        for &section in news {
            for (index, a) in e.sections[section].articles.iter().enumerate() {
                if crate::next::pen::original(a) {
                    continue;
                }
                let title = source_title(a);
                let keys = if is_recurring_feature(title) {
                    HashSet::new()
                } else {
                    terms(title)
                };
                let text = format!(" {} ", normalized(title));
                let followed = topics
                    .iter()
                    .find(|(_, phrase, t)| {
                        text.contains(&format!(" {phrase} ")) || related(&keys, t)
                    })
                    .map(|(s, _, _)| (*s).clone());
                candidates.push(Candidate {
                    section,
                    index,
                    terms: keys,
                    followed,
                });
            }
        }
        candidates.sort_by_key(|c| {
            let x = &e.sections[c.section].articles[c.index].extra;
            (
                !x.chosen_lead,
                x.rank.unwrap_or(usize::MAX),
                c.followed.is_none(),
                if self.balanced { c.index } else { 0 },
            )
        });
        let mut left = if self.minutes == 0 {
            usize::MAX
        } else {
            usize::from(self.minutes) * WORDS_PER_MINUTE
        };
        let limit = edits.limit.unwrap_or(usize::MAX);
        let mut keep = HashSet::new();
        let mut urls = HashMap::new();
        let mut bodies = HashMap::new();
        let mut leads: Vec<Candidate> = Vec::new();
        for c in candidates {
            let pos = (c.section, c.index);
            let section = &e.sections[c.section];
            let a = &section.articles[c.index];
            let eligible = self.group && !is_recurring_feature(source_title(a));
            let url = if eligible {
                a.url.as_deref().and_then(canonical)
            } else {
                None
            };
            let text = story_text(a);
            let body = (eligible && text.split_whitespace().count() >= 35)
                .then(|| text.split_whitespace().collect::<Vec<_>>().join(" "));
            let duplicate = url
                .as_ref()
                .and_then(|k| urls.get(k))
                .or_else(|| body.as_ref().and_then(|k| bodies.get(k)))
                .copied();
            let cost = text
                .split_whitespace()
                .count()
                .max(a.title.split_whitespace().count());
            if duplicate.is_none() && (keep.len() >= limit || (!keep.is_empty() && cost > left)) {
                continue;
            }
            let primary = duplicate.or_else(|| {
                if !eligible || a.extra.rank.is_some() {
                    return None;
                }
                leads
                    .iter()
                    .find(|p| related(&c.terms, &p.terms))
                    .map(|p| (p.section, p.index))
            });
            let change = if self.updates && !is_recurring_feature(source_title(a)) {
                comparison(a, &c.terms, &past)
            } else {
                None
            };
            if let Some((s, i)) = primary {
                let report = Report {
                    title: a.title.clone(),
                    source: a.outlet.clone().unwrap_or_else(|| section.title.clone()),
                    duplicate: duplicate.is_some(),
                };
                e.sections[s].articles[i]
                    .extra
                    .coverage
                    .get_or_insert_with(Default::default)
                    .reports
                    .push(report);
                if duplicate.is_some() {
                    continue;
                }
            }
            keep.insert(pos);
            left = left.saturating_sub(cost);
            let meta = &mut e.sections[c.section].articles[c.index].extra;
            meta.coverage = Some(Box::new(Coverage {
                secondary: primary.is_some(),
                following: c.followed.clone(),
                change,
                ..Default::default()
            }));
            if let Some(k) = url {
                urls.insert(k, primary.unwrap_or(pos));
            }
            if let Some(k) = body {
                bodies.insert(k, primary.unwrap_or(pos));
            }
            if primary.is_none() && eligible {
                leads.push(c);
            }
        }
        for &s in news {
            let mut i = 0;
            e.sections[s].articles.retain(|a| {
                i += 1;
                crate::next::pen::original(a) || keep.contains(&(s, i - 1))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Section;
    fn paper() -> Edition {
        let section = |name: &str, titles: &[&str]| Section {
            key: name.into(),
            title: name.into(),
            articles: titles
                .iter()
                .map(|title| Article {
                    title: title.to_string(),
                    body: "news ".repeat(110),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        Edition {
            paper: "Press".into(),
            date: "2026-12-20".parse().unwrap(),
            place: String::new(),
            weather_line: None,
            large_print: false,
            design: Default::default(),
            masthead: Default::default(),
            assets: vec![],
            sections: vec![
                section(
                    "Local",
                    &[
                        "Council opens Pinehurst library expansion",
                        "Harvest begins",
                    ],
                ),
                section(
                    "Arts",
                    &[
                        "Council approves Pinehurst library expansion",
                        "Winter concert",
                    ],
                ),
                section("reading", &["Essay"]),
            ],
        }
    }

    #[test]
    fn copies_collapse_but_related_reporting_survives() {
        let mut e = paper();
        for (s, link) in [
            "https://news.test/a?id=2&utm_source=rss",
            "https://news.test/a?id=2#read",
        ]
        .iter()
        .enumerate()
        {
            e.sections[s].articles[1].url = Some(link.to_string());
        }
        e.sections[1].articles[0].body = "arts ".repeat(110);
        e.sections[0].articles[1].body = "harvest ".repeat(110);
        e.sections[1].articles[1].body = "concert ".repeat(110);
        Desk {
            group: true,
            ..Default::default()
        }
        .select(&mut e, &[0, 1], &Edits::default(), &[]);
        assert_eq!(e.sections[1].articles.len(), 1);
        assert!(e.sections[1].articles[0].extra.secondary());
        assert!(
            !e.sections[0].articles[0]
                .extra
                .coverage
                .as_ref()
                .unwrap()
                .reports[0]
                .duplicate
        );
        assert!(
            e.sections[0].articles[1]
                .extra
                .coverage
                .as_ref()
                .unwrap()
                .reports[0]
                .duplicate
        );
        assert_ne!(
            canonical("https://news.test/a?id=2"),
            canonical("https://news.test/a?id=3")
        );
        let mut e = paper();
        Desk {
            group: true,
            ..Default::default()
        }
        .select(&mut e, &[0, 1], &Edits::default(), &[]);
        assert_eq!(
            e.sections[0].articles[0]
                .extra
                .coverage
                .as_ref()
                .unwrap()
                .reports
                .len(),
            3
        );
    }

    #[test]
    fn budget_balances_news_and_keeps_an_oversized_lead() {
        let desk = Desk {
            balanced: true,
            minutes: 1,
            ..Default::default()
        };
        let mut e = paper();
        desk.select(&mut e, &[0, 1], &Edits::default(), &[]);
        assert_eq!(
            e.sections
                .iter()
                .map(|s| s.articles.len())
                .collect::<Vec<_>>(),
            [1, 1, 1]
        );
        let mut e = paper();
        let lead = &mut e.sections[1].articles[1];
        lead.extra.chosen_lead = true;
        lead.body = "long ".repeat(221);
        desk.select(&mut e, &[0, 1], &Edits::default(), &[]);
        assert!(e.sections[0].articles.is_empty());
        assert_eq!(e.sections[1].articles[0].title, "Winter concert");
        assert_eq!(e.sections[2].articles.len(), 1);
    }

    #[test]
    fn followed_story_wins_and_only_yesterday_compares() {
        let desk = Desk {
            updates: true,
            following: vec!["WINTER concert".into()],
            ..Default::default()
        };
        assert_eq!(
            desk,
            toml::from_str(&toml::to_string(&desk).unwrap()).unwrap()
        );
        for days in [1, 2] {
            let mut e = paper();
            e.sections[1].articles[1].teaser = Some("Sold out".into());
            let old = EarlierStory {
                date: e.date - chrono::Duration::days(days),
                title: "Winter concert".into(),
                section: "Local".into(),
                teaser: Some("Tickets available".into()),
                lead: false,
            };
            desk.select(
                &mut e,
                &[0, 1],
                &Edits {
                    limit: Some(1),
                    ..Default::default()
                },
                &[old],
            );
            assert!(e.sections[0].articles.is_empty());
            let c = e.sections[1].articles[0].extra.coverage.as_ref().unwrap();
            assert_eq!(c.following.as_deref(), Some("WINTER concert"));
            assert_eq!(c.change.is_some(), days == 1);
        }
    }
}
