// SPDX-License-Identifier: GPL-3.0-or-later
//! Tomorrow's paper, so far: live headlines (Task 5) and the composed view (Task 6).

use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};
use deckle_digest::config::{Config, FeedConfig, InterestConfig};
use deckle_digest::next::live::{LiveCache, REFRESH_EVERY_MIN, checked, live_urls, refresh};
use deckle_digest::sources::feeds::google_news_url;

const SCIENCE: &str = "https://science.example.org/rss";
const OTHER: &str = "https://other.example.org/feed";

fn t0() -> DateTime<Utc> {
    "2026-10-22T19:08:00Z".parse().unwrap()
}

fn cfg() -> Config {
    Config {
        title: "The Morning Deckle".into(),
        place: "Linden Falls, NC".into(),
        feeds: vec![
            FeedConfig {
                name: "Science".into(),
                url: SCIENCE.into(),
                max_items: 10,
                ..Default::default()
            },
            FeedConfig {
                name: "Other".into(),
                url: OTHER.into(),
                max_items: 10,
                ..Default::default()
            },
        ],
        ..Config::default()
    }
}

/// Serves the fixtures and counts requests; any other URL fails.
struct Counting {
    log: Mutex<Vec<String>>,
}

impl Counting {
    fn new() -> Self {
        Counting {
            log: Mutex::new(Vec::new()),
        }
    }
    fn count(&self) -> usize {
        self.log.lock().unwrap().len()
    }
}

impl deckle_digest::Net for Counting {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.log.lock().unwrap().push(url.to_owned());
        if url.starts_with("https://news.google.com/") {
            Ok(include_bytes!("../fixtures/next/gnews.xml").to_vec())
        } else if url == SCIENCE || url == OTHER {
            Ok(include_bytes!("../fixtures/next/science.xml").to_vec())
        } else {
            Err(format!("offline: {url}"))
        }
    }
    fn get_page(&self, url: &str) -> Result<Vec<u8>, String> {
        panic!("an article page was fetched: {url}")
    }
}

#[test]
fn live_throttles_per_url() {
    let net = Counting::new();
    let mut cache = LiveCache::default();
    let c = cfg();
    assert_eq!(refresh(&c, &mut cache, t0(), &net), 2);
    assert_eq!(
        refresh(&c, &mut cache, t0() + Duration::minutes(10), &net),
        0
    );
    assert_eq!(
        refresh(
            &c,
            &mut cache,
            t0() + Duration::minutes(REFRESH_EVERY_MIN + 1),
            &net
        ),
        2
    );
    assert_eq!(net.count(), 4);
    assert_eq!(checked(&cache), Some(t0() + Duration::minutes(31)));
}

#[test]
fn live_failure_waits_too() {
    let net = Counting::new();
    let mut c = cfg();
    c.feeds[1].url = "https://down.example.org/feed".into();
    let mut cache = LiveCache::default();
    refresh(&c, &mut cache, t0(), &net);
    let f = &cache.feeds["https://down.example.org/feed"];
    assert!(f.error.as_deref().unwrap().contains("offline"));
    assert!(f.items.is_empty());
    assert_eq!(
        refresh(&c, &mut cache, t0() + Duration::minutes(10), &net),
        0
    );
    assert_eq!(
        refresh(&c, &mut cache, t0() + Duration::minutes(31), &net),
        2
    );
}

#[test]
fn live_only_feed_urls() {
    // weather, lottery and On This Day are on in the default sections; none is fetched
    let net = Counting::new();
    let mut c = cfg();
    c.local.google_news = "Linden Falls".into();
    c.local.feeds = vec![OTHER.into()];
    let mut cache = LiveCache::default();
    refresh(&c, &mut cache, t0(), &net);
    let urls = live_urls(&c);
    assert_eq!(urls.len(), 3, "{urls:?}: the shared URL is fetched once");
    assert!(urls[0].starts_with("https://news.google.com/rss/search?q=Linden+Falls"));
    for u in net.log.lock().unwrap().iter() {
        assert!(urls.contains(u), "{u}");
    }
}

#[test]
fn live_briefs_and_age_window() {
    let net = Counting::new();
    let mut c = cfg();
    c.local.google_news = "Linden Falls".into();
    c.local.max_age_hours = 48;
    c.max_age_hours = 36;
    let mut cache = LiveCache::default();
    refresh(&c, &mut cache, t0(), &net);
    let g = &cache.feeds[&live_urls(&c)[0]];
    let titles: Vec<(&str, Option<&str>)> = g
        .items
        .iter()
        .map(|i| (i.title.as_str(), i.source.as_deref()))
        .collect();
    // split into headline and source; the 10-day-old one is past Local's 48 hours, and the leaf
    // story never names Linden Falls, so Local's search leaves it out as the press does (#358)
    assert_eq!(
        titles,
        [(
            "Linden Falls council votes on the bridge",
            Some("The Linden Ledger")
        )]
    );
    let s = &cache.feeds[SCIENCE];
    assert_eq!(s.title.as_deref(), Some("Science Daily Brief"));
    assert_eq!(s.items.len(), 3, "last month's item is past 36 hours");
}

#[test]
fn renamed_feed_keeps_headlines_removed_is_pruned() {
    let net = Counting::new();
    let mut c = cfg();
    let mut cache = LiveCache::default();
    refresh(&c, &mut cache, t0(), &net);
    c.feeds[0].name = "Discoveries".into();
    assert_eq!(
        refresh(&c, &mut cache, t0() + Duration::minutes(5), &net),
        0
    );
    assert_eq!(cache.feeds[SCIENCE].items.len(), 3);
    c.feeds.remove(0);
    refresh(&c, &mut cache, t0() + Duration::minutes(6), &net);
    assert!(!cache.feeds.contains_key(SCIENCE));
}

#[test]
fn live_cache_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("digest/next.json");
    assert_eq!(LiveCache::load(&path), LiveCache::default());
    let mut cache = LiveCache::default();
    refresh(&cfg(), &mut cache, t0(), &Counting::new());
    cache.save(&path).unwrap();
    assert_eq!(LiveCache::load(&path), cache);
    std::fs::write(&path, "garbage").unwrap();
    assert_eq!(LiveCache::load(&path), LiveCache::default());
}

// --- composing the next paper (Task 6) ---

use std::collections::BTreeMap;

use chrono::{NaiveDate, TimeZone};
use chrono_tz::Tz;
use deckle_digest::config::{SectionKind, Units};
use deckle_digest::next::History;
use deckle_digest::next::live::{Fetched, LiveItem};
use deckle_digest::next::plan::{Inputs, NextPaper, POSITIONS_PER_PAGE, plan, saved_line};
use deckle_digest::reading::{Entry, State};

const LOCAL: &str = "https://ledger.example.com/rss";

fn ny() -> Tz {
    "America/New_York".parse().unwrap()
}

fn local(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Tz> {
    ny().with_ymd_and_hms(y, mo, d, h, mi, 0).single().unwrap()
}

/// 2026-10-22 15:08 in New York.
fn now() -> DateTime<Tz> {
    local(2026, 10, 22, 15, 8)
}

fn paper_cfg() -> Config {
    Config {
        title: "The Morning Deckle".into(),
        place: "Linden Falls, NC".into(),
        sections: vec![
            SectionKind::Reading,
            SectionKind::Weather,
            SectionKind::Local,
            SectionKind::Feeds,
            SectionKind::Horoscope,
            SectionKind::Onthisday,
        ],
        feeds: vec![FeedConfig {
            name: "Science".into(),
            url: SCIENCE.into(),
            max_items: 10,
            ..Default::default()
        }],
        ..Config::default()
    }
}

fn saved(id: &str, url: Option<&str>, title: Option<&str>, at: DateTime<Tz>) -> Entry {
    Entry {
        id: id.into(),
        url: url.map(String::from),
        file: None,
        title: title.map(String::from),
        saved_at: at.with_timezone(&Utc),
        source: "cli".into(),
        state: State::Pending,
        tries: 0,
        printed_in: None,
        note: None,
        tried_on: None,
        waits: 0,
    }
}

fn two_saved() -> Vec<Entry> {
    vec![
        saved(
            "a",
            Some("https://www.theatlantic.com/a"),
            Some("The long way home"),
            local(2026, 10, 22, 9, 14),
        ),
        saved(
            "b",
            Some("https://example.org/b"),
            Some("Second thoughts"),
            local(2026, 10, 22, 11, 2),
        ),
    ]
}

fn fetched(items: &[(&str, DateTime<Tz>)]) -> Fetched {
    Fetched {
        at: now().with_timezone(&Utc),
        title: Some("Science Daily Brief".into()),
        items: items
            .iter()
            .map(|(t, at)| LiveItem {
                title: (*t).into(),
                source: None,
                published: Some(at.with_timezone(&Utc)),
            })
            .collect(),
        error: None,
    }
}

struct Setup {
    cfg: Config,
    queue: Vec<Entry>,
    live: LiveCache,
    history: History,
    shares: BTreeMap<String, u8>,
    stopped: Option<NaiveDate>,
}

impl Setup {
    fn new() -> Self {
        Setup {
            cfg: paper_cfg(),
            queue: Vec::new(),
            live: LiveCache::default(),
            history: History::default(),
            shares: BTreeMap::new(),
            stopped: None,
        }
    }
    fn plan(&self) -> NextPaper {
        plan(&Inputs {
            cfg: &self.cfg,
            now: now(),
            at: Some((5, 30)),
            stopped: self.stopped,
            queue: &self.queue,
            live: &self.live,
            history: &self.history,
            shares: &self.shares,
            week: Vec::new(),
        })
    }
}

fn labels(p: &NextPaper) -> Vec<String> {
    p.tiles
        .iter()
        .map(|t| match &t.title {
            Some(title) => format!("{} | {title}", t.kicker),
            None => t.kicker.clone(),
        })
        .collect()
}

#[test]
fn masthead_is_the_next_edition() {
    let p = Setup::new().plan();
    assert_eq!(p.date, NaiveDate::from_ymd_opt(2026, 10, 23).unwrap());
    assert_eq!(p.number, 296);
    assert_eq!(p.paper, "The Morning Deckle");
    assert_eq!(p.place, "Linden Falls, NC");
    assert!(p.weather);
}

#[test]
fn saved_article_leads_without_local() {
    let mut s = Setup::new();
    s.queue = two_saved();
    let p = s.plan();
    let lead = p.lead.as_ref().unwrap();
    assert_eq!(lead.kicker, "YOUR READING · THEATLANTIC.COM");
    assert_eq!(lead.title.as_deref(), Some("The long way home"));
    assert_eq!(
        lead.reason.as_deref(),
        Some("Saved at 9:14 this morning. Leads the paper because nothing local outranks it yet.")
    );
    assert_eq!(
        labels(&p),
        [
            "YOUR READING · EXAMPLE.ORG | Second thoughts",
            "Local · 12 slots",
            "Science · 10 slots",
            "Horoscope · fills at press time",
            "On This Day · fills at press time",
        ]
    );
    assert_eq!(
        p.tiles[0].reason.as_deref(),
        Some("Saved at 11:02 this morning.")
    );
    assert!(p.tiles[1].dashed && p.tiles[3].dashed && !p.tiles[0].dashed);
}

#[test]
fn local_leads_when_fetched() {
    let mut s = Setup::new();
    s.queue = two_saved();
    s.cfg.local.feeds = vec![LOCAL.into()];
    s.live.feeds.insert(
        LOCAL.into(),
        fetched(&[("Bridge vote tonight", local(2026, 10, 22, 12, 0))]),
    );
    let p = s.plan();
    let lead = p.lead.as_ref().unwrap();
    assert_eq!(lead.title.as_deref(), Some("Bridge vote tonight"));
    assert_eq!(
        lead.reason.as_deref(),
        Some("Leads the paper: local news always leads.")
    );
    let l = labels(&p);
    assert_eq!(
        &l[..2],
        [
            "YOUR READING · THEATLANTIC.COM | The long way home",
            "YOUR READING · EXAMPLE.ORG | Second thoughts",
        ]
    );
}

#[test]
fn feed_leads_line() {
    let mut s = Setup::new();
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[("Comet brightens", local(2026, 10, 22, 14, 0))]),
    );
    let p = s.plan();
    assert_eq!(
        p.lead.unwrap().reason.as_deref(),
        Some("Leads the paper: nothing local yet, and Science comes first in your page plan.")
    );
}

#[test]
fn a_recurring_feature_neither_leads_nor_takes_a_tile() {
    let mut s = Setup::new();
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[
            ("Your Aries horoscope for today", local(2026, 10, 22, 14, 0)),
            ("Comet brightens", local(2026, 10, 22, 13, 0)),
        ]),
    );
    assert_eq!(
        s.plan().lead.unwrap().title.as_deref(),
        Some("Comet brightens")
    );
    s.queue = two_saved(); // so Science is a tile, not the lead
    let p = s.plan();
    let t = p.tiles.iter().find(|t| t.key == "feeds:Science").unwrap();
    assert_eq!(t.title.as_deref(), Some("Comet brightens"));
}

#[test]
fn a_feed_with_no_source_is_a_row_not_a_crash() {
    let mut s = Setup::new();
    s.cfg.feeds.push(FeedConfig {
        name: "Blank".into(),
        max_items: 10,
        ..Default::default()
    });
    let p = s.plan();
    let t = p.tiles.iter().find(|t| t.key == "feeds:Blank").unwrap();
    assert!(t.dashed);
}

#[test]
fn new_since_last_press() {
    let mut s = Setup::new();
    s.queue = two_saved(); // so Science is a tile, not the lead
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[
            ("Comet brightens", local(2026, 10, 22, 14, 0)),
            ("Ocean floor mapped", local(2026, 10, 22, 6, 10)),
            ("Bees count", local(2026, 10, 22, 5, 0)),
        ]),
    );
    let p = s.plan();
    let t = p.tiles.iter().find(|t| t.key == "feeds:Science").unwrap();
    assert_eq!(t.kicker, "SCIENCE · 2 NEW SINCE 05:30");
    assert_eq!(t.title.as_deref(), Some("Comet brightens"));
    assert!(!t.dashed);
}

#[test]
fn saved_line_table() {
    let at = |d: u32, h: u32, m: u32| local(2026, 10, d, h, m);
    let now = at(22, 18, 0);
    let line = |s| saved_line(s, now, Units::Imperial);
    assert_eq!(line(at(22, 11, 59)), "Saved at 11:59 this morning.");
    assert_eq!(line(at(22, 12, 0)), "Saved at 12:00 this afternoon.");
    assert_eq!(line(at(22, 17, 0)), "Saved at 5:00 this evening.");
    assert_eq!(line(at(21, 9, 14)), "Saved yesterday at 9:14.");
    assert_eq!(line(at(16, 9, 14)), "Saved Friday.");
    assert_eq!(line(at(15, 9, 14)), "Saved Oct 15.");
    assert_eq!(
        saved_line(at(22, 9, 14), now, Units::Metric),
        "Saved at 09:14 this morning."
    );
}

#[test]
fn untitled_saved_page() {
    let mut s = Setup::new();
    let mut e = saved("p", None, None, local(2026, 10, 22, 9, 0));
    e.file = Some("reading/x/page.html".into());
    s.queue = vec![e];
    let lead = s.plan().lead.unwrap();
    assert_eq!(lead.kicker, "YOUR READING");
    assert_eq!(lead.title.as_deref(), Some("page.html"));
}

#[test]
fn interest_rows_show_the_search_and_filter_the_cache_for_relevance() {
    let mut s = Setup::new();
    s.cfg.sections = vec![SectionKind::Local, SectionKind::Interests];
    s.cfg.interests = vec![InterestConfig {
        name: "Rust".into(),
        not: vec!["Rust Belt".into()],
        max_items: 5,
        max_age_hours: 72,
        ..Default::default()
    }];
    let url = google_news_url("\"Rust\"", 72, None, None, None);
    assert!(live_urls(&s.cfg).contains(&url), "{:?}", live_urls(&s.cfg));
    s.live.feeds.insert(
        url,
        fetched(&[
            ("Rust 2.0 lands", local(2026, 10, 22, 14, 0)),
            ("Trust funds", local(2026, 10, 22, 13, 0)),
            ("Rust Belt voters", local(2026, 10, 22, 12, 0)),
        ]),
    );
    let p = s.plan();
    let row = p.plan.iter().find(|r| r.key == "interests:Rust").unwrap();
    assert_eq!(row.kind, SectionKind::Interests);
    assert_eq!(row.interest, Some(0));
    assert_eq!(row.feed, None);
    assert_eq!(row.detail, "\"Rust\"");
    assert_eq!((row.budget.as_str(), row.items), ("5 stories", Some(5)));
    // one relevant story, and with nothing local it leads the paper: "Trust funds" and
    // "Rust Belt voters" never make it in
    let lead = p.lead.unwrap();
    assert_eq!(lead.key, "interests:Rust");
    assert_eq!(lead.title.as_deref(), Some("Rust 2.0 lands"));
    assert!(p.tiles.iter().all(|t| t.key != "interests:Rust"));
}

#[test]
fn plan_rows_and_budgets() {
    let mut s = Setup::new();
    s.queue = (0..3)
        .map(|i| {
            saved(
                &format!("{i}"),
                Some("https://e.com/x"),
                Some("X"),
                local(2026, 10, 22, 9, i),
            )
        })
        .collect();
    s.cfg.local.max_items = 3;
    let p = s.plan();
    let row = |key: &str| p.plan.iter().find(|r| r.key == key).unwrap().clone();
    let r = row("reading");
    assert_eq!(
        (r.detail.as_str(), r.budget.as_str(), r.items),
        ("3 saved today", "all", Some(10))
    );
    let l = row("local");
    assert_eq!((l.budget.as_str(), l.items), ("3 stories", Some(3)));
    let sci = row("feeds:Science");
    assert_eq!(
        (sci.feed, sci.detail.as_str()),
        (Some(0), "science.example.org")
    );
    assert_eq!(
        row("weather").detail,
        "Linden Falls, NC · 5-day box and almanac"
    );
    assert_eq!(row("horoscope").budget, "12 signs");
    assert_eq!(row("horoscope").detail, "all 12 signs");
    assert_eq!(p.plan.last().unwrap().budget, "back page");
    assert_eq!(p.plan.last().unwrap().key, "onthisday");
    let keys: Vec<&str> = p.plan.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "reading",
            "weather",
            "local",
            "feeds:Science",
            "horoscope",
            "onthisday"
        ]
    );
    let off: Vec<&str> = p.off.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(off, ["shelf", "lottery", "puzzle"]);

    // twelve waiting, ten fit; a cached channel title names the feed; Your Day on the weather
    s.queue = (0..12)
        .map(|i| {
            saved(
                &format!("{i}"),
                Some("https://e.com/x"),
                Some("X"),
                local(2026, 10, 21, 9, i),
            )
        })
        .collect();
    s.live.feeds.insert(SCIENCE.into(), fetched(&[]));
    s.cfg.day.calendars = vec!["~/home.ics".into()];
    let p = s.plan();
    let row = |key: &str| p.plan.iter().find(|r| r.key == key).unwrap().clone();
    let r = row("reading");
    assert_eq!(
        (r.detail.as_str(), r.budget.as_str()),
        ("10 of 12 fit; the rest wait", "10")
    );
    assert_eq!(row("feeds:Science").detail, "Science Daily Brief");
    assert!(row("weather").detail.ends_with(" · Your Day"));
}

#[test]
fn readership_note_at_threshold() {
    let mut s = Setup::new();
    s.shares.insert("horoscope".into(), 20);
    s.shares.insert("local".into(), 21);
    let p = s.plan();
    let row = |key: &str| p.plan.iter().find(|r| r.key == key).unwrap().clone();
    assert!(
        row("horoscope")
            .detail
            .ends_with(" · you get to it about 20% of days")
    );
    assert!(!row("local").detail.contains("you get to it"));
}

#[test]
fn estimate_defaults_and_history() {
    let mut s = Setup::new();
    s.queue = two_saved();
    s.queue
        .push(saved("c", None, Some("C"), local(2026, 10, 22, 12, 0)));
    // front 2, reading 3×3, weather 2, local 1.5×12, Science 1.5×10, horoscope 0.25×12, OTD 2
    let want: f64 = 2.0 + 3.0 * 3.0 + 2.0 + 1.5 * 12.0 + 1.5 * 10.0 + 0.25 * 12.0 + 2.0;
    assert_eq!(s.plan().pages, want.round() as u32);

    s.history = History {
        per_item: [("local".to_owned(), 900.0)].into(),
        whole: [("front".to_owned(), 3600.0)].into(),
    };
    let local_pages = 900.0 * 12.0 / POSITIONS_PER_PAGE;
    let want: f64 = 2.0 + 3.0 * 3.0 + 2.0 + local_pages + 1.5 * 10.0 + 0.25 * 12.0 + 2.0;
    assert_eq!(s.plan().pages, want.round() as u32);

    // fetched Science with two fresh items plans two, not its budget of ten
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[
            ("A", local(2026, 10, 22, 14, 0)),
            ("B", local(2026, 10, 22, 13, 0)),
        ]),
    );
    let want: f64 = 2.0 + 3.0 * 3.0 + 2.0 + local_pages + 1.5 * 2.0 + 0.25 * 12.0 + 2.0;
    assert_eq!(s.plan().pages, want.round() as u32);
}

#[test]
fn stopped_shows_the_paper_after() {
    let mut s = Setup::new();
    s.stopped = NaiveDate::from_ymd_opt(2026, 10, 23);
    let p = s.plan();
    assert_eq!(p.date, NaiveDate::from_ymd_opt(2026, 10, 24).unwrap());
    assert_eq!(p.number, 297);
}

#[test]
fn next_paper_serializes_camel_case() {
    let mut s = Setup::new();
    s.queue = two_saved();
    let v = serde_json::to_value(s.plan()).unwrap();
    assert!(
        v["lead"]["kicker"]
            .as_str()
            .unwrap()
            .starts_with("YOUR READING")
    );
    assert_eq!(v["plan"][0]["key"], "reading");
    assert!(v["pages"].as_u64().unwrap() >= 1);
    assert!(v["press"]["next"].is_string());
}

#[test]
fn saved_articles_print_even_with_reading_off() {
    // the press puts Your Reading first when something is saved and it's off (gather): the
    // preview must lead with it too
    let mut s = Setup::new();
    s.cfg.sections.retain(|k| *k != SectionKind::Reading);
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[("Comet brightens", local(2026, 10, 22, 14, 0))]),
    );
    assert_eq!(s.plan().lead.unwrap().kicker, "SCIENCE · 1 NEW SINCE 05:30");
    s.queue = two_saved();
    let p = s.plan();
    assert_eq!(p.plan[0].key, "reading");
    assert!(p.off.iter().all(|r| r.key != "reading"));
    assert_eq!(p.lead.unwrap().kicker, "YOUR READING · THEATLANTIC.COM");
}

#[test]
fn the_puzzle_has_a_row_and_a_tile() {
    let mut s = Setup::new();
    let before = s.plan().pages;
    // between the horoscope and On This Day, as the starter has it
    s.cfg.sections.insert(5, SectionKind::Puzzle);
    let p = s.plan();
    let row = p.plan.iter().find(|r| r.key == "puzzle").unwrap();
    assert_eq!(row.name, "Puzzle");
    assert_eq!(row.detail, "Mini crossword from yesterday's headlines");
    assert_eq!((row.budget.as_str(), row.items), ("1 page", None));
    let t = p.tiles.iter().find(|t| t.key == "puzzle").unwrap();
    assert_eq!(t.kicker, "Puzzle · yesterday's answers");
    assert!(t.dashed);
    assert_eq!(p.pages, before + 1);
    // off, it's listed to switch on
    s.cfg.sections.retain(|k| *k != SectionKind::Puzzle);
    assert!(s.plan().off.iter().any(|r| r.key == "puzzle"));
}

#[test]
fn other_places_have_rows_tiles_and_headlines() {
    use deckle_digest::config::PlaceNews;
    let mut s = Setup::new();
    s.cfg.local.places = vec![
        PlaceNews {
            name: "Asheville, NC".into(),
            google_news: "Asheville NC".into(),
            feeds: Vec::new(),
            max_items: Some(4),
            hl: None,
            gl: None,
            ceid: None,
        },
        PlaceNews {
            name: "Boone".into(),
            google_news: String::new(),
            feeds: vec!["https://boone.example/rss".into()],
            max_items: None,
            hl: None,
            gl: None,
            ceid: None,
        },
    ];
    // each place's sources are fetched, under Local's limits
    let urls = live_urls(&s.cfg);
    assert!(
        urls.iter().any(|u| u.contains("q=Asheville+NC")),
        "{urls:?}"
    );
    assert!(urls.contains(&"https://boone.example/rss".to_owned()));
    s.live.feeds.insert(
        "https://boone.example/rss".into(),
        fetched(&[("Boone council meets", local(2026, 10, 22, 13, 0))]),
    );
    let p = s.plan();
    let keys: Vec<&str> = p.plan.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "reading",
            "weather",
            "local",
            "local:Asheville, NC",
            "local:Boone",
            "feeds:Science",
            "horoscope",
            "onthisday"
        ]
    );
    let row = |k: &str| p.plan.iter().find(|r| r.key == k).unwrap().clone();
    let a = row("local:Asheville, NC");
    assert_eq!(
        (a.name.as_str(), a.kind, a.place, a.items),
        ("Asheville, NC", SectionKind::Local, Some(0), Some(4))
    );
    assert_eq!(a.detail, "Google News");
    assert_eq!(
        (row("local:Boone").place, row("local:Boone").items),
        (Some(1), Some(12))
    );
    assert_eq!(row("local").place, None);
    // the main Local is still the only local tier: Boone's headline leads like a feed's
    let lead = p.lead.clone().unwrap();
    assert_eq!(lead.title.as_deref(), Some("Boone council meets"));
    assert_eq!(
        lead.reason.as_deref(),
        Some("Leads the paper: nothing local yet, and Boone comes first in your page plan.")
    );
    let t = labels(&p);
    assert!(t.contains(&"Asheville, NC · 4 slots".to_owned()), "{t:?}");
}

#[test]
fn another_place_reads_its_own_google_news_edition() {
    use deckle_digest::config::PlaceNews;
    let mut s = Setup::new();
    s.cfg.local.places = vec![PlaceNews {
        name: "Roma".into(),
        google_news: "Roma".into(),
        hl: Some("it".into()),
        gl: Some("IT".into()),
        ceid: Some("IT:it".into()),
        feeds: Vec::new(),
        max_items: None,
    }];
    let url = google_news_url(
        "Roma",
        s.cfg.local.max_age_hours,
        Some("it"),
        Some("IT"),
        Some("IT:it"),
    );
    assert!(live_urls(&s.cfg).contains(&url), "{:?}", live_urls(&s.cfg));
    s.live.feeds.insert(
        url,
        fetched(&[(
            "Il Campidoglio approva il bilancio",
            local(2026, 10, 22, 13, 0),
        )]),
    );
    // the row reads the place's own edition from the cache, not Local's
    let lead = s.plan().lead.unwrap();
    assert_eq!(
        lead.title.as_deref(),
        Some("Il Campidoglio approva il bilancio")
    );
}

// --- topic sections (Task 8) ---

use deckle_digest::config::Topic;

#[test]
fn topic_feed_is_fetched_by_its_topic_url() {
    let net = Counting::new();
    let mut c = cfg();
    c.feeds = vec![FeedConfig {
        name: "Science".into(),
        topic: Some(Topic::Science),
        max_items: 5,
        ..Default::default()
    }];
    let topic_url = Topic::Science.url(None, None, None);
    assert_eq!(live_urls(&c), std::slice::from_ref(&topic_url));
    let mut cache = LiveCache::default();
    assert_eq!(refresh(&c, &mut cache, t0(), &net), 1);
    // "Headline - Source" is split, as for any Google News item
    let item = &cache.feeds[&topic_url].items[0];
    assert_eq!(item.title, "Linden Falls council votes on the bridge");
    assert_eq!(item.source.as_deref(), Some("The Linden Ledger"));
    // and the plan row reads it, titled by the feed's own title
    let mut s = Setup::new();
    s.cfg.feeds = c.feeds.clone();
    s.live = cache;
    let p = s.plan();
    let row = p.plan.iter().find(|r| r.name == "Science").unwrap();
    assert_eq!(row.detail, "\"Linden Falls\" - Google News");
}

#[test]
fn topic_detail_falls_back_to_its_title() {
    let mut s = Setup::new();
    s.cfg.feeds = vec![FeedConfig {
        name: "Science".into(),
        topic: Some(Topic::Science),
        max_items: 5,
        ..Default::default()
    }];
    let p = s.plan();
    assert_eq!(
        p.plan.iter().find(|r| r.name == "Science").unwrap().detail,
        "Science"
    );
}

#[test]
fn multi_source_row_merges_and_dedupes() {
    let mut s = Setup::new();
    s.cfg.feeds = vec![FeedConfig {
        name: "Science".into(),
        url: SCIENCE.into(),
        urls: vec![OTHER.into()],
        max_items: 3,
        ..Default::default()
    }];
    s.queue = two_saved(); // so the feed is a tile list, not the lead
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[
            ("Comet brightens", local(2026, 10, 22, 14, 0)),
            ("Bees count", local(2026, 10, 22, 9, 0)),
        ]),
    );
    s.live.feeds.insert(
        OTHER.into(),
        fetched(&[
            ("COMET  brightens!", local(2026, 10, 22, 13, 0)),
            ("Ocean floor mapped", local(2026, 10, 22, 11, 0)),
            ("Old news", local(2026, 10, 20, 11, 0)),
        ]),
    );
    let p = s.plan();
    let row = p.plan.iter().find(|r| r.name == "Science").unwrap();
    assert_eq!(row.detail, "Science Daily Brief");
    assert_eq!(row.budget, "3 stories");
    // newest first, the repeated story once, cut to 3: the tile shows the newest
    assert!(
        labels(&p)
            .iter()
            .any(|l| l == "SCIENCE · 3 NEW SINCE 05:30 | Comet brightens"),
        "{:?}",
        labels(&p)
    );
}

#[test]
fn row_drops_a_title_an_earlier_row_has() {
    let mut s = Setup::new();
    s.cfg.local.feeds = vec![LOCAL.into()];
    s.cfg.feeds = vec![
        FeedConfig {
            name: "Science".into(),
            url: SCIENCE.into(),
            max_items: 1,
            ..Default::default()
        },
        FeedConfig {
            name: "Other".into(),
            url: OTHER.into(),
            max_items: 1,
            ..Default::default()
        },
    ];
    s.queue = two_saved();
    s.live.feeds.insert(
        LOCAL.into(),
        fetched(&[("Comet brightens", local(2026, 10, 22, 12, 0))]),
    );
    s.live.feeds.insert(
        SCIENCE.into(),
        fetched(&[
            ("Comet brightens", local(2026, 10, 22, 14, 0)),
            ("Bees count", local(2026, 10, 22, 9, 0)),
        ]),
    );
    s.live.feeds.insert(
        OTHER.into(),
        fetched(&[
            ("Bees count", local(2026, 10, 22, 13, 0)),
            ("Ocean floor mapped", local(2026, 10, 22, 11, 0)),
        ]),
    );
    let p = s.plan();
    // Local keeps the comet; Science drops it and refills with the bees; Other drops the bees
    let l = labels(&p);
    assert!(
        l.iter()
            .any(|x| x == "SCIENCE · 1 NEW SINCE 05:30 | Bees count"),
        "{l:?}"
    );
    assert!(
        l.iter()
            .any(|x| x == "OTHER · 1 NEW SINCE 05:30 | Ocean floor mapped"),
        "{l:?}"
    );
    // Local still leads, by the press's rule
    assert_eq!(p.lead.unwrap().title.as_deref(), Some("Comet brightens"));
}

#[test]
fn url_only_feed_row_unchanged() {
    let net = Counting::new();
    let c = cfg();
    let mut cache = LiveCache::default();
    assert_eq!(refresh(&c, &mut cache, t0(), &net), 2);
    assert_eq!(live_urls(&c), [SCIENCE, OTHER]);
    let mut s = Setup::new();
    s.live = cache;
    let p = s.plan();
    let row = p.plan.iter().find(|r| r.name == "Science").unwrap();
    assert_eq!(row.detail, "Science Daily Brief");
    assert_eq!(row.budget, "10 stories");
}

// --- subscribed papers ---

#[test]
fn a_subscribed_paper_has_a_row_per_slug_fetched_like_a_feed() {
    let mut s = Setup::new();
    s.cfg = Config::parse(
        "sections = [\"weather\", \"subscribed\"]\n\n[[subscribed]]\nsite = \"gazette.example\"\nname = \"The Gazette\"\nsections = [\"news\", \"sports\"]\nmax_items = 5\n",
    )
    .unwrap();
    // max_items plus five spare, so a group after Local can refill
    let news =
        "https://www.gazette.example/search/?f=rss&t=article&c=news&l=10&s=start_time&sd=desc";
    assert!(live_urls(&s.cfg).contains(&news.to_owned()));
    // the same twice-an-hour limit as a feed's
    let net = Counting::new();
    let mut cache = LiveCache::default();
    assert_eq!(refresh(&s.cfg, &mut cache, t0(), &net), 2);
    assert_eq!(
        refresh(&s.cfg, &mut cache, t0() + Duration::minutes(10), &net),
        0
    );
    s.live.feeds.insert(
        news.into(),
        fetched(&[("Council votes", local(2026, 10, 22, 13, 0))]),
    );
    let p = s.plan();
    let rows: Vec<_> = p
        .plan
        .iter()
        .filter(|r| r.kind == SectionKind::Subscribed)
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].key, "subscribed:gazette.example:news");
    assert_eq!(rows[0].name, "The Gazette · News");
    assert_eq!(rows[0].detail, "gazette.example · news");
    assert_eq!(rows[0].items, Some(5));
    let r = rows[0].subscribed.as_ref().unwrap();
    assert_eq!(
        (r.site.as_str(), r.slug.as_str()),
        ("gazette.example", "news")
    );
    // the fetched headline leads (nothing local), and the other slug is a dashed slot
    assert_eq!(
        p.lead.clone().unwrap().title.as_deref(),
        Some("Council votes")
    );
    assert!(labels(&p).contains(&"The Gazette · Sports · 5 slots".to_owned()));
    let json = serde_json::to_string(&p.plan[0]).unwrap();
    assert!(!json.contains("subscribed"), "{json}");
}

#[test]
fn local_after_a_group_drops_the_groups_story_and_refills_as_the_press_does() {
    let mut s = Setup::new();
    s.cfg = Config::parse(
        "sections = [\"subscribed\", \"local\"]\n\n[local]\nmax_items = 2\n\n[[subscribed]]\nsite = \"gazette.example\"\nsections = [\"news\"]\nmax_items = 1\n",
    )
    .unwrap();
    s.cfg.local.google_news = String::new();
    s.cfg.local.feeds = vec![LOCAL.into()];
    let news =
        "https://www.gazette.example/search/?f=rss&t=article&c=news&l=6&s=start_time&sd=desc";
    s.live.feeds.insert(
        news.into(),
        fetched(&[("Water tower vote", local(2026, 10, 22, 14, 0))]),
    );
    s.live.feeds.insert(
        LOCAL.into(),
        fetched(&[
            ("Water tower vote", local(2026, 10, 22, 13, 0)),
            ("Library reopens", local(2026, 10, 22, 12, 0)),
            ("Fair opens", local(2026, 10, 22, 11, 0)),
        ]),
    );
    let p = s.plan();
    // the group prints the shared story first; Local drops it and refills to its two stories,
    // the count the press prints
    let lead = p.lead.clone().unwrap();
    assert_eq!(lead.key, "local");
    assert_eq!(lead.kicker, "LOCAL · 2 NEW SINCE 05:30");
    assert_eq!(lead.title.as_deref(), Some("Library reopens"));
    assert_eq!(
        labels(&p),
        [
            "GAZETTE.EXAMPLE · NEWS · 1 NEW SINCE 05:30 | Water tower vote",
            "LOCAL · 2 NEW SINCE 05:30 | Fair opens"
        ]
    );
}

#[test]
fn subscribed_is_off_when_no_group_exists() {
    let p = Setup::new().plan();
    assert!(p.plan.iter().all(|r| r.kind != SectionKind::Subscribed));
    assert!(p.off.iter().all(|r| r.kind != SectionKind::Subscribed));
}

// --- Local keeps only stories about the place (#358) ---

/// A Google News search for Linden Falls: the newest story is national and names the town only
/// deep in its teaser; the other two name it in the title and in the first sentence.
fn local_search_net(url: &str) -> Result<Vec<u8>, String> {
    if url.starts_with("https://news.google.com/") {
        Ok(include_bytes!("../fixtures/googlenews-local.xml").to_vec())
    } else {
        Err(format!("offline: {url}"))
    }
}

#[test]
fn the_preview_and_the_press_leave_out_the_same_national_story() {
    use deckle_digest::config::PlaceNews;
    let mut s = Setup::new();
    s.cfg.feeds.clear();
    s.cfg.full_text = false;
    s.cfg.local.google_news = "Linden Falls NC".into();
    s.cfg.local.places = vec![PlaceNews {
        name: "Linden Falls, NC".into(),
        google_news: "\"Linden Falls\" NC".into(),
        feeds: Vec::new(),
        max_items: None,
        hl: None,
        gl: None,
        ceid: None,
    }];
    let at = now().with_timezone(&Utc);
    refresh(&s.cfg, &mut s.live, at, &local_search_net);
    let p = s.plan();

    let press = deckle_digest::sources::feeds::local_section(
        &s.cfg,
        at,
        &local_search_net,
        &std::collections::HashSet::new(),
    );
    let printed: Vec<&str> = press.articles.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(
        printed,
        [
            "Linden Falls council votes on the bridge",
            "River bridge reopens after repairs"
        ]
    );
    let place = deckle_digest::sources::feeds::place_section(
        &s.cfg.local.places[0],
        &s.cfg,
        at,
        &local_search_net,
    );
    let place_printed: Vec<&str> = place.articles.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(place_printed, printed);

    // the preview's cached headlines are the press's stories, the farm bill left out of both
    for (q, url) in [
        ("Linden Falls NC", live_urls(&s.cfg)[0].clone()),
        ("\"Linden Falls\" NC", live_urls(&s.cfg)[1].clone()),
    ] {
        assert!(url.contains("news.google.com"), "{q}: {url}");
        let cached: Vec<&str> = s.live.feeds[&url]
            .items
            .iter()
            .map(|i| i.title.as_str())
            .collect();
        assert_eq!(cached, printed, "{q}");
    }
    // and Local leads the preview with the story the press leads with, counting the same stories
    let lead = p.lead.clone().unwrap();
    assert_eq!(lead.key, "local");
    assert_eq!(lead.title.as_deref(), Some(printed[0]));
    assert_eq!(
        lead.kicker,
        format!("LOCAL · {} NEW SINCE 05:30", printed.len())
    );
    assert!(
        labels(&p).iter().all(|l| !l.contains("farm bill")),
        "{:?}",
        labels(&p)
    );
}

#[test]
fn edition_choices_reach_the_epub_and_expire() {
    use deckle_digest::next::edits::{self, Change};
    let root = tempfile::tempdir().unwrap();
    let mut setup = Setup::new();
    setup.cfg.sections = vec![SectionKind::Feeds];
    setup.cfg.full_text = false;
    setup.cfg.press_path = Some(root.path().join("press.json"));
    setup.cfg.reading.queue_path = Some(root.path().join("reading.jsonl"));
    let net = Counting::new();
    refresh(&setup.cfg, &mut setup.live, t0(), &net);
    let mut draft = setup.plan();
    let date = draft.date;
    let chosen = draft.inside[0].story.clone().unwrap();
    let first = draft.lead.as_ref().unwrap().story.clone().unwrap();
    let initial_pages = draft.pages;
    let apply = |draft: &mut NextPaper, change| {
        edits::update(&setup.cfg, now().date_naive(), draft, change).unwrap();
        *draft = deckle_digest::next::plan::plan_with(
            &Inputs {
                cfg: &setup.cfg,
                now: now(),
                at: Some((5, 30)),
                stopped: None,
                queue: &[],
                live: &setup.live,
                history: &setup.history,
                shares: &setup.shares,
                week: vec![],
            },
            edits::load(&setup.cfg, date),
        );
    };
    apply(&mut draft, Change::Lead(chosen.clone()));
    assert_eq!(draft.lead.as_ref().unwrap().story.as_ref(), Some(&chosen));
    let build = || {
        let (report, g) = deckle_digest::build_gathered(
            &setup.cfg,
            date,
            t0(),
            root.path(),
            &net,
            &Default::default(),
        )
        .unwrap();
        let front = deckle_core::epub::EpubReader::open(&report.epub)
            .unwrap()
            .read_string("OEBPS/front.xhtml")
            .unwrap();
        let (s, a) = deckle_digest::front::front_plan(&g).lead.unwrap();
        assert!(front.contains(&format!(r#"class="lead" id="t{s}-{a}""#)));
        g
    };
    let g = build();
    assert_eq!(deckle_digest::front::front_plan(&g).lead, Some((0, 2)));
    apply(&mut draft, Change::Limit(Some(1)));
    assert!(draft.pages < initial_pages);
    let g = build();
    assert_eq!(g.edition.sections[0].articles.len(), 1);
    assert_eq!(g.edition.sections[0].articles[0].title, chosen.title);
    apply(&mut draft, Change::Omit(chosen.clone()));
    assert_eq!(draft.lead.as_ref().unwrap().story.as_ref(), Some(&first));
    assert_eq!(build().edition.sections[0].articles[0].title, first.title);
    assert_eq!(
        edits::load(&setup.cfg, date.succ_opt().unwrap()).unwrap(),
        Default::default()
    );
    apply(&mut draft, Change::Restore(chosen));
    assert!(draft.edits.omitted.is_empty());
    apply(&mut draft, Change::Reset);
    assert_eq!(draft, setup.plan());
    let file = root.path().join("edition-edits.json");
    std::fs::write(&file, "{").unwrap();
    assert!(edits::update(&setup.cfg, date, &draft, Change::Reset).is_err());
    assert_eq!(std::fs::read_to_string(file).unwrap(), "{");
}

#[test]
fn excluded_saved_story_stays_queued_and_is_not_fetched() {
    use deckle_digest::next::edits::{self, Change};
    let root = tempfile::tempdir().unwrap();
    let mut s = Setup::new();
    s.cfg.sections = vec![SectionKind::Reading];
    s.cfg.press_path = Some(root.path().join("press.json"));
    let file = root.path().join("reading.jsonl");
    s.cfg.reading.queue_path = Some(file.clone());
    s.queue = two_saved().into_iter().take(1).collect();
    let bytes = serde_json::to_vec(&s.queue[0]).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    let draft = s.plan();
    let item = draft.lead.as_ref().unwrap().story.clone().unwrap();
    edits::update(&s.cfg, draft.date, &draft, Change::Omit(item)).unwrap();
    let g = deckle_digest::gather(&s.cfg, draft.date, t0(), &Counting::new());
    assert!(g.reading.is_none() && g.reading_outcomes.is_empty());
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}

#[test]
fn a_weekly_edition_skips_to_the_next_scheduled_date() {
    let mut s = Setup::new();
    s.cfg.schedule.days = vec![deckle_digest::config::Day::Sun];
    assert_eq!(s.plan().date.to_string(), "2026-10-25");
    s.stopped = Some(s.plan().date);
    assert_eq!(s.plan().date.to_string(), "2026-11-01");
}

#[test]
fn live_proof_reflows_the_same_snapshot_without_refetching() {
    use deckle_digest::{
        GatherOptions, gather_with,
        next::edits::{Edits, Story},
        render::proof::render,
    };
    let root = tempfile::tempdir().unwrap();
    let mut setup = Setup::new();
    setup.cfg.sections = vec![SectionKind::Feeds];
    setup.cfg.full_text = false;
    setup.cfg.press_path = Some(root.path().join("press.json"));
    setup.cfg.reading.queue_path = Some(root.path().join("reading.jsonl"));
    let net = Counting::new();
    let date = setup.plan().date;
    let raw = gather_with(
        &setup.cfg,
        date,
        t0(),
        &net,
        &GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    let calls = net.count();
    let base = render(7, &raw, &[], &Edits::default(), None);
    let chosen = base.stories["s1.xhtml#a3"].clone();
    let mut edits = Edits {
        lead: Some(chosen.clone()),
        limit: Some(1),
        ..Default::default()
    };
    let changed = render(7, &raw, &[], &edits, None);
    assert_eq!(changed.stories.len(), 1);
    assert_eq!(changed.stories["s1.xhtml#a1"], chosen);
    assert!(changed.xhtml.contains(&deckle_digest::esc(&chosen.title)));
    let section = render(7, &raw, &[], &edits, Some(&chosen.section));
    assert_eq!(section.file, "s1.xhtml");
    assert!(section.xhtml.contains("front.xhtml"));
    edits.omitted.push(chosen.clone());
    edits.lead = None;
    assert!(
        !render(7, &raw, &[], &edits, None)
            .stories
            .values()
            .any(|s| s == &chosen)
    );
    let reset = render(7, &raw, &[], &Edits::default(), None);
    assert_eq!(base.xhtml, reset.xhtml);
    assert_eq!(calls, net.count());
    let actual = deckle_digest::render::render(&raw, vec![]);
    assert_eq!(
        actual
            .iter()
            .find(|(p, _)| p.ends_with("front.xhtml"))
            .unwrap()
            .1,
        base.xhtml.as_bytes()
    );

    let mut saved = raw.clone();
    saved.reading = Some(0);
    saved.news.remove(0);
    let reading = &mut saved.edition.sections[0];
    reading.key = "reading".into();
    reading.articles.truncate(2);
    let mut omit = Edits::default();
    for (i, article) in reading.articles.iter_mut().enumerate() {
        article.extra.saved_id = Some(i.to_string());
        omit.omitted.push(Story {
            section: "reading".into(),
            id: i.to_string(),
            title: article.title.clone(),
        });
    }
    let gone = render(7, &saved, &[], &omit, Some("reading"));
    assert_eq!(gone.file, "front.xhtml");
    assert!(gone.chapters.iter().all(|c| c.key != "reading"));
    omit.omitted.pop();
    let restored = render(7, &saved, &[], &omit, Some("reading"));
    assert!(restored.xhtml.contains("1 article you saved"));
    assert_eq!(restored.stories["s1.xhtml#a1"].id, "1");
}

#[test]
fn layout_survives_lock_and_offline_delivery() {
    use deckle_digest::{
        GatherOptions, build_gathered, gather_with,
        next::{
            approval,
            edits::{self, Change, Edits},
            layout::{Crop, Design, Size},
        },
        render::proof::{compose, render},
    };
    let root = tempfile::tempdir().unwrap();
    let mut setup = Setup::new();
    setup.cfg.sections = vec![SectionKind::Feeds];
    setup.cfg.full_text = false;
    setup.cfg.press_path = Some(root.path().join("press.json"));
    setup.cfg.reading.queue_path = Some(root.path().join("reading.jsonl"));
    let net = Counting::new();
    let date = setup.plan().date;
    let mut raw = gather_with(
        &setup.cfg,
        date,
        t0(),
        &net,
        &GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    let calls = net.count();
    raw.edition.sections.push(deckle_digest::Section {
        key: "feeds:Metro".into(),
        title: "Metro".into(),
        articles: vec![deckle_digest::Article {
            title: "Another story".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    raw.news.push(1);
    let base = render(4, &raw, &[], &Edits::default(), None);
    let chosen = base.stories["s1.xhtml#a3"].clone();
    let mut edits = Edits {
        lead: Some(base.stories["s1.xhtml#a2"].clone()),
        ..Default::default()
    };
    edits.layout.order.push(chosen.clone());
    edits.layout.sections = vec!["feeds:Metro".into()];
    edits.layout.designs.push(Design {
        story: chosen.clone(),
        headline: Some("Rail & road <today>".into()),
        section: Some("feeds:Metro".into()),
        size: Size::Feature,
        photo: None,
        crop: Crop::Original,
    });
    let page = render(4, &raw, &[], &edits, None);
    assert_eq!(page.news[0], "feeds:Metro");
    assert_eq!(page.stories[&page.front[1]], chosen);
    assert_eq!(page.front[1], "s1.xhtml#a2");
    assert!(page.xhtml.contains("Rail &amp; road &lt;today&gt;"));
    assert!(page.xhtml.contains("class=\"feature\""));
    let g = compose(&raw, &[], &edits);
    approval::lock(&setup.cfg, &g).unwrap();
    assert!(setup.plan().locked);
    assert!(
        approval::load(&setup.cfg, date.succ_opt().unwrap())
            .unwrap()
            .is_none()
    );
    assert!(edits::update(&setup.cfg, date, &setup.plan(), Change::Reset).is_err());
    assert!(approval::lock(&setup.cfg, &raw).is_err());
    let build = || {
        build_gathered(
            &setup.cfg,
            date,
            t0(),
            root.path(),
            &net,
            &Default::default(),
        )
    };
    let (report, reopened) = build().unwrap();
    let front = deckle_core::epub::EpubReader::open(&report.epub)
        .unwrap()
        .read_string("OEBPS/front.xhtml")
        .unwrap();
    assert_eq!(page.xhtml, front);
    assert_eq!(
        render(5, &reopened, &[], &Edits::default(), None).xhtml,
        front
    );
    std::fs::write(
        root.path().join(format!("edition-{date}.json.gz")),
        b"damaged",
    )
    .unwrap();
    assert!(build().is_err());
    assert_eq!(calls, net.count());
    approval::unlock(&setup.cfg, date).unwrap();
    assert!(!setup.plan().locked);
}

#[test]
fn design_reaches_preview_epub_and_locked_reprints() {
    use deckle_digest::{
        design::*,
        next::{approval, edits::Edits},
        render::proof,
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.sections = vec![SectionKind::Feeds];
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("reading.jsonl"));
    cfg.full_text = false;
    let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let weekday = date.succ_opt().unwrap();
    assert_eq!(cfg.design_for(date), Design::default());
    cfg.design = Some(Design {
        columns: Columns::Three,
        ..Default::default()
    });
    assert_eq!(cfg.design_for(date), cfg.design_for(weekday));
    let review = Design {
        photo_width: Default::default(),
        face: Some("bodoni".into()),
        columns: Columns::One,
        density: Density::Airy,
        typography: Typeface::Mixed,
        rules: Rules::Fine,
        pictures: Pictures::None,
        opening: Opening::Dropcap,
        quotes: Quotes::Display,
        separator: Separator::Ornament,
    };
    cfg.sunday_design = Some(review.clone());
    let file = root.path().join("digest.toml");
    deckle_digest::config::save(&file, &cfg).unwrap();
    let loaded = Config::load(&file).unwrap();
    assert_eq!(loaded.design_for(date), review);
    assert_eq!(loaded.design_for(weekday).columns, Columns::Three);
    let mut raw = deckle_digest::gather_with(
        &cfg,
        date,
        t0(),
        &Counting::new(),
        &deckle_digest::GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    let story = &mut raw.edition.sections[0].articles[0];
    story.photos.push(vec![1, 2, 3]);
    story
        .body
        .push_str("<img src=\"__DECKLE_PHOTO_0__\" alt=\"\"/>");
    let page = proof::render(1, &raw, &[], &Edits::default(), None);
    let g = proof::compose(&raw, &[], &Edits::default());
    assert!(g.edition.sections[0].articles[0].photos.is_empty());
    assert!(
        !g.edition.sections[0].articles[0]
            .body
            .contains("__DECKLE_PHOTO")
    );
    assert_eq!(page.face.as_deref(), Some("bodoni"));
    assert!(page.css.contains("width: 100%"));
    assert!(page.xhtml.contains("<tr><td>"));
    assert!(!page.xhtml.contains("</td><td>"));
    approval::lock(&cfg, &g).unwrap();
    cfg.sunday_design = None;
    let frozen = approval::load(&cfg, date).unwrap().unwrap();
    assert_eq!(frozen.edition.design, review);
    let files = deckle_digest::render::render(&frozen, vec![]);
    let file = |name: &str| &files.iter().find(|(p, _)| p == name).unwrap().1;
    assert_eq!(file("OEBPS/title.ttf"), g.edition.masthead.bytes());
    assert!(String::from_utf8_lossy(file("OEBPS/content.opf")).contains("title.ttf"));
    assert_eq!(file("OEBPS/front.xhtml"), page.xhtml.as_bytes());
    assert_eq!(file("OEBPS/style.css"), page.css.as_bytes());
}

#[test]
fn editorial_review_survives_lock_and_offline_epub() {
    use deckle_digest::{
        next::{approval, edits::Edits},
        render::proof,
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.sections = vec![SectionKind::Feeds];
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("reading.jsonl"));
    cfg.full_text = false;
    cfg.desk.group = true;
    cfg.desk.following = vec!["library".into()];
    let file = root.path().join("digest.toml");
    deckle_digest::config::save(&file, &cfg).unwrap();
    assert_eq!(Config::load(&file).unwrap().desk, cfg.desk);
    let net = Counting::new();
    let date = t0().date_naive();
    let mut g = deckle_digest::gather_with(
        &cfg,
        date,
        t0(),
        &net,
        &deckle_digest::GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    let calls = net.count();
    let articles = &mut g.edition.sections[g.news[0]].articles;
    let story = |title: &str, path: &str| deckle_digest::Article {
        title: title.into(),
        body: format!("<p>{title}</p>"),
        url: Some(format!("https://example.org/{path}")),
        ..Default::default()
    };
    *articles = vec![
        story("Council opens Pinehurst library expansion", "local"),
        story("Library inauguration", "local?utm_source=wire"),
        story("Council approves Pinehurst library expansion", "arts"),
    ];
    proof::apply(&mut g, &[], &Edits::default(), &cfg.desk);
    let reviewed = proof::prepared(1, &g, None);
    assert_eq!(reviewed.desk.len(), 2);
    assert_eq!(reviewed.desk[0].coverage.as_ref().unwrap().reports.len(), 2);
    approval::lock(&cfg, &g).unwrap();
    cfg.desk = Default::default();
    let frozen = approval::load(&cfg, date).unwrap().unwrap();
    let locked = proof::prepared(2, &frozen, None);
    assert_eq!(locked.front, reviewed.front);
    assert_eq!(locked.desk[0].coverage.as_ref().unwrap().reports.len(), 2);
    let files = deckle_digest::render::render(&frozen, vec![]);
    assert!(
        files
            .iter()
            .any(|(_, data)| String::from_utf8_lossy(data).contains("Also published by"))
    );
    assert!(
        files
            .iter()
            .any(|(_, data)| String::from_utf8_lossy(data).contains("Related coverage"))
    );
    assert_eq!(net.count(), calls);
}

#[test]
fn editors_pen_keeps_drafts_private_and_locks_originals() {
    use deckle_digest::{
        next::{
            approval,
            edits::Edits,
            pen::{self, Change, Piece},
        },
        render::proof,
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("queue.jsonl"));
    cfg.full_text = false;
    cfg.sections = vec![SectionKind::Feeds];
    let date = t0().date_naive();
    let add = |revision, title: &str, letter, date| {
        pen::save(
            &cfg,
            Change {
                revision,
                delete: false,
                piece: Piece {
                    photos: vec![],
                    id: uuid::Uuid::nil(),
                    letter,
                    date,
                    title: title.into(),
                    byline: "By Kim".into(),
                    body: format!("**{title}** in print."),
                },
            },
        )
    };
    add(0, "Private draft", false, None).unwrap();
    assert!(add(0, "Stale", false, None).is_err());
    add(1, "Local report", false, Some(date)).unwrap();
    let book = add(2, "Dear readers", true, Some(date)).unwrap();
    assert!(add(3, "Duplicate", true, Some(date)).is_err());
    assert_eq!(book.issue(date).next().unwrap().title, "Dear readers");
    assert_eq!(book.issue(date.succ_opt().unwrap()).count(), 0);
    let mut other = cfg.clone();
    other.press_path = Some(root.path().join("other/press.json"));
    assert!(pen::load(&other).unwrap().pieces.is_empty());
    let mut g = deckle_digest::gather_with(
        &cfg,
        date,
        t0(),
        &Counting::new(),
        &deckle_digest::GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    proof::apply(
        &mut g,
        &[],
        &Edits {
            limit: Some(1),
            ..Default::default()
        },
        &cfg.desk,
    );
    approval::lock(&cfg, &g).unwrap();
    let frozen = approval::load(&cfg, date).unwrap().unwrap();
    let files = deckle_digest::render::render(&frozen, vec![]);
    let contains = |s: &str| {
        files
            .iter()
            .any(|(_, data)| String::from_utf8_lossy(data).contains(s))
    };
    assert!(contains("<strong>Dear readers</strong>"));
    assert!(contains("<strong>Local report</strong>"));
    assert!(!contains("Private draft"));
    let mut piece = book.pieces[1].clone();
    piece.date = None;
    assert!(
        pen::save(
            &cfg,
            Change {
                revision: 3,
                piece,
                delete: false
            }
        )
        .is_err()
    );
    assert!(add(3, "Late", false, Some(date)).is_err());
    let book = pen::save(
        &cfg,
        Change {
            revision: 3,
            piece: book.pieces[0].clone(),
            delete: true,
        },
    )
    .unwrap();
    assert_eq!(book.pieces.len(), 2);
}

#[test]
fn editors_pen_renders_text_without_active_content() {
    let html = deckle_digest::next::pen::markdown(
        "## Title\n\n**Yes** <script>alert(1)</script> ![alt](https://example.org) [words](javascript:alert(1))",
    );
    assert!(
        html.contains("<strong>Yes</strong>")
            && html.contains("&lt;script&gt;")
            && html.contains("alt words")
    );
    for forbidden in ["<script", "<img", "https:", "javascript:", "<a "] {
        assert!(!html.contains(forbidden));
    }
}

#[test]
fn photo_desk_preserves_illustrations_in_proofs_locks_and_exports() {
    use deckle_digest::{
        design::{Design, Pictures},
        next::{
            approval, pen,
            photo::{self, Photo, Shape, Width},
        },
        pdf::{self, Screen, press::Kind},
        render::proof,
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("queue.jsonl"));
    cfg.sections = vec![SectionKind::Feeds];
    cfg.full_text = false;
    cfg.photos = true;
    cfg.design = Some(Design {
        photo_width: Width::Column,
        ..Default::default()
    });
    let img = image::RgbImage::from_fn(640, 320, |x, _| {
        if x < 320 {
            image::Rgb([240u8, 0, 0])
        } else {
            image::Rgb([0, 0, 240])
        }
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    let photo = Photo {
        jpeg: photo::import(buf.get_ref()).unwrap(),
        alt: "A & B".into(),
        credit: "Kim".into(),
        caption: "<Harbour>".into(),
        shape: Shape::Square,
        width: None,
        x: 100,
        y: 50,
    };
    assert!(photo::validate(&vec![photo.clone(); 4]).is_err());
    assert!(
        photo::validate(&[Photo {
            x: 101,
            ..photo.clone()
        }])
        .is_err()
    );
    assert!(
        photo::validate(&[Photo {
            jpeg: "garbage".into(),
            ..photo.clone()
        }])
        .is_err()
    );
    let date = t0().date_naive();
    let piece = pen::Piece {
        id: uuid::Uuid::nil(),
        letter: false,
        title: "Morning boats".into(),
        body: "First paragraph.\n\nLast paragraph.".into(),
        byline: String::new(),
        date: Some(date),
        photos: vec![
            photo.clone(),
            Photo {
                alt: String::new(),
                credit: String::new(),
                width: Some(Width::Inset),
                ..photo
            },
        ],
    };
    let saved = pen::save(
        &cfg,
        pen::Change {
            piece,
            revision: 0,
            delete: false,
        },
    )
    .unwrap();
    let gather = |cfg: &Config| {
        deckle_digest::gather_with(cfg, date, t0(), &Counting::new(), &Default::default())
    };
    let raw = deckle_digest::gather_with(
        &cfg,
        date,
        t0(),
        &Counting::new(),
        &deckle_digest::GatherOptions {
            defer_edits: true,
            ..Default::default()
        },
    );
    for (width, expected) in [(Width::Column, "pen-column"), (Width::Full, "pen-full")] {
        let mut preview = raw.clone();
        preview.edition.design.photo_width = width;
        proof::apply(&mut preview, &[], &Default::default(), &cfg.desk);
        let picture = &preview.edition.sections[0].articles[0].body;
        assert!(picture.contains(expected) && picture.contains("pen-inset"));
    }
    let g = gather(&cfg);
    let story = &g.edition.sections[0].articles[0];
    let crop = image::load_from_memory(&story.photos[0]).unwrap().to_rgb8();
    assert_eq!(crop.dimensions(), (320, 320));
    assert!(crop.get_pixel(20, 20)[2] > 200);
    assert!(story.body.find("First paragraph").unwrap() < story.body.find("pen-inset").unwrap());
    let proof = proof::prepared(1, &g, Some(pen::ARTICLES));
    let front = deckle_digest::render::proof::prepared(1, &g, None);
    let html = format!("{}{}", front.xhtml, proof.xhtml);
    assert!(html.contains("A &amp; B") && html.contains("&lt;Harbour&gt; · Kim"));
    assert!(html.contains("pen-column") && html.contains("pen-inset"));
    assert_eq!(
        proof
            .images
            .keys()
            .chain(front.images.keys())
            .filter(|k| k.ends_with(".jpg"))
            .collect::<std::collections::HashSet<_>>()
            .len(),
        2
    );
    let (_, review) = pdf::review(&g, Screen::A5, Screen::A5.photos());
    for kind in [Kind::PhotoAlt, Kind::PhotoCredit, Kind::PhotoSmall] {
        assert!(
            review
                .checks
                .iter()
                .any(|c| c.kind == kind && c.piece == Some(saved.pieces[0].id.to_string()))
        );
    }
    cfg.design.as_mut().unwrap().pictures = Pictures::None;
    let hidden = gather(&cfg);
    let text = &hidden.edition.sections[0].articles[0];
    assert!(
        text.photos.is_empty() && !text.body.contains("Harbour") && !text.body.contains("PHOTO_")
    );
    approval::lock(&cfg, &g).unwrap();
    let frozen = approval::load(&cfg, date).unwrap().unwrap();
    let files = deckle_digest::render::render(&frozen, vec![]);
    assert!(files.iter().any(|(name, _)| name.ends_with("s1a1p1.jpg")));
    assert!(
        files
            .iter()
            .any(|(_, data)| String::from_utf8_lossy(data).contains("pen-column"))
    );
}

#[test]
fn sunday_magazine_is_private_until_included_and_locked_with_the_paper() {
    use deckle_digest::{
        next::{
            approval,
            magazine::{self, Action, Change, Cover, Entry, Layout},
            pen,
        },
        pdf::{self, Screen},
        render::proof,
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("queue.jsonl"));
    cfg.sections = vec![SectionKind::Feeds];
    cfg.full_text = false;
    cfg.photos = true;
    use deckle_digest::next::photo::{self, Photo, Shape, Width};
    let mut buf = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(144, 120)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    let photo = Photo {
        jpeg: photo::import(buf.get_ref()).unwrap(),
        alt: String::new(),
        credit: String::new(),
        caption: "Stream".into(),
        shape: Shape::Wide,
        width: Some(Width::Inset),
        x: 50,
        y: 50,
    };
    let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let save = |revision, action| {
        magazine::save(
            &cfg,
            Change {
                revision,
                date,
                action,
            },
        )
    };
    let gather =
        |day| deckle_digest::gather_with(&cfg, day, t0(), &Counting::new(), &Default::default());
    let include = || Action::Include { included: true };
    assert!(save(0, include()).is_err());
    assert!(
        magazine::save(
            &cfg,
            Change {
                revision: 0,
                date: date.succ_opt().unwrap(),
                action: Action::Include { included: false }
            }
        )
        .is_err()
    );
    let write = |layout, title: &str| Action::Write {
        entry: Entry {
            layout,
            column: "Outdoors".into(),
            piece: pen::Piece {
                id: uuid::Uuid::nil(),
                letter: false,
                date: None,
                photos: if layout == Layout::Column {
                    vec![photo.clone()]
                } else {
                    vec![]
                },
                title: title.into(),
                byline: "Rae".into(),
                body: "First paragraph.\n\nAnother.".into(),
            },
        },
    };
    save(0, write(Layout::Feature, "Mountains")).unwrap();
    assert!(save(0, include()).is_err());
    let book = save(1, write(Layout::Column, "Wild rivers")).unwrap();
    let id = book.magazines[0].stories[1].piece.id;
    save(2, Action::Move { id, up: true }).unwrap();
    save(
        3,
        Action::Cover {
            cover: Cover {
                name: "Weekend".into(),
                headline: String::new(),
                lines: "<script> & trails".into(),
            },
        },
    )
    .unwrap();
    let absent = |day| {
        !gather(day)
            .edition
            .sections
            .iter()
            .any(|s| s.key.starts_with("magazine:"))
    };
    assert!(absent(date));
    save(4, include()).unwrap();
    assert!(absent(date + chrono::Duration::days(7)));
    let g = gather(date);
    let sections = &g.edition.sections;
    let m = &sections[sections.len() - 3..];
    assert_eq!(m[0].articles[0].title, "Wild rivers");
    assert_eq!(m[1].title, "Outdoors");
    assert_eq!(m[2].articles[0].title, "Mountains");
    let cover = proof::prepared(1, &g, Some("magazine:cover"));
    assert!(
        cover.xhtml.contains("M1") && cover.xhtml.contains("&lt;script&gt; &amp; trails"),
        "{}",
        cover.xhtml
    );
    assert!(cover.xhtml.contains("pen-full"));
    let (pdf, review) = pdf::review(&g, Screen::A5, Screen::A5.photos());
    assert!(pdf.starts_with(b"%PDF"));
    assert!(review.pages.iter().any(|page| page.label == "M1"));
    let credits: Vec<_> = review
        .checks
        .iter()
        .filter(|c| c.kind == pdf::press::Kind::PhotoCredit)
        .collect();
    assert_eq!(credits.len(), 1);
    assert_eq!(credits[0].piece, Some(format!("magazine:{id}")));
    assert!(save(5, write(Layout::Essay, "Needs a photo")).is_err());
    approval::lock(&cfg, &g).unwrap();
    assert!(save(5, Action::Remove { id }).is_err());
}

#[test]
fn serial_freezes_the_calendar_and_prints_only_the_scheduled_part() {
    use deckle_digest::{
        config::Day,
        next::{approval, serial},
        pdf::{self, Screen},
    };
    let root = tempfile::tempdir().unwrap();
    let mut cfg = paper_cfg();
    cfg.press_path = Some(root.path().join("press.json"));
    cfg.reading.queue_path = Some(root.path().join("queue.jsonl"));
    cfg.sections = vec![SectionKind::Reading];
    cfg.schedule.days = vec![Day::Mon, Day::Fri];
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let monday = start.succ_opt().unwrap();
    let friday = monday + Duration::days(4);
    let path = root.path().join("story.epub");
    let make = |name: &str| {
        let body = format!(
            "<!DOCTYPE html><html><body><nav>Ignore</nav><h2>Preface</h2><p>Intro</p><h2>{name}</h2><p>Safe &lt;script&gt; <i>here</i>.</p><p>{}</p><h2>Landing</h2><p>Future words</p></body></html>",
            "wave ".repeat(200)
        );
        let files=vec![
            ("mimetype".into(),b"application/epub+zip".to_vec()),
            ("META-INF/container.xml".into(),br#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#.to_vec()),
            ("book.opf".into(),br#"<package version="3.0"><metadata><title>The Crossing</title></metadata><manifest><item id="c" href="story.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#.to_vec()),
            ("story.xhtml".into(),body.into_bytes())];
        deckle_digest::epub::write(&path, &files).unwrap();
    };
    make("Departure");
    let prepare = |minutes, selection| {
        serial::prepare(&cfg, &path, start, minutes, selection)
            .map(|v| serde_json::to_value(v).unwrap())
    };
    assert_eq!(
        prepare(1, None).unwrap()["parts"].as_array().unwrap().len(),
        4
    );
    let preview = prepare(0, None).unwrap();
    assert_eq!(preview["parts"][0]["date"], monday.to_string());
    assert_eq!(preview["parts"][1]["date"], friday.to_string());
    let select = |dates| {
        Some(serial::Selection {
            revision: 0,
            cards: false,
            recap: false,
            fingerprint: preview["fingerprint"].as_str().unwrap().into(),
            first: 1,
            dates,
            previous: true,
        })
    };
    assert!(prepare(0, select(vec![friday, monday])).is_err());
    make("Changed");
    assert!(prepare(0, select(vec![monday, friday])).is_err());
    make("Departure");
    prepare(0, select(vec![monday, friday])).unwrap();
    std::fs::remove_file(&path).unwrap();
    let gather =
        |day| deckle_digest::gather_with(&cfg, day, t0(), &Counting::new(), &Default::default());
    let g = gather(monday);
    assert!(g.news.is_empty());
    let article = &g.edition.sections.last().unwrap().articles[0];
    assert_eq!(article.title, "Departure");
    assert_eq!(
        gather(monday).edition.sections.last().unwrap().articles[0].body,
        article.body
    );
    assert!(
        !gather(start)
            .edition
            .sections
            .iter()
            .any(|s| s.key == "serial")
    );
    let files = deckle_digest::render::render(&g, vec![]);
    assert!(files.iter().any(|(name, bytes)| name.ends_with("style.css")
        && String::from_utf8_lossy(bytes).contains("deckle-cap:first-letter")));
    assert!(
        files
            .iter()
            .any(|(_, b)| String::from_utf8_lossy(b).contains("Safe &lt;script&gt; here."))
    );
    assert!(
        !files
            .iter()
            .any(|(_, b)| String::from_utf8_lossy(b).contains("Future words"))
    );
    let (pdf, review) = pdf::review(&g, Screen::A5, Screen::A5.photos());
    assert!(pdf.starts_with(b"%PDF"));
    assert!(review.pages.iter().any(|p| {
        p.section
            .as_deref()
            .is_some_and(|s| s.contains("Serial") || s == "serial")
    }));
    let last = gather(friday);
    let ending = &last.edition.sections.last().unwrap().articles[0].body;
    assert!(ending.contains("Previously") && ending.contains("The End"));
    approval::lock(&cfg, &g).unwrap();
    assert!(serial::stop(&cfg, 0).is_err());
    serial::stop(&cfg, 1).unwrap();
    assert!(
        !gather(friday)
            .edition
            .sections
            .iter()
            .any(|s| s.key == "serial")
    );
    assert!(
        approval::load(&cfg, monday)
            .unwrap()
            .unwrap()
            .edition
            .sections
            .iter()
            .any(|s| s.key == "serial")
    );
}
