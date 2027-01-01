// SPDX-License-Identifier: GPL-3.0-or-later
//! Deckle Daily: a newspaper EPUB built from free, no-key sources
//! (docs/superpowers/specs/2026-10-20-daily-digest-design.md).
//!
//! `gather` turns a [`Config`] into an [`Edition`]; a failing source becomes an "unavailable
//! today" note in its section and never fails the edition. `build` writes the EPUB.

pub mod article;
pub mod bookmarklet;
pub mod bundle;
pub mod config;
pub mod cookbook;
pub mod cover;
pub mod daemon;
pub mod day;
pub mod design;
pub mod desk;
pub mod directors_cut;
pub mod editor;
pub mod epub;
pub mod export;
pub mod fetch;
pub mod front;
pub mod frost;
pub mod geocode;
pub mod horoscope;
pub mod inbox;
pub mod longread;
pub mod mail;
pub mod masthead;
pub mod moon;
pub mod newspaper;
pub mod next;
pub mod papers;
pub mod paths;
pub mod pdf;
pub mod press;
pub mod print;
pub mod publisher;
pub mod puzzle;
pub mod reading;
pub mod remarkable_login;
pub mod render;
pub mod returns;
pub mod schedule;
pub mod seasons;
pub mod secret;
pub mod session;
pub mod shallow;
pub mod shelf;
pub mod showers;
pub mod sources;
pub mod sun;
pub mod time_machine;
pub mod tz;
pub mod web_book;
pub mod workshop;

use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use serde::Serialize;

pub use chrono;
pub use chrono_tz;
pub use config::{Config, SectionKind};
pub use fetch::{Http, HttpTyped, Net, Origin};
pub use publisher::Access;
pub use session::SessionNet;
pub use url;
pub use zeroize;

/// The author stamped on every edition.
pub const AUTHOR: &str = "Deckle";

/// Editions land on the Kindle as `deckle-daily-YYYY-MM-DD.kfx`: sortable by name, so pruning
/// works over MTP too (which reports no dates). The Kindle shows the title from the metadata.
pub const EDITION_PREFIX: &str = "deckle-daily-";

pub fn edition_filename(date: NaiveDate) -> String {
    format!("{EDITION_PREFIX}{date}.kfx")
}

/// The paper's edition prefix: `deckle-daily-` for the main paper, `deckle-daily-<slug>-` for
/// another (many papers §4).
pub fn edition_prefix(cfg: &Config) -> String {
    match &cfg.paper {
        None => EDITION_PREFIX.to_owned(),
        Some(p) => format!("{EDITION_PREFIX}{}-", p.slug),
    }
}

/// `<prefix>YYYY-MM-DD`: the paper's edition on `date`, for every file it's written as.
pub fn edition_stem(cfg: &Config, date: NaiveDate) -> String {
    format!("{}{date}", edition_prefix(cfg))
}

/// `<stem>.kfx`: the edition on the Kindle.
pub fn edition_file(cfg: &Config, date: NaiveDate) -> String {
    format!("{}.kfx", edition_stem(cfg, date))
}

/// `<prefix>YYYY-MM-DD.kfx` or `.epub`, exactly: one paper's edition, never another paper's
/// (`deckle-daily-kid-courier-…` for prefix `deckle-daily-`) or a test file.
pub fn is_edition_name(name: &str, prefix: &str) -> bool {
    deckle_core::deliver::is_dated(name, prefix)
        && (name.ends_with(".kfx") || name.ends_with(".epub"))
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Article {
    pub title: String,
    /// Small line under the headline: source, time, drawing date.
    pub meta: Option<String>,
    /// XHTML fragment, already escaped.
    pub body: String,
    /// A plain-text opening paragraph for the cover's lead story.
    pub teaser: Option<String>,
    /// E-ink JPEGs; the body refers to photo `n` as [`sources::feeds::photo_token`]`(n)`.
    pub photos: Vec<Vec<u8>>,
    /// The story's own page, when it has one (edition bundle design §9). The EPUB doesn't
    /// link out; a native reader may.
    pub url: Option<String>,
    /// Who published it: the feed's source, else the page's host.
    pub outlet: Option<String>,
    /// What only a native reader uses: photo masters and captions, the byline, when it was
    /// published (Books and Kindle design §9).
    pub extra: Extra,
}

/// The parts of a story the edition bundle carries and the EPUB doesn't.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Extra {
    #[serde(default)]
    pub coverage: Option<Box<desk::Coverage>>,
    pub source: Option<next::edits::Story>,
    pub rank: Option<usize>,
    pub size: next::layout::Size,
    /// Local editorial metadata. It never goes into an exported bundle.
    pub saved_id: Option<String>,
    pub chosen_lead: bool,
    /// A dated news headline from the archive, separate from the outlet and byline.
    pub earlier: Option<Box<str>>,
    /// One per photo, in [`Article::photos`] order (or empty: none known).
    pub photos: Vec<PhotoExtra>,
    pub byline: Option<String>,
    /// RFC 3339.
    pub published: Option<String>,
    /// How the page was fetched: open, through a subscription, or walled.
    pub access: publisher::Access,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct PhotoExtra {
    /// The photo in color at up to 2400 px, when a bundle wanted it.
    pub master: Option<Vec<u8>>,
    pub caption: Option<String>,
    pub credit: Option<String>,
    pub alt: Option<String>,
}

impl Article {
    /// Removes the photos `drop(n, jpeg, is_lead)` picks: their `<img>`, any figure left empty,
    /// and renumbers the tokens of the photos after them.
    fn drop_photos_where(&mut self, drop: impl Fn(usize, &[u8], bool) -> bool) {
        use sources::feeds::photo_token;
        let mut n = 0;
        while n < self.photos.len() {
            let lead = self.body.contains(&format!(
                "<div class=\"figure lead\"><img src=\"{}\"",
                photo_token(n)
            ));
            if !drop(n, &self.photos[n], lead) {
                n += 1;
                continue;
            }
            self.photos.remove(n);
            if n < self.extra.photos.len() {
                self.extra.photos.remove(n);
            }
            let img = format!("<img src=\"{}\" alt=\"\"/>", photo_token(n));
            self.body = article::strip_empty_figures(&self.body.replace(&img, ""));
            for m in n + 1..=self.photos.len() {
                self.body = self.body.replace(&photo_token(m), &photo_token(m - 1));
            }
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Section {
    /// AI-written news brief; empty unless the optional editor succeeded.
    pub brief: Vec<String>,
    /// What the section is across editions: `config::section_key` (readership design §4).
    pub key: String,
    pub title: String,
    /// One line under the section heading.
    pub kicker: Option<String>,
    pub articles: Vec<Article>,
    /// Why the section is empty today, when a source failed.
    pub unavailable: Option<String>,
    /// The weather page's numbers, beside the XHTML they print (edition bundle design §6.5).
    pub weather: Option<sources::weather::WeatherData>,
    /// Today's puzzle and yesterday's, beside the XHTML they print (edition bundle §6.6).
    pub puzzle: Option<puzzle::PuzzleData>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Edition {
    #[serde(default)]
    pub design: design::Design,
    /// A layout for big type (many papers §6): the large-print stylesheet and the strip as a list.
    pub large_print: bool,
    pub paper: String,
    pub date: NaiveDate,
    pub place: String,
    /// "Clear · 74°/40°F · 0% rain", for the front page and the cover.
    pub weather_line: Option<String>,
    /// The face the paper's name is drawn in on the cover and the PDF.
    #[serde(skip)]
    pub masthead: masthead::Masthead,
    pub sections: Vec<Section>,
    /// Pictures pages show, `(href, PNG)` inside `OEBPS/`: the weather icons.
    pub assets: Vec<(String, Vec<u8>)>,
}

impl Gathered {
    /// The paper without its nudge pages (interests design §17): what every output but the
    /// Kindle's gets, since only the Kindle's reading data can carry a tap. Section indexes in
    /// `news` and `reading` are unchanged: nudges come after every other section.
    pub fn without_nudges(&self) -> Gathered {
        let mut g = self.clone();
        g.edition
            .sections
            .retain(|s| !sources::nudges::is_nudge(&s.key));
        g
    }

    /// The paper as the built-in Kindle converter takes it: the weather strip a line a day
    /// ([`sources::weather::strip_lines`]). Kindle Previewer, the other readers, the exports and
    /// email get the paper as gathered.
    pub fn for_built_in_converter(&self) -> Gathered {
        let mut g = self.clone();
        for s in &mut g.edition.sections {
            if let (Some(data), Some(first)) = (&s.weather, s.articles.first_mut())
                && let Some(body) = sources::weather::with_strip_lines(&first.body, data)
            {
                first.body = body;
            }
        }
        g
    }
}

impl Edition {
    /// `<paper> — Tuesday, October 20, 2026`
    pub fn full_title(&self) -> String {
        format!("{} — {}", self.paper, long_date(self.date))
    }

    /// The edition number: the day of the year.
    pub fn number(&self) -> u32 {
        self.date.ordinal()
    }

    /// Drops a site's template picture (a default author avatar, a logo) from the stories: a
    /// photo whose bytes show up in two or more articles. A story's lead photo stays, and so
    /// does a photo repeated only within one story.
    pub fn drop_template_photos(&mut self) {
        use std::collections::{HashMap, HashSet};
        let mut stories: HashMap<&[u8], HashSet<(usize, usize)>> = HashMap::new();
        for (i, s) in self.sections.iter().enumerate() {
            for (j, a) in s.articles.iter().enumerate() {
                if next::pen::original(a) {
                    continue;
                }
                for jpeg in &a.photos {
                    stories.entry(jpeg).or_default().insert((i, j));
                }
            }
        }
        let template: HashSet<Vec<u8>> = stories
            .into_iter()
            .filter(|(_, at)| at.len() > 1)
            .map(|(jpeg, _)| jpeg.to_vec())
            .collect();
        if template.is_empty() {
            return;
        }
        for a in self.sections.iter_mut().flat_map(|s| &mut s.articles) {
            if next::pen::original(a) {
                continue;
            }
            a.drop_photos_where(|_, jpeg, lead| !lead && template.contains(jpeg));
        }
    }

    /// Lead headlines: the first article of each news section, then the seconds, and so on.
    /// News sections are the ones whose articles are stories (local and feeds).
    pub fn headlines(&self, news: &[usize], max: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let depth = news
            .iter()
            .map(|&s| self.sections[s].articles.len())
            .max()
            .unwrap_or(0);
        for a in 0..depth {
            for &s in news {
                if a < self.sections[s].articles.len() && out.len() < max {
                    out.push((s, a));
                }
            }
        }
        out
    }
}

pub fn long_date(d: NaiveDate) -> String {
    d.format("%A, %B %-d, %Y").to_string()
}

#[derive(Clone, Debug, Serialize)]
pub struct SectionSummary {
    pub key: String,
    pub title: String,
    pub items: usize,
    pub unavailable: Option<String>,
    /// The stories' titles in order, for the readership layout (learning plan, Task 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BuildReport {
    pub epub: PathBuf,
    pub title: String,
    pub sections: Vec<SectionSummary>,
    /// Long-read EPUBs written beside the paper.
    pub long_reads: Vec<PathBuf>,
    /// The paper with its photos in color, in `color/` beside the paper, when an export wants
    /// it (other readers design §6.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_epub: Option<PathBuf>,
    /// The long reads in color, in the same order as `long_reads`, beside `color_epub`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub color_long_reads: Vec<PathBuf>,
    /// The PDF editions, one per screen and photos asked for (PDF edition design §7).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pdfs: Vec<PdfBuild>,
    /// The edition bundles, with and without the long reads, as asked for (edition bundle §4).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bundles: Vec<BundleBuild>,
    pub reading_outcomes: Vec<(String, reading::Outcome)>,
    pub notes: Vec<String>,
    /// The paper's edition prefix (`edition_prefix`): what exports name and prune by.
    pub prefix: String,
}

/// One edition bundle, `books` saying whether it carries the long reads.
#[derive(Clone, Debug, Serialize)]
pub struct BundleBuild {
    pub books: bool,
    pub path: PathBuf,
}

/// One PDF edition: the paper laid out for `screen`, its photos `photos`.
#[derive(Clone, Debug, Serialize)]
pub struct PdfBuild {
    pub screen: pdf::Screen,
    pub photos: config::Photos,
    pub path: PathBuf,
}

impl BuildReport {
    /// The edition bundle with (or without) the long reads, when the build made one.
    pub fn bundle(&self, books: bool) -> Option<&Path> {
        self.bundles
            .iter()
            .find(|b| b.books == books)
            .map(|b| b.path.as_path())
    }

    /// The PDF edition for `screen` and `photos`, when the build made one.
    pub fn pdf(&self, screen: pdf::Screen, photos: config::Photos) -> Option<&Path> {
        self.pdfs
            .iter()
            .find(|p| p.screen == screen && p.photos == photos)
            .map(|p| p.path.as_path())
    }
}

/// A gathered edition plus which of its sections carry news stories (for the headlines).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Gathered {
    pub edition: Edition,
    pub news: Vec<usize>,
    /// The Your Reading section's index, when it has articles.
    pub reading: Option<usize>,
    pub long_reads: Vec<sources::reading::LongRead>,
    /// What this edition did with each saved entry (committed by `digest run` only).
    pub reading_outcomes: Vec<(String, reading::Outcome)>,
    /// One-line notices for the person running the build.
    pub notes: Vec<String>,
    /// The editor's names for `GatherOptions::naming` (empty without the editor).
    pub names: Vec<Naming>,
}

/// What a caller knows that the config doesn't.
#[derive(Clone, Debug, Default)]
pub struct GatherOptions {
    /// Retain all candidates for the in-memory proof. Its edits are applied on each render.
    pub defer_edits: bool,
    pub history: Vec<newspaper::EarlierStory>,
    /// The Kindle's own progress fraction may print as "about N%" on From Your Shelf (set from
    /// `deckle_shelf::KINDLE_FRACTION_OK`, which this crate can't see).
    pub shelf_fraction_ok: bool,
    /// What Deckle noticed and hasn't named yet, for the editor (interests design §6). The
    /// caller keeps `interests.json`; this crate never sees it.
    pub naming: Vec<NamingCandidate>,
    /// What Deckle noticed, to print as tappable pages (interests design §7) when
    /// `[learning] nudges` is on; at most [`sources::nudges::MAX`] are printed.
    pub nudges: Vec<Nudge>,
}

/// A suggestion the paper may carry as a page of its own (interests design §7).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nudge {
    /// The candidate's key in `interests.json`; the section's key is `nudge:<key>`.
    pub key: String,
    pub name: String,
    pub why: String,
}

/// A subject the paper noticed, as the editor sees it: its key, the phrase as read, and up to
/// five headlines it came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamingCandidate {
    pub key: String,
    pub phrase: String,
    pub headlines: Vec<String>,
}

/// What the editor called a candidate: a clean name and a search that finds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Naming {
    pub key: String,
    pub name: String,
    pub query: String,
}

/// Fetches every configured source through `get`. Never fails: a source error becomes the
/// section's `unavailable` note.
pub fn gather(cfg: &Config, date: NaiveDate, now: DateTime<Utc>, net: &dyn Net) -> Gathered {
    gather_with(cfg, date, now, net, &GatherOptions::default())
}

/// [`gather`] with the options a caller supplies.
pub fn gather_with(
    cfg: &Config,
    date: NaiveDate,
    now: DateTime<Utc>,
    net: &dyn Net,
    opts: &GatherOptions,
) -> Gathered {
    // The editor follows the app's AI setting unless the paper's [llm] is its own. Read only
    // when it does: the key is in the keychain (#28), and an editor that's off needs none.
    let app = if cfg.llm.enabled && !cfg.llm.is_own() {
        editor::AppAi::read()
    } else {
        editor::AppAi::Unknown
    };
    let (llm, key) = cfg.llm.resolved(app);
    let key = zeroize::Zeroizing::new(key);
    let cfg = if llm == cfg.llm {
        std::borrow::Cow::Borrowed(cfg)
    } else {
        std::borrow::Cow::Owned(Config { llm, ..cfg.clone() })
    };
    gather_with_editor(
        &cfg,
        date,
        now,
        net,
        opts,
        &key,
        &mut deckle_xray::llm::http_post,
    )
}

/// The settings a paper prints with: large print keeps one photo a story (many papers §6).
fn print_config(cfg: &Config) -> std::borrow::Cow<'_, Config> {
    match cfg.large_print && cfg.max_photos > 1 {
        true => std::borrow::Cow::Owned(Config {
            max_photos: 1,
            ..cfg.clone()
        }),
        false => std::borrow::Cow::Borrowed(cfg),
    }
}

/// Deterministic/offline-test entry point: provider HTTP and credentials are injected.
#[allow(clippy::too_many_arguments)]
pub fn gather_with_editor(
    cfg: &Config,
    date: NaiveDate,
    now: DateTime<Utc>,
    net: &dyn Net,
    opts: &GatherOptions,
    key: &str,
    post: &mut deckle_xray::llm::Post<'_>,
) -> Gathered {
    let cfg = &*print_config(cfg);
    let mut edition = Edition {
        large_print: cfg.large_print,
        paper: cfg.title.clone(),
        date,
        place: cfg.place.clone(),
        weather_line: None,
        design: cfg.design_for(date),
        masthead: masthead::Masthead::default(),
        sections: Vec::new(),
        assets: Vec::new(),
    };
    let mut news = Vec::new();
    // Titles already printed by Local, places and earlier feed or subscribed sections (Your
    // Reading is neither).
    let mut printed = std::collections::HashSet::<String>::new();
    let mut g_reading = None;
    let mut long_reads = Vec::new();
    let mut reading_outcomes = Vec::new();
    let mut notes = Vec::new();
    let mut magazine = Vec::new();
    match next::pen::load(cfg) {
        Ok(book) => {
            magazine = book.supplement(date, cfg);
            edition.sections = book.sections(date, cfg);
            news.extend(0..edition.sections.len());
        }
        Err(error) => notes.push(format!("Editor’s Pen unavailable: {error}")),
    }
    let (masthead, why) = edition
        .design
        .font(&cfg.masthead)
        .resolve_or_fall_back(&cfg.title);
    edition.masthead = masthead;
    if let Some(why) = why {
        notes.push(format!("Masthead font: {why}."));
    }
    // Loaded when the paper has a puzzle; saved with today's headlines once all is gathered.
    let mut puzzles: Option<puzzle::store::Store> = None;
    let queue = reading::ReadingQueue::new(
        cfg.reading
            .queue_path
            .clone()
            .unwrap_or_else(reading::ReadingQueue::default_path),
    );
    // Saved articles are the main paper's (many papers §3): another paper never prints them.
    let edits = if opts.defer_edits {
        Default::default()
    } else {
        next::edits::load(cfg, date).unwrap_or_else(|e| {
            notes.push(format!("Could not read edition edits: {e}"));
            Default::default()
        })
    };
    let mut saved = match cfg.paper {
        None => queue.for_edition(date, cfg.reading.max_items),
        Some(_) => Vec::new(),
    };
    saved.retain(|e| !edits.omitted("reading", &e.id));
    let mut kinds = cfg.sections.clone();
    if !cfg.interests.is_empty() && !kinds.contains(&SectionKind::Interests) {
        notes.push(sources::interests::NOT_IN_SECTIONS.into());
    }
    if cfg.paper.is_some() && kinds.contains(&SectionKind::Reading) {
        kinds.retain(|k| *k != SectionKind::Reading);
        notes.push("Saved articles go to the main paper (digest.toml).".into());
    }
    if !saved.is_empty() && !kinds.contains(&SectionKind::Reading) {
        // Saving is an explicit ask: print it even if the config predates the section.
        kinds.insert(0, SectionKind::Reading);
        notes.push(
            "Your Reading added first: you have saved articles and \"reading\" isn't in \
             sections (add it to digest.toml to choose its place)"
                .into(),
        );
    }
    for kind in &kinds {
        let first_new = edition.sections.len();
        match kind {
            SectionKind::Reading => {
                if saved.is_empty() {
                    continue;
                }
                let (section, lrs, outcomes) = sources::reading::section(&saved, cfg, net, date);
                long_reads.extend(lrs);
                reading_outcomes.extend(outcomes);
                if !section.articles.is_empty() {
                    g_reading = Some(edition.sections.len());
                    edition.sections.push(section);
                }
            }
            SectionKind::Weather => {
                let (section, line, assets) =
                    sources::weather::section(cfg, date, tz::local_tz(), net);
                edition.weather_line = line;
                for (href, bytes) in assets {
                    if !edition.assets.iter().any(|(h, _)| *h == href) {
                        edition.assets.push((href, bytes));
                    }
                }
                edition.sections.push(section);
            }
            SectionKind::Local => {
                news.push(edition.sections.len());
                let local = sources::feeds::local_section(cfg, now, net, &printed);
                printed.extend(
                    local
                        .articles
                        .iter()
                        .map(|a| sources::feeds::title_key(&a.title)),
                );
                edition.sections.push(local);
                // then other places' local news, each its own section (#102)
                for p in &cfg.local.places {
                    news.push(edition.sections.len());
                    let place = sources::feeds::place_section(p, cfg, now, net);
                    printed.extend(
                        place
                            .articles
                            .iter()
                            .map(|a| sources::feeds::title_key(&a.title)),
                    );
                    edition.sections.push(place);
                }
            }
            SectionKind::Interests => {
                for interest in &cfg.interests {
                    match sources::interests::interest_section(
                        interest,
                        cfg,
                        now,
                        net,
                        &mut printed,
                    ) {
                        Some(section) => {
                            news.push(edition.sections.len());
                            edition.sections.push(section);
                        }
                        // a quiet day: the section is left out, not printed empty (design §4.6)
                        None => notes.push(sources::interests::quiet_note(&interest.name)),
                    }
                }
            }
            SectionKind::Feeds => {
                for feed in &cfg.feeds {
                    news.push(edition.sections.len());
                    edition.sections.push(sources::feeds::feed_section(
                        feed,
                        cfg,
                        now,
                        net,
                        &mut printed,
                    ));
                }
            }
            SectionKind::Lottery => edition.sections.push(sources::lottery::section(cfg, net)),
            SectionKind::Horoscope => edition.sections.push(horoscope::section(cfg, date)),
            SectionKind::Puzzle => {
                if puzzles.is_none() {
                    // A damaged puzzles.json drops the puzzle page, with a note; the edition
                    // still prints and nothing is saved over the file.
                    match puzzle::store::Store::load(&cfg.puzzle_store()) {
                        Err(e) => notes.push(format!("The puzzle left out: {e}")),
                        Ok(mut store) => {
                            // What the iPad found in yesterday's word search (returns 1.2),
                            // from every bundle export's returns, so yesterday's answers tick
                            // the words.
                            let yesterday = date - Days::new(1);
                            let mut found = Vec::new();
                            for e in cfg
                                .export
                                .iter()
                                .filter(|e| e.format == config::ExportFormat::Bundle)
                            {
                                let Ok(root) = inbox::saved_path("[[exports]] dir", &e.dir) else {
                                    continue;
                                };
                                found.extend(returns::read_dir(&root, yesterday));
                            }
                            store.mark_search(yesterday, &found);
                            puzzles = Some(store);
                        }
                    }
                }
                if let Some(store) = puzzles.as_mut() {
                    edition.sections.push(puzzle::section(
                        date,
                        cfg,
                        store,
                        puzzle::words::Words::embedded(),
                    ));
                }
            }
            SectionKind::Shelf => {
                let path = cfg.shelf_store();
                // A damaged shelf.json drops the section, with a note; the edition still prints.
                // Under the store's lock, so a Kindle connection recording meanwhile isn't lost.
                let updated = shelf::store::Shelf::update(&path, |store| {
                    let section =
                        shelf::section(store, cfg, date, tz::local_tz(), opts.shelf_fraction_ok);
                    let empty = store.kindles.is_empty();
                    store.prune_shown(date);
                    (section, empty)
                });
                match updated {
                    Err(e) => notes.push(format!("From Your Shelf left out: {e}")),
                    Ok(((section, empty), saved)) => {
                        match section {
                            Some(section) => edition.sections.push(section),
                            None if empty => notes.push(
                                "From Your Shelf left out: plug your Kindle in once to fill it"
                                    .into(),
                            ),
                            None => {}
                        }
                        if let Err(e) = saved {
                            notes.push(format!(
                                "From Your Shelf wasn't saved ({e}); a rebuild today prints the \
                                 same page"
                            ));
                        }
                    }
                }
            }
            SectionKind::Onthisday => edition.sections.push(sources::onthisday::section(
                date,
                cfg.onthisday.language.as_deref(),
                net,
            )),
            SectionKind::Subscribed => {
                let mut noted = std::collections::HashSet::new();
                for group in &cfg.subscribed {
                    if cfg.subscription(&group.site).is_none() && noted.insert(&group.site) {
                        notes.push(format!(
                            "No subscription for {} in digest.toml; stories print as a stranger \
                             sees them.",
                            group.site
                        ));
                    }
                }
                for (group, slug, display) in config::subscribed_sections(cfg) {
                    let max_items = group.max_items.unwrap_or(cfg.local.max_items);
                    let feed = config::FeedConfig {
                        name: display.into(),
                        url: publisher::subscribed_feed_url(cfg, group, slug),
                        full_text: Some(config::FullText::Yes),
                        max_items,
                        ..Default::default()
                    };
                    let opts = sources::feeds::FeedOptions {
                        kicker: Some(group.title()),
                        max_age_hours: group.max_age_hours.unwrap_or(cfg.local.max_age_hours),
                    };
                    news.push(edition.sections.len());
                    edition.sections.push(sources::feeds::feed_section_with(
                        &feed,
                        opts,
                        cfg,
                        now,
                        net,
                        &mut printed,
                    ));
                }
            }
        }
        // Each `[[feeds]]` entry is its own section, in file order; so is each place after Local
        // and each slug of a subscribed group.
        let subscribed: Vec<String> = match kind {
            SectionKind::Subscribed => config::subscribed_sections(cfg)
                .into_iter()
                .map(|(g, slug, _)| config::subscribed_key(&g.site, slug))
                .collect(),
            _ => Vec::new(),
        };
        for (i, s) in edition.sections[first_new..].iter_mut().enumerate() {
            // interest sections arrive keyed (a quiet one is skipped, so indexes don't line up)
            if !s.key.is_empty() {
                continue;
            }
            let name = match kind {
                SectionKind::Feeds => Some(cfg.feeds[i].name.as_str()),
                SectionKind::Local if i > 0 => Some(cfg.local.places[i - 1].name.as_str()),
                SectionKind::Subscribed => Some(subscribed[i].as_str()),
                _ => None,
            };
            s.key = config::section_key(*kind, name);
        }
    }
    if !opts.defer_edits {
        edits.apply(
            &mut edition,
            &mut news,
            &mut g_reading,
            &cfg.desk,
            &opts.history,
        );
    }
    // Only the paper of the day (or the next one, built late) is kept: a preview of another date
    // prints a puzzle but neither stores it nor prunes the real ones.
    let today = now.with_timezone(&tz::local_tz()).date_naive();
    if let Some(mut store) = puzzles.filter(|_| (date - today).num_days().abs() <= 1) {
        store.prune(today);
        // tomorrow's theme: today's headlines from the news and Your Reading
        let mut from = news.clone();
        from.extend(g_reading);
        let found = puzzle::theme::harvest(&edition, &from, puzzle::words::Words::embedded());
        if let Some(day) = store.days.get_mut(&date) {
            day.headlines = found;
        }
        let path = cfg.puzzle_store();
        if let Err(e) = store.save(&path) {
            notes.push(format!(
                "The puzzle wasn't saved ({}: {e}); a rebuild today makes it again",
                path.display()
            ));
        }
    }
    edition.drop_template_photos();
    let mut gathered = Gathered {
        edition,
        news,
        reading: g_reading,
        long_reads,
        reading_outcomes,
        notes,
        names: Vec::new(),
    };
    editor::edit(
        &mut gathered,
        &cfg.llm,
        key,
        post,
        &cfg.interests,
        &opts.naming,
    );
    newspaper::compose(&mut gathered.edition, &opts.history, &edits);
    edits.layout.reorder(&mut gathered);
    match next::serial::section(cfg, date) {
        Ok(section) => gathered.edition.sections.extend(section),
        Err(error) => gathered
            .notes
            .push(format!("The Serial unavailable: {error}")),
    }
    gathered.edition.sections.extend(magazine);
    if !opts.defer_edits {
        gathered.style_pictures();
    }
    // What Deckle noticed, as the last pages, each its own section so a tap can be told apart
    // (interests design §7, §15); never news, never in the editor's prompt.
    if cfg.learning.enabled && cfg.learning.nudges {
        let edition = &mut gathered.edition;
        for n in opts.nudges.iter().take(sources::nudges::MAX) {
            // the nudge page links to its confirmation page, the next file
            let ok_href = format!("s{}.xhtml", edition.sections.len() + 2);
            edition.sections.push(sources::nudges::section(n, &ok_href));
            edition.sections.push(sources::nudges::confirmation(n));
        }
    }
    gathered
}

/// Gathers and writes `<out_dir>/deckle-daily-<date>.epub`.
pub fn build(
    cfg: &Config,
    date: NaiveDate,
    now: DateTime<Utc>,
    out_dir: &Path,
    net: &dyn Net,
) -> Result<BuildReport, String> {
    build_with(cfg, date, now, out_dir, net, &GatherOptions::default())
}

/// [`build`] with the options a caller supplies.
pub fn build_with(
    cfg: &Config,
    date: NaiveDate,
    now: DateTime<Utc>,
    out_dir: &Path,
    net: &dyn Net,
    opts: &GatherOptions,
) -> Result<BuildReport, String> {
    build_gathered(cfg, date, now, out_dir, net, opts).map(|(report, _)| report)
}

/// [`build_with`], also handing back what was gathered (the Morgue keeps its text).
pub fn build_gathered(
    cfg: &Config,
    date: NaiveDate,
    now: DateTime<Utc>,
    out_dir: &Path,
    net: &dyn Net,
    opts: &GatherOptions,
) -> Result<(BuildReport, Gathered), String> {
    let gathered = match next::approval::load(cfg, date)? {
        Some(g) => {
            next::approval::record_puzzle(
                cfg,
                &g,
                now.with_timezone(&tz::local_tz()).date_naive(),
            )?;
            g
        }
        None => {
            // Never silently deliver an edition missing unreadable original copy.
            next::pen::load(cfg)?;
            gather_with(cfg, date, now, net, opts)
        }
    };
    let stem = edition_stem(cfg, date);
    let path = out_dir.join(format!("{stem}.epub"));
    // The Kindle's paper: gray for e-ink, in color once a color Kindle has been seen.
    write_edition_as(&gathered, &path, cfg.kindle_photos())?;
    let mut long_reads = Vec::new();
    for lr in &gathered.long_reads {
        let p = out_dir.join(format!("{}.epub", lr.file_stem));
        longread::write_long_read_as(lr, date, &p, cfg.kindle_photos())?;
        long_reads.push(p);
    }
    let mut r = report(&gathered.edition, path);
    r.prefix = edition_prefix(cfg);
    r.long_reads = long_reads;
    // Every other output gets the paper without its nudge pages (interests design §17).
    let plain = gathered.without_nudges();
    // The fetch kept the photos in color for an export; the paper above grayed them.
    if cfg.wants_color() {
        let dir = out_dir.join("color");
        let color = dir.join(format!("{stem}.epub"));
        write_edition_as(&plain, &color, config::Photos::Color)?;
        r.color_epub = Some(color);
        for lr in &gathered.long_reads {
            let p = dir.join(format!("{}.epub", lr.file_stem));
            longread::write_long_read_as(lr, date, &p, config::Photos::Color)?;
            r.color_long_reads.push(p);
        }
    }
    for (screen, photos) in cfg.pdfs_wanted() {
        let p = out_dir
            .join("pdf")
            .join(format!("{screen:?}-{photos:?}").to_lowercase())
            .join(format!("{stem}.pdf"));
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, pdf::render(&plain, screen, photos))
            .map_err(|e| format!("{}: {e}", p.display()))?;
        r.pdfs.push(PdfBuild {
            screen,
            photos,
            path: p,
        });
    }
    for books in cfg.bundles_wanted() {
        let dir = out_dir
            .join("bundle")
            .join(if books { "books" } else { "paper" });
        let path = bundle::write(&plain, &r, &dir, books, now)?;
        r.bundles.push(BundleBuild { books, path });
    }
    r.reading_outcomes = gathered.reading_outcomes.clone();
    r.notes = gathered.notes.clone();
    Ok((r, gathered))
}

/// Renders and writes one gathered edition as an EPUB.
pub fn write_edition(gathered: &Gathered, path: &Path) -> Result<(), String> {
    write_edition_as(gathered, path, config::Photos::Gray)
}

/// [`write_edition`] with the photos grayscale for e-ink, or as they were fetched.
pub fn write_edition_as(
    gathered: &Gathered,
    path: &Path,
    photos: config::Photos,
) -> Result<(), String> {
    let cover = cover::render(gathered).map_err(|e| format!("cover: {e}"))?;
    let files = render::render_as(gathered, cover, photos);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    epub::write(path, &files).map_err(|e| format!("{}: {e}", path.display()))
}

fn report(edition: &Edition, epub: PathBuf) -> BuildReport {
    BuildReport {
        epub,
        title: edition.full_title(),
        sections: edition
            .sections
            .iter()
            .map(|s| SectionSummary {
                key: s.key.clone(),
                title: s.title.clone(),
                items: s.articles.len(),
                unavailable: s.unavailable.clone(),
                titles: s.articles.iter().map(|a| a.title.clone()).collect(),
            })
            .collect(),
        long_reads: Vec::new(),
        color_epub: None,
        color_long_reads: Vec::new(),
        pdfs: Vec::new(),
        bundles: Vec::new(),
        reading_outcomes: Vec::new(),
        notes: Vec::new(),
        prefix: EDITION_PREFIX.to_owned(),
    }
}

/// XML-escapes text for element content and attribute values.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\t') => {}
            // Not characters in XML: a section file holding one isn't well-formed (#41).
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod print_config_tests {
    use super::{Config, print_config};

    #[test]
    fn large_print_keeps_one_photo_a_story() {
        let regular = Config::default();
        assert_eq!(print_config(&regular).max_photos, regular.max_photos);
        let large = Config {
            large_print: true,
            ..Config::default()
        };
        assert_eq!(print_config(&large).max_photos, 1);
        let none = Config {
            max_photos: 0,
            ..large
        };
        assert_eq!(print_config(&none).max_photos, 0);
    }
}
