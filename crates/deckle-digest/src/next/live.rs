// SPDX-License-Identifier: GPL-3.0-or-later
//! Headlines for tomorrow's front page, fetched politely: the feeds' RSS only, each URL at most
//! once per [`REFRESH_EVERY_MIN`] minutes, failures included (tomorrow's paper design §5.1).

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::fetch::Net;
use crate::sources::feeds::{about_the_place, as_briefs, google_news_url, parse};

/// Minutes a URL rests between fetches.
pub const REFRESH_EVERY_MIN: i64 = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveItem {
    pub title: String,
    /// The outlet, for Google News briefs and local feeds.
    pub source: Option<String>,
    pub published: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fetched {
    pub at: DateTime<Utc>,
    /// The feed's own title.
    pub title: Option<String>,
    pub items: Vec<LiveItem>,
    pub error: Option<String>,
}

/// `next.json`: what each feed URL said when last asked. Disposable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveCache {
    pub feeds: BTreeMap<String, Fetched>,
}

impl LiveCache {
    /// A missing file is an empty cache. It can be fetched again, so one that does not parse
    /// also starts empty, with a line on stderr and a copy of it kept beside it.
    pub fn load(path: &Path) -> LiveCache {
        deckle_core::state_file::rebuildable(path).value
    }

    /// Refused when the file on disk can't be read, or no copy of a damaged one was kept.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        deckle_core::state_file::save_rebuildable::<LiveCache>(path, &body)
    }
}

/// Items a feed row keeps beyond its budget, to refill from after earlier rows' stories go.
const SPARE: usize = 30;

/// What a URL is for: how old an item may be, how many are kept, and whether it's a Google
/// News search (whose titles carry the outlet).
struct Source {
    url: String,
    max_age_hours: u32,
    max_items: usize,
    briefs: bool,
    /// A local search (Local's or another place's): only its stories about the place are kept,
    /// as the press keeps them (#358).
    place: Option<String>,
}

/// The feed URL the press reads for one `[[subscribed]]` slug, so the preview shares its cache.
pub use crate::publisher::subscribed_feed_url as subscribed_url;

fn sources(cfg: &Config) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let mut push = |s: Source| {
        if !out.iter().any(|o| o.url == s.url) {
            out.push(s);
        }
    };
    if !cfg.local.google_news.trim().is_empty() {
        push(Source {
            url: google_news_url(
                &cfg.local.google_news,
                cfg.local.max_age_hours,
                cfg.local.hl.as_deref(),
                cfg.local.gl.as_deref(),
                cfg.local.ceid.as_deref(),
            ),
            max_age_hours: cfg.local.max_age_hours,
            // spares: Local drops what an earlier section printed, then refills
            max_items: cfg.local.max_items.saturating_add(SPARE),
            briefs: true,
            place: Some(cfg.local.google_news.clone()),
        });
    }
    for url in &cfg.local.feeds {
        push(Source {
            url: url.clone(),
            max_age_hours: cfg.local.max_age_hours,
            max_items: cfg.local.max_items.saturating_add(SPARE),
            briefs: false,
            place: None,
        });
    }
    // other places' local news (#102), under Local's age window
    for p in &cfg.local.places {
        let max_items = p.max_items.unwrap_or(cfg.local.max_items);
        if !p.search().is_empty() {
            push(Source {
                url: google_news_url(
                    p.search(),
                    cfg.local.max_age_hours,
                    p.hl.as_deref(),
                    p.gl.as_deref(),
                    p.ceid.as_deref(),
                ),
                max_age_hours: cfg.local.max_age_hours,
                max_items,
                briefs: true,
                place: Some(p.search().to_owned()),
            });
        }
        for url in &p.feeds {
            push(Source {
                url: url.clone(),
                max_age_hours: cfg.local.max_age_hours,
                max_items,
                briefs: false,
                place: None,
            });
        }
    }
    // each interest's searches (titles carry the outlet) and feeds (interests design §3)
    for i in &cfg.interests {
        for q in i.searches() {
            push(Source {
                url: google_news_url(
                    &q,
                    i.max_age_hours,
                    i.hl.as_deref(),
                    i.gl.as_deref(),
                    i.ceid.as_deref(),
                ),
                max_age_hours: i.max_age_hours,
                max_items: i.max_items.saturating_add(SPARE),
                briefs: true,
                place: None,
            });
        }
        for url in &i.feeds {
            push(Source {
                url: url.clone(),
                max_age_hours: i.max_age_hours,
                max_items: i.max_items.saturating_add(SPARE),
                briefs: false,
                place: None,
            });
        }
    }
    for f in &cfg.feeds {
        // every source of a section: its topic's search (titles carry the outlet), `url`, `urls`;
        // a few spare items beyond the budget, since stories an earlier row has are dropped first
        let topic = f
            .topic
            .map(|t| t.url(f.hl.as_deref(), f.gl.as_deref(), f.ceid.as_deref()));
        for url in f.sources() {
            push(Source {
                briefs: topic.as_ref() == Some(&url),
                url,
                max_age_hours: cfg.max_age_hours,
                max_items: f.max_items.saturating_add(SPARE),
                place: None,
            });
        }
    }
    // each subscribed slug, under its group's age window
    for (g, slug, _) in crate::config::subscribed_sections(cfg) {
        let max_items = g.max_items.unwrap_or(cfg.local.max_items);
        push(Source {
            url: subscribed_url(cfg, g, slug),
            max_age_hours: g.max_age_hours.unwrap_or(cfg.local.max_age_hours),
            max_items: max_items.saturating_add(SPARE),
            briefs: false,
            place: None,
        });
    }
    out
}

/// The URLs the front page reads: the Google News search, `[local] feeds`, other places' searches
/// and feeds, then `[[feeds]]` and `[[subscribed]]`.
pub fn live_urls(cfg: &Config) -> Vec<String> {
    sources(cfg).into_iter().map(|s| s.url).collect()
}

/// Fetches each URL whose last fetch is [`REFRESH_EVERY_MIN`] or more minutes old, one at a
/// time, and forgets URLs no longer in the config. Returns the requests made.
pub fn refresh(cfg: &Config, cache: &mut LiveCache, now: DateTime<Utc>, net: &dyn Net) -> usize {
    let wanted = sources(cfg);
    cache
        .feeds
        .retain(|url, _| wanted.iter().any(|s| s.url == *url));
    let mut requests = 0;
    for s in wanted {
        if cache
            .feeds
            .get(&s.url)
            .is_some_and(|f| now - f.at < Duration::minutes(REFRESH_EVERY_MIN))
        {
            continue;
        }
        requests += 1;
        let fetched = match net
            .get(&s.url)
            .and_then(|b| parse(&b, now, s.max_age_hours))
        {
            Ok((title, items)) => {
                // a local search keeps only its place's stories before the cut, as the press does
                let items = match &s.place {
                    Some(q) => about_the_place(items, q),
                    None => items,
                };
                let mut items = if s.briefs { as_briefs(items) } else { items };
                items.truncate(s.max_items);
                Fetched {
                    at: now,
                    title,
                    items: items
                        .into_iter()
                        .map(|i| LiveItem {
                            title: i.title,
                            source: i.source,
                            published: i.published,
                        })
                        .collect(),
                    error: None,
                }
            }
            Err(e) => Fetched {
                at: now,
                title: None,
                items: Vec::new(),
                error: Some(e),
            },
        };
        cache.feeds.insert(s.url, fetched);
    }
    requests
}

/// When headlines were last checked: the newest fetch.
pub fn checked(cache: &LiveCache) -> Option<DateTime<Utc>> {
    cache.feeds.values().map(|f| f.at).max()
}
