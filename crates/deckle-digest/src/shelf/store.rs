// SPDX-License-Identifier: GPL-3.0-or-later
//! `shelf.json`: what each Kindle shared the last time it was plugged in (shelf design §4).

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Days, NaiveDate};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

/// Days a highlight is remembered as shown.
const SHOWN_DAYS: u64 = 90;
/// A snapshot older than this is not printed.
const FRESH_DAYS: u64 = 30;

/// A book on the Kindle and where the reader is in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookSnap {
    /// The path under `documents/`.
    pub file: String,
    pub title: String,
    pub authors: Vec<String>,
    pub asin: Option<String>,
    /// `lpr`: the last position read.
    pub last: Option<i64>,
    /// `fpr`: the furthest position reached.
    pub furthest: Option<i64>,
    /// When `last` was recorded, UTC.
    pub last_read: Option<String>,
    /// The book's end position, when known.
    pub end: Option<i64>,
    /// The Kindle's own fraction through the book.
    pub kindle_fraction: Option<f64>,
    pub words_read: Option<i64>,
    /// The Kindle's reading-pace samples, kept for a checked follow-up.
    pub wpm: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HighlightSnap {
    pub id: String,
    pub title: String,
    pub author: String,
    pub text: String,
    pub notes: Vec<String>,
    pub page: Option<String>,
    pub added: Option<NaiveDate>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WordSnap {
    pub word: String,
    pub stem: String,
    /// The sentence the Kindle saved with the lookup.
    pub usage: String,
    pub book: String,
    pub at: String,
    pub definition: Option<String>,
}

/// One Kindle, as it was when last plugged in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KindleSnapshot {
    pub name: String,
    /// When it was taken: `YYYY-MM-DD` first, then anything.
    pub seen: String,
    pub books: Vec<BookSnap>,
    /// `.yjf` left unread past the per-connection cap.
    pub skipped: usize,
    pub highlights_shared: bool,
    pub highlights: Vec<HighlightSnap>,
    pub words_shared: bool,
    pub words: Vec<WordSnap>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    /// One snapshot per Kindle, by sync id, each replaced whole.
    pub kindles: BTreeMap<String, KindleSnapshot>,
    /// Highlights already printed, by id, and when.
    pub shown: BTreeMap<String, NaiveDate>,
}

impl Shelf {
    /// The store at `path`; a missing file is an empty store. A file that does not parse or cannot
    /// be read is an error naming it (jloutsch/deckle#93): it holds every Kindle's snapshot and the
    /// shown-highlights history, so nothing may be saved over it.
    pub fn load(path: &Path) -> Result<Shelf, String> {
        Ok(deckle_core::state_file::read(path)?.unwrap_or_default())
    }

    /// Writes through a synced temp file and a rename, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        deckle_core::state_file::save_owner::<Shelf>(path, &json, false)
    }

    /// Loads the store at `path`, lets `change` change it, and saves it if it changed, all while
    /// holding the store's lock: a Kindle connection recording its snapshot and an edition
    /// marking highlights shown, in the app and a build at once, can't lose each other's change
    /// (jloutsch/deckle#93). A store that can't be locked or loaded is the outer error, before
    /// `change` runs; the save's own result comes back beside `change`'s.
    pub fn update<R>(
        path: &Path,
        change: impl FnOnce(&mut Shelf) -> R,
    ) -> Result<(R, Result<(), String>), String> {
        let _lock = lock(path)?;
        let mut shelf = Shelf::load(path)?;
        let before = shelf.clone();
        let out = change(&mut shelf);
        let saved = if shelf == before {
            Ok(())
        } else {
            shelf.save(path)
        };
        Ok((out, saved))
    }

    /// Removes the file, under the store's lock so an [`update`](Shelf::update) under way can't
    /// write it back; one that isn't there is fine.
    pub fn forget(path: &Path) -> Result<(), String> {
        let _lock = lock(path)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Replaces the snapshot of the Kindle `id`, and no other.
    pub fn put(&mut self, id: &str, snap: KindleSnapshot) {
        self.kindles.insert(id.to_owned(), snap);
    }

    /// Keeps the last [`SHOWN_DAYS`] days up to `today`.
    pub fn prune_shown(&mut self, today: NaiveDate) {
        let first = today - Days::new(SHOWN_DAYS - 1);
        self.shown.retain(|_, d| *d >= first);
    }

    /// The snapshots taken within [`FRESH_DAYS`] days of `today` (a day in the paper's time zone,
    /// the same one the kicker counts in), newest first.
    pub fn fresh(&self, today: NaiveDate, tz: Tz) -> Vec<(&str, &KindleSnapshot)> {
        let first = today - Days::new(FRESH_DAYS);
        let mut out: Vec<_> = self
            .kindles
            .iter()
            .filter(|(_, k)| seen_day(k, tz).is_some_and(|d| d >= first))
            .map(|(id, k)| (id.as_str(), k))
            .collect();
        out.sort_by(|a, b| b.1.seen.cmp(&a.1.seen));
        out
    }

    /// What the page calls each Kindle: its name, and when two share one, the name with the tail
    /// of its id (the USB serial) so the page can tell them apart.
    pub fn labels(&self) -> BTreeMap<String, String> {
        self.kindles
            .iter()
            .map(|(id, k)| {
                let twins = self.kindles.values().filter(|o| o.name == k.name).count();
                let label = if twins > 1 {
                    let tail = id.rsplit_once('#').map_or(id.as_str(), |(_, s)| s);
                    let skip = tail.chars().count().saturating_sub(4);
                    format!(
                        "{} ({})",
                        k.name,
                        tail.chars().skip(skip).collect::<String>()
                    )
                } else {
                    k.name.clone()
                };
                (id.clone(), label)
            })
            .collect()
    }
}

/// Waits for, then holds, `<store>.lock` beside the store: released when the file handle drops.
/// Reading needs no lock, since a save renames a whole file into place.
fn lock(path: &Path) -> Result<std::fs::File, String> {
    let lock = path.with_extension("json.lock");
    let io = |e: std::io::Error| format!("{}: {e}", lock.display());
    if let Some(dir) = lock.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .map_err(io)?;
    file.lock().map_err(io)?;
    Ok(file)
}

/// The day a snapshot was taken, in the paper's time zone.
pub fn seen_day(k: &KindleSnapshot, tz: Tz) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(&k.seen)
        .ok()
        .map(|t| t.with_timezone(&tz).date_naive())
        .or_else(|| seen_on(k))
}

/// The date a snapshot was taken.
pub fn seen_on(k: &KindleSnapshot) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(k.seen.get(..10)?, "%Y-%m-%d").ok()
}
