// SPDX-License-Identifier: GPL-3.0-or-later
//! The outbox: books waiting for a Kindle. Built when no Kindle is connected, delivered by the
//! next `push` (or `watch`) over one connection, which also prunes old editions in that same
//! session.
//!
//! An entry can be meant for one Kindle: a `<entry>.for` file beside it holds that Kindle's id
//! ([`crate::sync::device_id`]), and a flush to any other Kindle leaves it queued (Kindle
//! profiles design §2). An entry without one is anyone's.
//!
//! An entry is a finished `<name>.kfx`, delivered as is (the paper), or a prepared book
//! `<name>.book/` converted up to the KPF (or the built-in converter's KFX) and finished at
//! push for the Kindle that takes it (device-aware build §4.2):
//!
//! ```text
//! <name>.book/
//!   book.kpf        Previewer's output, or
//!   book.kfx        the built-in converter's, not yet finished (preferred if both are there)
//!   prepared.json   the book's info and wishes, versioned
//!   fallback.kfx    the PDOC build, shipped if finishing fails (an AZW3 for fixed layout)
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::deliver::{
    Conn, DeliverError, DeliverOptions, Target, deliver_named_on, deliver_named_reporting,
    prune_named_on_except,
};
use crate::devices::DeviceProfile;
use crate::inspect::BookInfo;
use crate::pipeline::{BookKind, Prepared, RunOptions, Wishes, fallback_kfx, finish_with};
use crate::wordwise::WordWiseOptions;
use deckle_kfx::convert::CdeType;

/// A folder of `<name>.kfx` files and `<name>.book/` prepared books, delivered as `<name>.kfx`.
#[derive(Clone, Debug)]
pub struct Queue {
    pub dir: PathBuf,
}

/// Where a run of [`Queue::flush`] got to.
#[derive(Clone, Debug, Default, Serialize)]
pub struct FlushReport {
    /// Device paths written.
    pub delivered: Vec<PathBuf>,
    /// `(entry name, why)` for each entry that didn't go; it stays queued for the next push.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<(String, String)>,
    /// The device went away mid-push (its last `failed` entry says how): nothing more was sent
    /// and the rest stay queued.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Old editions removed from the device.
    pub pruned: Vec<String>,
    /// `<name>: <warning>` from finishing prepared books.
    pub warnings: Vec<String>,
    /// `My Clippings.txt` as read in the same session, when the plan asked for it and the
    /// Kindle has one.
    #[serde(skip)]
    pub clippings: Option<Vec<u8>>,
    /// Reading `My Clippings.txt` failed; what was delivered still was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clippings_error: Option<String>,
    /// Each edition's `.yjf`, read first in the session (`[sync] readership`).
    #[serde(skip)]
    pub positions: Vec<(String, crate::yjf::OnDevice)>,
    /// Why the `.yjf` read failed; the delivery stands.
    pub positions_error: Option<String>,
    /// On a Kobo or a PocketBook, where KOReader is in each book, read first in the session
    /// (`[sync] readership`; KOReader hub design §C).
    #[serde(skip)]
    pub koreader: Vec<crate::koreader::Position>,
    /// The books' positions and the vocabulary, read in the same session (`[sync] shelf`).
    #[serde(skip)]
    pub shelf: Option<crate::sync::ShelfRead>,
    /// A Kobo's books in progress, read in the same session (`[sync] shelf`).
    #[serde(skip)]
    pub kobo_books: Option<Vec<crate::kobo::Book>>,
    /// On a Kobo or a PocketBook, what it says of each book (calibre bridge design §5), read
    /// with the shelf.
    #[serde(skip)]
    pub reading: Vec<crate::reading::Record>,
    /// Why the shelf read failed; the delivery stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shelf_error: Option<String>,
    /// Entries left queued because they're meant for another Kindle: (queue name, its id).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<(String, String)>,
}

/// After a flush, editions named `<prefix>…` beyond the newest `keep` are removed.
#[derive(Clone, Debug, Default)]
pub struct Prune {
    pub prefix: String,
    pub keep: usize,
    /// File names left alone, and not counted toward `keep`: editions sent again from the
    /// Morgue, for a week after they arrive.
    pub exempt: Vec<String>,
}

/// How a flush finishes prepared books for the Kindle on the connection.
#[derive(Clone, Debug, Default)]
pub struct Finishing {
    /// The Kindle's profile from `devices.json`, when known: the owner's CDE override for it and
    /// whether spike 2 passed on it.
    pub profile: Option<DeviceProfile>,
    /// Where the Word Wise database is found (each book has its own level). A push never
    /// downloads it.
    pub word_wise: WordWiseOptions,
    /// This Kindle takes the paper as a PDF: of an edition queued both as `<stem>.kfx` and as
    /// `<stem>.pdf`, the PDF goes and the KFX is dropped (else the other way round).
    pub paper_pdf: bool,
}

/// `(entry number from 1, entries, queue name)`, called before each entry is delivered.
pub type Progress<'a> = dyn FnMut(usize, usize, &str) + 'a;

/// The `prepared.json` this build writes; an entry with another version ships its fallback.
pub const PREPARED_VERSION: u32 = 1;
const PREPARED_EXT: &str = "book";

#[derive(Serialize, Deserialize)]
struct PreparedFile {
    version: u32,
    #[serde(default)]
    input: PathBuf,
    #[serde(default)]
    info: BookInfo,
    #[serde(default)]
    wishes: Wishes,
}

fn is_prepared(entry: &Path) -> bool {
    entry.extension().is_some_and(|x| x == PREPARED_EXT) && entry.is_dir()
}

/// The device file name of an entry: `<name>.kfx` for both kinds.
fn queue_name(entry: &Path) -> String {
    let file = entry
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match file.strip_suffix(".book") {
        Some(stem) if is_prepared(entry) => format!("{stem}.kfx"),
        _ => file,
    }
}

/// Whether `replaces` (a prefix) supersedes queued `file`: it starts with the prefix and
/// doesn't go on with a letter. `deckle-daily-` replaces `deckle-daily-2026-10-24.kfx` but not
/// another paper's `deckle-daily-kid-courier-2026-10-24.kfx`, whose slug starts with a letter
/// (many papers §4).
fn replaced_by(file: &str, replaces: &str) -> bool {
    file.strip_prefix(replaces)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()))
}

/// `<entry>.for`: the id of the Kindle an entry is meant for.
fn owner_file(entry: &Path) -> PathBuf {
    let mut name = entry.as_os_str().to_owned();
    name.push(".for");
    PathBuf::from(name)
}

fn remove_entry(entry: &Path) -> std::io::Result<()> {
    if entry.is_dir() {
        std::fs::remove_dir_all(entry)?;
    } else {
        std::fs::remove_file(entry)?;
    }
    match std::fs::remove_file(owner_file(entry)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Copies the folder `from` to `to`, all the way down.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            std::fs::copy(e.path(), &dest)?;
        }
    }
    Ok(())
}

/// Removes a half-written `part` folder an earlier try left. One that can't be removed is an
/// error: what is left of it would go into the new entry (a stale `book.kfx` beside a new
/// `book.kpf`, which `load_prepared` prefers).
fn remove_leftover(part: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(part) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl Queue {
    /// `<cache dir>/outbox`.
    pub fn default_dir() -> PathBuf {
        crate::wordwise::default_cache_dir().join("outbox")
    }

    pub fn new(dir: PathBuf) -> Self {
        Queue { dir }
    }

    /// `<cache dir>/outbox-epub`: what waits for a reader that takes EPUB, a Kobo (other
    /// readers design §6). The Kindle's outbox never holds an EPUB.
    pub fn epub_dir() -> PathBuf {
        crate::wordwise::default_cache_dir().join("outbox-epub")
    }

    /// `<cache dir>/outbox-remarkable`: the paper's PDF (and long reads' EPUBs) waiting for a
    /// reMarkable (other readers design §9).
    pub fn remarkable_dir() -> PathBuf {
        crate::wordwise::default_cache_dir().join("outbox-remarkable")
    }

    /// Queued entries (`<name>.kfx` files, `<name>.book` folders and, in the EPUB outbox,
    /// `<name>.epub` files), oldest name first.
    pub fn pending(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|x| x == "kfx" || x == "epub" || x == "pdf")
                    || is_prepared(p)
            })
            .collect();
        files.sort();
        files
    }

    /// Drops queued entries whose name starts with `prefix` (an edition supersedes yesterday's
    /// undelivered one), and any entry of either kind already called `name`.
    fn make_room(
        &self,
        name: &str,
        replaces: Option<&str>,
        keep: &[String],
    ) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        for old in self.pending() {
            let file = old
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let superseded =
                replaces.is_some_and(|p| replaced_by(&file, p)) && !keep.contains(&file);
            if superseded || queue_name(&old) == name {
                remove_entry(&old)?;
            }
        }
        Ok(())
    }

    /// Copies `kfx` into the queue as `name`, first dropping queued entries that `replaces`.
    pub fn add(&self, kfx: &Path, name: &str, replaces: Option<&str>) -> std::io::Result<PathBuf> {
        self.add_keeping(kfx, name, replaces, &[])
    }

    /// [`Queue::add`], sparing the queued entries named in `keep` from `replaces`: an edition
    /// sent again from the Morgue must survive the morning's paper.
    pub fn add_keeping(
        &self,
        kfx: &Path,
        name: &str,
        replaces: Option<&str>,
        keep: &[String],
    ) -> std::io::Result<PathBuf> {
        self.make_room(name, replaces, keep)?;
        let dest = self.dir.join(name);
        std::fs::copy(kfx, &dest)?;
        Ok(dest)
    }

    /// [`Queue::add_keeping`], meant for the Kindle `owner` (its id) when given: a paper bound to
    /// one Kindle (many papers §4).
    pub fn add_keeping_for(
        &self,
        kfx: &Path,
        name: &str,
        replaces: Option<&str>,
        keep: &[String],
        owner: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        let Some(owner) = owner else {
            return self.add_keeping(kfx, name, replaces, keep);
        };
        self.make_room(name, replaces, keep)?;
        let dest = self.dir.join(name);
        std::fs::write(owner_file(&dest), owner)?;
        let part = self.dir.join(format!("{name}.part"));
        std::fs::copy(kfx, &part)?;
        std::fs::rename(&part, &dest)?;
        Ok(dest)
    }

    /// [`Queue::add`], meant for the Kindle `owner` (its id) when given. The owner is written
    /// first and the file copied aside and renamed, so a `watch` never hands it to another
    /// Kindle.
    pub fn add_for(
        &self,
        kfx: &Path,
        name: &str,
        replaces: Option<&str>,
        owner: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        let Some(owner) = owner else {
            return self.add(kfx, name, replaces);
        };
        self.make_room(name, replaces, &[])?;
        let dest = self.dir.join(name);
        std::fs::write(owner_file(&dest), owner)?;
        let part = self.dir.join(format!("{name}.part"));
        std::fs::copy(kfx, &part)?;
        std::fs::rename(&part, &dest)?;
        Ok(dest)
    }

    /// [`Queue::add_prepared`], meant for the Kindle `owner` (its id) when given.
    pub fn add_prepared_owned(
        &self,
        prepared: &Prepared,
        name: &str,
        replaces: Option<&str>,
        owner: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        let fallback = fallback_kfx(prepared)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.add_prepared_for(prepared, &fallback, name, replaces, owner)
    }

    /// Queues a prepared book to be delivered as `name` (`<stem>.kfx`), finished at push for
    /// the Kindle that takes it. Builds its fallback first: a book that can't even build that
    /// fails here (`InvalidData`), not at push.
    pub fn add_prepared(
        &self,
        prepared: &Prepared,
        name: &str,
        replaces: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        let fallback = fallback_kfx(prepared)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.add_prepared_with(prepared, &fallback, name, replaces)
    }

    /// [`Queue::add_prepared`] with its fallback already built ([`fallback_kfx`]).
    pub fn add_prepared_with(
        &self,
        prepared: &Prepared,
        fallback: &[u8],
        name: &str,
        replaces: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        self.add_prepared_for(prepared, fallback, name, replaces, None)
    }

    /// [`Queue::add_prepared_with`], meant for the Kindle `owner` (its id) when given. The owner
    /// is written before the entry appears, so a `watch` never hands it to another Kindle.
    pub fn add_prepared_for(
        &self,
        prepared: &Prepared,
        fallback: &[u8],
        name: &str,
        replaces: Option<&str>,
        owner: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        self.make_room(name, replaces, &[])?;
        let stem = name.strip_suffix(".kfx").unwrap_or(name);
        // Written aside and renamed, so a `watch` never sees half an entry.
        let part = self.dir.join(format!("{stem}.{PREPARED_EXT}.part"));
        remove_leftover(&part)?;
        std::fs::create_dir_all(&part)?;
        std::fs::copy(&prepared.book, part.join(book_file(prepared.kind)))?;
        std::fs::write(part.join("fallback.kfx"), fallback)?;
        let file = PreparedFile {
            version: PREPARED_VERSION,
            input: prepared.report.input.clone(),
            info: prepared.report.info.clone(),
            wishes: prepared.wishes.clone(),
        };
        std::fs::write(
            part.join("prepared.json"),
            serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?,
        )?;
        let dest = self.dir.join(format!("{stem}.{PREPARED_EXT}"));
        if let Some(owner) = owner {
            std::fs::write(owner_file(&dest), owner)?;
        }
        std::fs::rename(&part, &dest)?;
        Ok(dest)
    }

    /// Copies `entry`, queued in another [`Queue`] (a prepared `.book` folder or a finished
    /// `.kfx`), into this one under the same queue name, meant for the Kindle `owner` (its id):
    /// one prepared book fanned out to each Kindle that gets it. An entry of that name is
    /// dropped first. As in [`Queue::add_for`], the owner is written first and the copy made
    /// aside and renamed, so a `watch` never hands it to another Kindle or sees half of it.
    pub fn adopt_for(&self, entry: &Path, owner: &str) -> std::io::Result<PathBuf> {
        let file = entry.file_name().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "an entry has a name")
        })?;
        let dest = self.dir.join(file);
        if dest == entry {
            // Making room would delete the very entry to copy.
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an entry is adopted from another queue",
            ));
        }
        self.make_room(&queue_name(entry), None, &[])?;
        std::fs::write(owner_file(&dest), owner)?;
        let mut part = file.to_owned();
        part.push(".part");
        let part = self.dir.join(part);
        if entry.is_dir() {
            remove_leftover(&part)?;
            copy_dir(entry, &part)?;
        } else {
            std::fs::copy(entry, &part)?;
        }
        std::fs::rename(&part, &dest)?;
        Ok(dest)
    }

    /// The id of the Kindle `entry` is meant for; `None` when it's anyone's.
    pub fn owner(entry: &Path) -> Option<String> {
        std::fs::read_to_string(owner_file(entry))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// Queued entries meant for another Kindle than `kindle` (an id): (queue name, owner id).
    pub fn waiting_for_others(&self, kindle: Option<&str>) -> Vec<(String, String)> {
        self.pending()
            .iter()
            .filter_map(|e| {
                let owner = Self::owner(e)?;
                (!kindle.is_some_and(|k| crate::sync::same_kindle(&owner, k)))
                    .then(|| (queue_name(e), owner))
            })
            .collect()
    }

    /// Delivers every queued entry to `target` over one connection, then prunes, then removes
    /// the delivered entries from the queue. An entry stays queued if its delivery fails.
    pub fn flush(
        &self,
        target: &Target,
        prune: Option<&Prune>,
    ) -> Result<FlushReport, DeliverError> {
        self.flush_on(&mut Conn::new(target), prune)
    }

    /// [`Queue::flush`] over the caller's connection.
    pub fn flush_on(
        &self,
        conn: &mut Conn<'_>,
        prune: Option<&Prune>,
    ) -> Result<FlushReport, DeliverError> {
        self.flush_with(conn, prune, &[], &Finishing::default(), &mut |_, _, _| {})
    }

    /// [`Queue::flush_on`], finishing prepared books with `finishing` and calling `progress`
    /// before each entry. `papers` (with `prune`) names the papers whose dated editions may be
    /// queued twice, as a Kindle book and as a PDF.
    ///
    /// An entry that fails is in `failed` and stays queued; the others still go. Only the device
    /// going away ([`DeliverError::stops_push`]) stops the loop. What runs after it (dropping a
    /// twin, the prune) is a warning when it fails. `Err` only when nothing could start.
    pub fn flush_with(
        &self,
        conn: &mut Conn<'_>,
        prune: Option<&Prune>,
        papers: &[Prune],
        finishing: &Finishing,
        progress: &mut Progress<'_>,
    ) -> Result<FlushReport, DeliverError> {
        let mut report = FlushReport::default();
        let here = crate::sync::device_id(conn.target);
        let mut pending = Vec::new();
        for entry in self.pending() {
            match Self::owner(&entry) {
                Some(owner) if !crate::sync::same_kindle(&owner, &here) => {
                    report.waiting.push((queue_name(&entry), owner));
                }
                _ => pending.push(entry),
            }
        }
        // A paper's dated edition queued as both a Kindle book and a PDF goes as the one this
        // Kindle takes; the other (its twin) is dropped once its partner has gone.
        let prefixes: Vec<&str> = prune
            .into_iter()
            .chain(papers)
            .map(|p| p.prefix.as_str())
            .filter(|p| !p.is_empty())
            .collect();
        let names: Vec<String> = pending.iter().map(|e| queue_name(e)).collect();
        let partner_of = |entry: &Path| -> Option<String> {
            let name = queue_name(entry);
            if !prefixes.iter().any(|p| crate::deliver::is_dated(&name, p)) {
                return None;
            }
            let (stem, other) = match (name.strip_suffix(".kfx"), name.strip_suffix(".pdf")) {
                (Some(stem), _) if !is_prepared(entry) && finishing.paper_pdf => (stem, "pdf"),
                (_, Some(stem)) if !finishing.paper_pdf => (stem, "kfx"),
                _ => return None,
            };
            let partner = format!("{stem}.{other}");
            names.contains(&partner).then_some(partner)
        };
        let (twins, pending): (Vec<PathBuf>, Vec<PathBuf>) =
            pending.into_iter().partition(|e| partner_of(e).is_some());
        let mut sent: Vec<String> = Vec::new();
        let mut failed: Vec<PathBuf> = Vec::new();
        for (i, entry) in pending.iter().enumerate() {
            let name = queue_name(entry);
            progress(i + 1, pending.len(), &name);
            match self.deliver_entry(entry, &name, conn, finishing, &mut report) {
                Ok(()) => sent.push(name),
                Err(e) => {
                    report.failed.push((name, e.to_string()));
                    if e.stops_push() {
                        report.stopped = true;
                        break;
                    }
                    failed.push(entry.clone());
                }
            }
        }
        if report.stopped {
            // Nothing more can go: twins and partners all stay queued.
            return Ok(report);
        }
        // A twin goes in place of a partner that failed; the partner then leaves the outbox,
        // or a later push would send both forms.
        let mut stand_ins = Vec::new();
        for twin in &twins {
            let partner = partner_of(twin).expect("a twin has a partner");
            if sent.contains(&partner) {
                if let Err(e) = remove_entry(twin) {
                    report.warnings.push(format!(
                        "{}: not removed from the outbox: {e}",
                        queue_name(twin)
                    ));
                }
            } else if let Some(p) = failed.iter().find(|p| queue_name(p) == partner) {
                stand_ins.push((twin, p.clone()));
            }
        }
        let total = pending.len() + stand_ins.len();
        for (i, (twin, partner)) in stand_ins.into_iter().enumerate() {
            let name = queue_name(twin);
            let partner_name = queue_name(&partner);
            progress(pending.len() + i + 1, total, &name);
            if let Err(e) = self.deliver_entry(twin, &name, conn, finishing, &mut report) {
                report.failed.push((name, e.to_string()));
                if e.stops_push() {
                    report.stopped = true;
                    return Ok(report);
                }
                continue;
            }
            let why = match report.failed.iter().position(|(n, _)| *n == partner_name) {
                Some(at) => report.failed.remove(at).1,
                None => String::new(),
            };
            let removed = match remove_entry(&partner) {
                Ok(()) => "taken out of the outbox".to_owned(),
                Err(e) => format!("not taken out of the outbox ({e})"),
            };
            report.warnings.push(format!(
                "{partner_name}: not sent ({why}); {name} went in its place and it was {removed}"
            ));
        }
        if let Some(p) = prune {
            match prune_named_on_except(conn, &p.prefix, p.keep, &p.exempt) {
                Ok(pruned) => report.pruned = pruned,
                Err(e) => report
                    .warnings
                    .push(format!("old editions not removed: {e}")),
            }
        }
        Ok(report)
    }

    /// Delivers one entry and takes it out of the queue; warnings go into `report`.
    fn deliver_entry(
        &self,
        entry: &Path,
        name: &str,
        conn: &mut Conn<'_>,
        finishing: &Finishing,
        report: &mut FlushReport,
    ) -> Result<(), DeliverError> {
        let (path, warnings) = if is_prepared(entry) {
            deliver_prepared(entry, name, conn, finishing)?
        } else {
            let bytes = std::fs::read(entry).map_err(|source| DeliverError::Io {
                path: entry.to_path_buf(),
                source,
            })?;
            let d = deliver_named_reporting(&bytes, name, conn, &DeliverOptions::default())?;
            (d.path, d.warnings)
        };
        report
            .warnings
            .extend(warnings.into_iter().map(|w| format!("{name}: {w}")));
        report.delivered.push(path);
        if let Err(e) = remove_entry(entry) {
            report.warnings.push(format!(
                "{name}: delivered, but not removed from the outbox, so a later push sends it \
                 again: {e}"
            ));
        }
        Ok(())
    }
}

/// Reads a prepared entry back; `Err` names what's wrong with it.
fn load_prepared(entry: &Path, name: &str) -> Result<Prepared, String> {
    let json =
        std::fs::read(entry.join("prepared.json")).map_err(|e| format!("prepared.json: {e}"))?;
    let version = serde_json::from_slice::<serde_json::Value>(&json)
        .map_err(|e| format!("prepared.json: {e}"))?
        .get("version")
        .and_then(|v| v.as_u64());
    if version != Some(PREPARED_VERSION as u64) {
        return Err(format!(
            "prepared.json: unknown version {}",
            version
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(none)".into())
        ));
    }
    let file: PreparedFile =
        serde_json::from_slice(&json).map_err(|e| format!("prepared.json: {e}"))?;
    // The built-in converter's book when the entry has one: no build writes both.
    let built_in = entry.join(book_file(BookKind::Kfx));
    let kind = if built_in.is_file() {
        BookKind::Kfx
    } else {
        BookKind::Kpf
    };
    let mut prepared = Prepared::from_parts(
        file.input,
        file.info,
        entry.join(book_file(kind)),
        file.wishes,
        Some(name.to_owned()),
    );
    prepared.kind = kind;
    Ok(prepared)
}

/// The book's file in a prepared entry. An older build reads only `book.kpf`, so for an entry
/// with `book.kfx` it fails to finish and ships `fallback.kfx`.
fn book_file(kind: BookKind) -> &'static str {
    match kind {
        BookKind::Kpf => "book.kpf",
        BookKind::Kfx => "book.kfx",
    }
}

/// What a push finishes a book with: its wishes, the device's override when the book has
/// none, and only offline work: heuristic X-Ray, no Amazon match (device-aware build §3, §5).
fn push_options(wishes: &Wishes, finishing: &Finishing, target: &Target) -> RunOptions {
    let profile = finishing.profile.as_ref();
    let device_override = match profile.and_then(|p| p.cde_override.as_deref()) {
        Some("ebok") => Some(CdeType::Ebok),
        Some("pdoc") => Some(CdeType::Pdoc),
        _ => None,
    };
    RunOptions {
        kindle_converter: Default::default(),
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: wishes.cde_override.or(device_override),
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: profile.is_some_and(|p| p.verified_real_asin),
        asin: None,
        pages: wishes.pages,
        target: target.clone(),
        previewer: None,
        keep_work_dir: false,
        xray: wishes.xray,
        llm: None,
        wikipedia: false,
        word_wise: wishes.word_wise.map(|level| WordWiseOptions {
            level,
            ..finishing.word_wise.clone()
        }),
        replaces: Vec::new(),
        originals: None,
    }
}

/// Finishes a prepared entry for `conn`'s Kindle and delivers it as `name`; if finishing
/// fails, delivers its `fallback.kfx` under the same name instead. The warnings say which.
fn deliver_prepared(
    entry: &Path,
    name: &str,
    conn: &mut Conn<'_>,
    finishing: &Finishing,
) -> Result<(PathBuf, Vec<String>), DeliverError> {
    deliver_loaded(load_prepared(entry, name), entry, name, conn, finishing)
}

/// [`deliver_prepared`] with the entry already read back.
fn deliver_loaded(
    loaded: Result<Prepared, String>,
    entry: &Path,
    name: &str,
    conn: &mut Conn<'_>,
    finishing: &Finishing,
) -> Result<(PathBuf, Vec<String>), DeliverError> {
    let failed = match loaded {
        Ok(prepared) => {
            let opts = push_options(&prepared.wishes, finishing, conn.target);
            let r = finish_with(&prepared, conn, &opts, &mut |_| {}, &mut |_| {
                Err("a push doesn't download it; the next `deckle run` with Word Wise does".into())
            });
            match (r.error, r.delivered) {
                (None, Some(path)) => return Ok((path, r.warnings)),
                (e, _) => e.unwrap_or_else(|| "not delivered".into()),
            }
        }
        Err(e) => e,
    };
    let fallback = entry.join("fallback.kfx");
    let bytes = std::fs::read(&fallback).map_err(|source| DeliverError::Io {
        path: fallback.clone(),
        source,
    })?;
    // A fixed-layout book's fallback is an AZW3, not a KFX (fixed-layout spec §8).
    let name = if deckle_mobi::is_mobi(&bytes) {
        format!("{}.azw3", name.strip_suffix(".kfx").unwrap_or(name))
    } else {
        name.to_owned()
    };
    let path = deliver_named_on(&bytes, &name, conn, &DeliverOptions::default())?;
    Ok((
        path,
        vec![format!(
            "not finished for this Kindle ({failed}); sent as a personal document with its \
             cover, without X-Ray or Word Wise"
        )],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_keeping_spares_the_named_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p.kfx");
        std::fs::write(&src, b"KFX").unwrap();
        q.add(&src, "deckle-daily-2026-10-01.kfx", None).unwrap();
        q.add(&src, "deckle-daily-2026-10-19.kfx", None).unwrap();
        let spared = vec!["deckle-daily-2026-10-01.kfx".to_owned()];
        // Today's paper supersedes yesterday's undelivered one, but not an edition sent again.
        q.add_keeping(
            &src,
            "deckle-daily-2026-10-22.kfx",
            Some("deckle-daily-"),
            &spared,
        )
        .unwrap();
        let names: Vec<String> = q
            .pending()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["deckle-daily-2026-10-01.kfx", "deckle-daily-2026-10-22.kfx"]
        );
        // Without the list, the prefix takes every one of them, as before.
        q.add(&src, "deckle-daily-2026-10-23.kfx", Some("deckle-daily-"))
            .unwrap();
        assert_eq!(q.pending().len(), 1);
    }

    #[test]
    fn a_new_edition_replaces_the_undelivered_one_and_flush_prunes() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("book.kfx");
        std::fs::write(&src, b"KFX").unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        q.add(&src, "deckle-daily-2026-10-19.kfx", Some("deckle-daily-"))
            .unwrap();
        q.add(&src, "deckle-daily-2026-10-20.kfx", Some("deckle-daily-"))
            .unwrap();
        q.add(&src, "other.kfx", None).unwrap();
        let names: Vec<_> = q
            .pending()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["deckle-daily-2026-10-20.kfx", "other.kfx"]);

        let kindle = tmp.path().join("kindle");
        std::fs::create_dir_all(&kindle).unwrap();
        for old in ["deckle-daily-2026-10-17.kfx", "deckle-daily-2026-10-18.kfx"] {
            std::fs::write(kindle.join(old), b"KFX").unwrap();
        }
        let prune = Prune {
            prefix: "deckle-daily-".into(),
            keep: 2,
            ..Default::default()
        };
        let r = q
            .flush(&Target::Folder(kindle.clone()), Some(&prune))
            .unwrap();
        assert_eq!(r.delivered.len(), 2);
        assert_eq!(r.pruned, ["deckle-daily-2026-10-17.kfx"]);
        assert!(q.pending().is_empty());
        assert!(kindle.join("deckle-daily-2026-10-20.kfx").exists());
        assert!(kindle.join("other.kfx").exists());
    }

    #[test]
    fn an_edition_queued_as_both_goes_as_the_one_the_kindle_takes() {
        for pdf in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let src = tmp.path().join("p");
            std::fs::write(&src, b"PAPER").unwrap();
            q.add(&src, "deckle-daily-2026-11-03.kfx", Some("deckle-daily-"))
                .unwrap();
            q.add_keeping(
                &src,
                "deckle-daily-2026-11-03.pdf",
                Some("deckle-daily-"),
                &["deckle-daily-2026-11-03.kfx".to_owned()],
            )
            .unwrap();
            // a PDF that's not an edition's twin goes either way
            q.add(&src, "notes.pdf", None).unwrap();
            assert_eq!(q.pending().len(), 3);
            let kindle = tmp.path().join("kindle");
            std::fs::create_dir_all(&kindle).unwrap();
            std::fs::write(kindle.join("deckle-daily-2026-11-01.kfx"), b"OLD").unwrap();
            std::fs::write(kindle.join("deckle-daily-2026-11-02.pdf"), b"OLD").unwrap();
            let finishing = Finishing {
                paper_pdf: pdf,
                ..Default::default()
            };
            let prune = Prune {
                prefix: "deckle-daily-".into(),
                keep: 2,
                ..Default::default()
            };
            let r = q
                .flush_with(
                    &mut Conn::new(&Target::Folder(kindle.clone())),
                    Some(&prune),
                    &[],
                    &finishing,
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert_eq!(r.delivered.len(), 2, "{pdf}");
            assert!(q.pending().is_empty(), "the twin left too");
            assert_eq!(kindle.join("deckle-daily-2026-11-03.pdf").exists(), pdf);
            assert_eq!(kindle.join("deckle-daily-2026-11-03.kfx").exists(), !pdf);
            assert!(kindle.join("notes.pdf").exists());
            // old papers of either kind count toward `keep`
            assert_eq!(r.pruned, ["deckle-daily-2026-11-01.kfx"]);
        }
    }

    fn paper_prune() -> Prune {
        Prune {
            prefix: "deckle-daily-".into(),
            keep: 7,
            ..Default::default()
        }
    }

    fn queued(q: &Queue) -> Vec<String> {
        q.pending()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn one_bad_entry_costs_only_that_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p");
        std::fs::write(&src, b"KFX").unwrap();
        q.add(&src, "a.kfx", None).unwrap();
        // A prepared book with nothing in it: no prepared.json, no fallback.
        std::fs::create_dir_all(q.dir.join("b.book")).unwrap();
        q.add(&src, "c.kfx", None).unwrap();
        q.add(&src, "deckle-daily-2026-11-03.kfx", None).unwrap();
        let kindle = tmp.path().join("kindle");
        let r = q
            .flush_with(
                &mut Conn::new(&Target::Folder(kindle.clone())),
                None,
                &[paper_prune()],
                &Finishing::default(),
                &mut |_, _, _| {},
            )
            .unwrap();
        assert_eq!(r.delivered.len(), 3, "{r:?}");
        assert!(kindle.join("deckle-daily-2026-11-03.kfx").exists());
        assert_eq!(r.failed.len(), 1, "{r:?}");
        assert_eq!(r.failed[0].0, "b.kfx");
        assert!(!r.stopped);
        assert_eq!(queued(&q), ["b.book"], "it waits for the next push");
    }

    #[test]
    fn a_book_and_a_pdf_of_one_stem_both_go() {
        for pdf in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let src = tmp.path().join("p");
            std::fs::write(&src, b"BOOK").unwrap();
            q.add(&src, "Night Train.kfx", None).unwrap();
            q.add(&src, "Night Train.pdf", None).unwrap();
            let kindle = tmp.path().join("kindle");
            let finishing = Finishing {
                paper_pdf: pdf,
                ..Default::default()
            };
            let r = q
                .flush_with(
                    &mut Conn::new(&Target::Folder(kindle.clone())),
                    None,
                    &[paper_prune()],
                    &finishing,
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert_eq!(r.delivered.len(), 2, "{pdf}");
            assert!(kindle.join("Night Train.kfx").exists());
            assert!(kindle.join("Night Train.pdf").exists());
        }
    }

    #[test]
    fn a_twin_whose_partner_fails_goes_in_its_place() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p");
        std::fs::write(&src, b"%PDF").unwrap();
        // The Kindle book won't go (an empty prepared book); its PDF twin does instead.
        std::fs::create_dir_all(q.dir.join("deckle-daily-2026-11-03.book")).unwrap();
        q.add(&src, "deckle-daily-2026-11-03.pdf", None).unwrap();
        let kindle = tmp.path().join("kindle");
        let mut seen = Vec::new();
        let r = q
            .flush_with(
                &mut Conn::new(&Target::Folder(kindle.clone())),
                None,
                &[paper_prune()],
                &Finishing::default(),
                &mut |i, n, name| seen.push((i, n, name.to_owned())),
            )
            .unwrap();
        assert_eq!(r.delivered, [kindle.join("deckle-daily-2026-11-03.pdf")]);
        assert!(r.failed.is_empty(), "taken out of the outbox: {r:?}");
        assert!(
            r.warnings
                .iter()
                .any(|w| w.starts_with("deckle-daily-2026-11-03.kfx: not sent")),
            "{:?}",
            r.warnings
        );
        assert!(q.pending().is_empty(), "the partner is no longer queued");
        assert_eq!(
            seen.last().unwrap(),
            &(2, 2, "deckle-daily-2026-11-03.pdf".to_owned())
        );
    }

    #[test]
    fn a_locked_book_on_the_kindle_costs_only_its_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p");
        std::fs::write(&src, b"KFX").unwrap();
        for n in ["a.kfx", "b.kfx", "c.kfx"] {
            q.add(&src, n, None).unwrap();
        }
        let root = tmp.path().join("mount");
        std::fs::create_dir_all(root.join("documents")).unwrap();
        std::fs::create_dir_all(root.join("system")).unwrap();
        std::fs::write(root.join("documents/b.kfx"), b"OLD").unwrap();
        let target = Target::MassStorage(crate::deliver::Device {
            root: root.clone(),
            model_hint: "Kindle".into(),
            thumbnails_writable: false,
            firmware: None,
            serial: None,
        });
        // b.kfx is locked in Finder: renaming over it is refused.
        crate::deliver::FAIL_RENAME_OF.with(|f| *f.borrow_mut() = Some("b.kfx".into()));
        let r = q.flush_with(
            &mut Conn::new(&target),
            None,
            &[],
            &Finishing::default(),
            &mut |_, _, _| {},
        );
        crate::deliver::FAIL_RENAME_OF.with(|f| *f.borrow_mut() = None);
        let r = r.unwrap();
        assert!(!r.stopped, "{r:?}");
        assert_eq!(r.delivered.len(), 2, "{r:?}");
        assert_eq!(
            r.failed,
            [(
                "b.kfx".to_owned(),
                "b.kfx on the Kindle is locked or read-only; unlock or delete it".to_owned()
            )]
        );
        assert_eq!(std::fs::read(root.join("documents/b.kfx")).unwrap(), b"OLD");
        assert_eq!(queued(&q), ["b.kfx"]);
    }

    #[test]
    fn an_unplugged_kindle_stops_the_push_and_keeps_the_outbox() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p");
        std::fs::write(&src, b"KFX").unwrap();
        q.add(&src, "a.kfx", None).unwrap();
        q.add(&src, "b.kfx", None).unwrap();
        // A fixed mount point: the folder is there, the Kindle isn't.
        let root = tmp.path().join("Kindle");
        std::fs::create_dir_all(&root).unwrap();
        let target = Target::MassStorage(crate::deliver::Device {
            root: root.clone(),
            model_hint: "Kindle".into(),
            thumbnails_writable: false,
            firmware: None,
            serial: None,
        });
        let r = q
            .flush_with(
                &mut Conn::new(&target),
                Some(&paper_prune()),
                &[],
                &Finishing::default(),
                &mut |_, _, _| {},
            )
            .unwrap();
        assert!(r.stopped);
        assert_eq!(r.failed.len(), 1, "one error, not one per entry: {r:?}");
        assert!(r.delivered.is_empty());
        assert_eq!(queued(&q), ["a.kfx", "b.kfx"]);
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    }

    #[test]
    fn replace_keeps_other_papers() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p.kfx");
        std::fs::write(&src, b"KFX").unwrap();
        q.add(
            &src,
            "deckle-daily-kid-courier-2026-10-24.kfx",
            Some("deckle-daily-kid-courier-"),
        )
        .unwrap();
        q.add(&src, "deckle-daily-2026-10-24.kfx", Some("deckle-daily-"))
            .unwrap();
        q.add(&src, "deckle-daily-2026-10-25.kfx", Some("deckle-daily-"))
            .unwrap();
        let names: Vec<String> = q
            .pending()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "deckle-daily-2026-10-25.kfx",
                "deckle-daily-kid-courier-2026-10-24.kfx"
            ]
        );
    }

    #[test]
    fn a_bound_edition_waits_for_its_kindle_and_two_prunes_keep_their_own() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("p.kfx");
        std::fs::write(&src, b"KFX").unwrap();
        let mine = tmp.path().join("mine");
        let other = tmp.path().join("other");
        q.add_keeping_for(
            &src,
            "deckle-daily-kid-courier-2026-10-24.kfx",
            Some("deckle-daily-kid-courier-"),
            &[],
            Some(&mine.display().to_string()),
        )
        .unwrap();
        let r = q.flush(&Target::Folder(other.clone()), None).unwrap();
        assert!(r.delivered.is_empty());
        assert_eq!(r.waiting.len(), 1);

        // On its own Kindle: delivered, then each paper pruned to its own keep.
        std::fs::create_dir_all(&mine).unwrap();
        for d in 20..=23 {
            std::fs::write(mine.join(format!("deckle-daily-2026-10-{d}.kfx")), b"K").unwrap();
        }
        for d in [17, 18, 19] {
            std::fs::write(
                mine.join(format!("deckle-daily-kid-courier-2026-10-{d}.kfx")),
                b"K",
            )
            .unwrap();
        }
        let prunes = [
            Prune {
                prefix: "deckle-daily-".into(),
                keep: 3,
                ..Default::default()
            },
            Prune {
                prefix: "deckle-daily-kid-courier-".into(),
                keep: 2,
                ..Default::default()
            },
        ];
        let r = crate::sync::run(
            &q,
            &mut Conn::new(&Target::Folder(mine.clone())),
            crate::sync::Plan {
                push: true,
                prune: true,
                ..Default::default()
            },
            &prunes,
            &[],
        )
        .unwrap();
        assert_eq!(r.delivered.len(), 1);
        let mut pruned = r.pruned.clone();
        pruned.sort();
        assert_eq!(
            pruned,
            [
                "deckle-daily-2026-10-20.kfx",
                "deckle-daily-kid-courier-2026-10-17.kfx",
                "deckle-daily-kid-courier-2026-10-18.kfx",
            ]
        );
    }

    /// A prepared entry as `add_prepared_for` leaves one, without the Previewer: a `.book`
    /// folder holding a nested file too, so a copy has to go all the way down.
    fn fake_prepared_entry(dir: &Path, stem: &str, marker: &str) -> PathBuf {
        let entry = dir.join(format!("{stem}.book"));
        std::fs::create_dir_all(entry.join("assets")).unwrap();
        std::fs::write(entry.join("fallback.kfx"), format!("fallback {marker}")).unwrap();
        std::fs::write(entry.join("book.kpf"), format!("kpf {marker}")).unwrap();
        std::fs::write(entry.join("prepared.json"), b"{\"version\":1}").unwrap();
        std::fs::write(entry.join("assets/cover.jpg"), format!("cover {marker}")).unwrap();
        entry
    }

    /// A leftover `<name>.part` folder that can't be removed: it holds a stale `book.kfx` and
    /// a non-empty folder with no write permission. Returns the folder to unlock afterwards.
    #[cfg(unix)]
    fn stuck_part(part: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let locked = part.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(part.join("book.kfx"), b"stale").unwrap();
        std::fs::write(locked.join("x"), b"x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        locked
    }

    /// Gives write permission back to `locked`, wherever the entry it was in now is.
    #[cfg(unix)]
    fn unlock(locked: &Path, dest: &Path) {
        use std::os::unix::fs::PermissionsExt;
        for dir in [locked.to_path_buf(), dest.join("locked")] {
            if dir.exists() {
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }

    /// A leftover half-copy that can't be removed stops the adopt, so nothing stale from it
    /// becomes part of the entry.
    #[test]
    #[cfg(unix)]
    fn adopt_stops_on_a_leftover_part_it_cannot_remove() {
        let tmp = tempfile::tempdir().unwrap();
        let other = Queue::new(tmp.path().join("other"));
        let q = Queue::new(tmp.path().join("outbox"));
        let src = fake_prepared_entry(&other.dir, "kitchen-book", "one");
        let locked = stuck_part(&q.dir.join("kitchen-book.book.part"));
        let got = q.adopt_for(&src, "G000MOM");
        unlock(&locked, &q.dir.join("kitchen-book.book"));
        assert_eq!(
            got.unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        assert!(!q.dir.join("kitchen-book.book").exists());
    }

    #[test]
    fn adopt_prepared_entry_keeps_name_and_owner() {
        let tmp = tempfile::tempdir().unwrap();
        let other = Queue::new(tmp.path().join("other"));
        let q = Queue::new(tmp.path().join("outbox"));
        let src = fake_prepared_entry(&other.dir, "kitchen-book", "one");

        let dest = q.adopt_for(&src, "G000MOM").unwrap();
        assert_eq!(dest, q.dir.join("kitchen-book.book"));
        assert_eq!(q.pending(), std::slice::from_ref(&dest));
        assert_eq!(queue_name(&dest), "kitchen-book.kfx");
        assert_eq!(Queue::owner(&dest).as_deref(), Some("G000MOM"));
        assert_eq!(
            std::fs::read_to_string(dest.join("assets/cover.jpg")).unwrap(),
            "cover one"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("book.kpf")).unwrap(),
            "kpf one"
        );
        // The source stays where it was, and no half-copy is left aside.
        assert!(src.join("book.kpf").exists());
        assert!(
            std::fs::read_dir(&q.dir)
                .unwrap()
                .flatten()
                .all(|e| e.path().extension().is_none_or(|x| x != "part"))
        );

        // A plain finished file is adopted the same way.
        let kfx = tmp.path().join("other/plain.kfx");
        std::fs::write(&kfx, b"KFX").unwrap();
        let dest = q.adopt_for(&kfx, "G000DAD").unwrap();
        assert_eq!(dest, q.dir.join("plain.kfx"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"KFX");
        assert_eq!(Queue::owner(&dest).as_deref(), Some("G000DAD"));
    }

    #[test]
    fn adopt_replaces_same_name() {
        let tmp = tempfile::tempdir().unwrap();
        let other = Queue::new(tmp.path().join("other"));
        let q = Queue::new(tmp.path().join("outbox"));
        let old = fake_prepared_entry(&other.dir, "kitchen-book", "old");
        q.adopt_for(&old, "G000MOM").unwrap();
        // A stale file of the same name (and a stale extra in the old folder) goes.
        let kept = fake_prepared_entry(&q.dir, "another-book", "kept");
        std::fs::write(q.dir.join("kitchen-book.book/stale.txt"), b"x").unwrap();
        std::fs::remove_dir_all(&old).unwrap();
        let new = fake_prepared_entry(&other.dir, "kitchen-book", "new");

        let dest = q.adopt_for(&new, "G000DAD").unwrap();
        assert_eq!(q.pending(), [kept, dest.clone()]);
        assert_eq!(
            std::fs::read_to_string(dest.join("book.kpf")).unwrap(),
            "kpf new"
        );
        assert!(!dest.join("stale.txt").exists());
        assert_eq!(Queue::owner(&dest).as_deref(), Some("G000DAD"));

        // A finished file of the same name makes way for it too.
        let kfx = tmp.path().join("other/kitchen-book.kfx");
        std::fs::write(&kfx, b"KFX").unwrap();
        let dest = q.adopt_for(&kfx, "G000MOM").unwrap();
        assert_eq!(q.pending().len(), 2, "one entry per name");
        assert!(dest.is_file());
        assert!(!q.dir.join("kitchen-book.book").exists());
        assert!(!owner_file(&q.dir.join("kitchen-book.book")).exists());
    }

    #[test]
    fn adopted_entry_waits_for_its_kindle() {
        let tmp = tempfile::tempdir().unwrap();
        let other = Queue::new(tmp.path().join("other"));
        let q = Queue::new(tmp.path().join("outbox"));
        let mom = tmp.path().join("mom");
        let dad = tmp.path().join("dad");
        let mom_id = crate::sync::device_id(&Target::Folder(mom.clone()));
        let src = fake_prepared_entry(&other.dir, "kitchen-book", "one");
        let entry = q.adopt_for(&src, &mom_id).unwrap();

        let r = q
            .flush_with(
                &mut Conn::new(&Target::Folder(dad)),
                None,
                &[],
                &Finishing::default(),
                &mut |_, _, _| {},
            )
            .unwrap();
        assert!(r.delivered.is_empty());
        assert_eq!(r.waiting, [("kitchen-book.kfx".to_owned(), mom_id.clone())]);
        assert_eq!(q.pending(), [entry]);
        assert_eq!(
            q.waiting_for_others(None),
            [("kitchen-book.kfx".to_owned(), mom_id)]
        );
    }

    #[test]
    fn an_entry_meant_for_another_kindle_waits_and_its_owner_goes_with_it() {
        let tmp = tempfile::tempdir().unwrap();
        let q = Queue::new(tmp.path().join("outbox"));
        let src = tmp.path().join("b.kfx");
        std::fs::write(&src, b"KFX").unwrap();
        let mom = tmp.path().join("mom");
        let dad = tmp.path().join("dad");
        let mine = q.add(&src, "for-mom.kfx", None).unwrap();
        std::fs::write(owner_file(&mine), mom.display().to_string()).unwrap();
        q.add(&src, "anyone.kfx", None).unwrap();
        assert_eq!(Queue::owner(&mine), Some(mom.display().to_string()));
        assert_eq!(
            q.waiting_for_others(None),
            [("for-mom.kfx".to_owned(), mom.display().to_string())]
        );

        let r = q.flush(&Target::Folder(dad.clone()), None).unwrap();
        assert_eq!(r.delivered, [dad.join("anyone.kfx")]);
        assert_eq!(
            r.waiting,
            [("for-mom.kfx".to_owned(), mom.display().to_string())]
        );
        assert_eq!(q.pending(), std::slice::from_ref(&mine));

        let r = q.flush(&Target::Folder(mom.clone()), None).unwrap();
        assert_eq!(r.delivered, [mom.join("for-mom.kfx")]);
        assert!(r.waiting.is_empty());
        assert!(!owner_file(&mine).exists(), "the owner goes with the entry");

        // Replacing an owned entry drops its owner too.
        let again = q.add(&src, "x.kfx", None).unwrap();
        std::fs::write(owner_file(&again), "someone").unwrap();
        q.add(&src, "x.kfx", None).unwrap();
        assert_eq!(Queue::owner(&again), None);
    }

    // Device-aware build (§7): prepared books are finished for the Kindle that takes them.
    // Unix only: the fake Previewer is a shell script.
    #[cfg(unix)]
    mod device_aware {
        use super::*;

        use std::cell::Cell;

        use deckle_transport::ptp::op;
        use deckle_transport::usb::MtpInfo;

        use crate::devices::DeviceProfile;
        use crate::fake_mtp as fake;
        use crate::pipeline::{Prepared, RunOptions, XRayMode, prepare};
        use crate::wordwise::WordWiseOptions;
        use deckle_kfx::convert::CdeType;

        const LONG_READ: &str = "deckle-reads-2026-10-21-mini.kfx";

        /// The mini fixture up to the KPF (the fake Previewer), asking for X-Ray and Word Wise as
        /// `digest run` asks for long reads.
        fn prepared_mini() -> Prepared {
            let opts = RunOptions {
                kindle_converter: crate::pipeline::KindleConverter::Previewer,
                recaps: None,
                preset: None,
                cover: Default::default(),
                cde_type: CdeType::Pdoc,
                cde_override: None,
                amazon_match: false,
                generated_cover: Some(None),
                metadata_fill: false,
                typography: false,
                popup_notes: false,
                verified_real_asin: false,
                asin: None,
                pages: None,
                target: Target::Folder(std::env::temp_dir()),
                previewer: Some(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_previewer/ok.sh"),
                ),
                keep_work_dir: false,
                xray: XRayMode::Auto,
                llm: None,
                wikipedia: false,
                word_wise: Some(WordWiseOptions::default()),
                replaces: Vec::new(),
                originals: None,
            };
            prepare(
                &deckle_kfx::fixtures::path("deckle-mini.epub"),
                &opts,
                &mut |_| {},
            )
            .expect("prepared")
        }

        /// A Word Wise database with one hint in the mini fixture.
        fn lexicon(dir: &Path) -> PathBuf {
            let db = dir.join("ww.sqlite");
            let c = deckle_wordwise::lexicon::create(&db, "test").unwrap();
            c.execute_batch(
                "INSERT INTO senses VALUES (1, 'universally', 'adverb', 'everywhere', 'everywhere', NULL, 4);
                 INSERT INTO forms VALUES ('universally', 1);",
            )
            .unwrap();
            db
        }

        /// Word Wise with nothing cached and (for a push) no download.
        fn uncached(dir: &Path) -> Finishing {
            Finishing {
                profile: None,
                word_wise: WordWiseOptions {
                    level: 5,
                    database: None,
                    cache_dir: dir.join("empty-cache"),
                },
                paper_pdf: false,
            }
        }

        fn mass_storage_kindle(root: &Path) -> Target {
            std::fs::create_dir_all(root.join("documents")).unwrap();
            std::fs::create_dir_all(root.join("system/thumbnails")).unwrap();
            std::fs::write(
                root.join("system/version.txt"),
                "Kindle 5.16.2.1.1 (4184940002)\n",
            )
            .unwrap();
            Target::MassStorage(crate::deliver::detect_in(&[root.to_path_buf()]).remove(0))
        }

        fn cde_of(kfx: &[u8]) -> String {
            let doc = deckle_kfx::container::read_kfx(kfx).unwrap();
            let md = doc
                .fragments
                .get_single(&deckle_kfx::ion::Sym::new("$490"))
                .unwrap();
            let s = format!("{:?}", md.value);
            if s.contains("EBOK") { "EBOK" } else { "PDOC" }.into()
        }

        #[test]
        fn a_prepared_book_ships_as_ebok_with_a_thumbnail_and_xray_to_a_writable_kindle() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_mini(), LONG_READ, None).unwrap();
            assert!(entry.join("book.kpf").is_file());
            assert!(entry.join("prepared.json").is_file());
            assert_eq!(
                cde_of(&std::fs::read(entry.join("fallback.kfx")).unwrap()),
                "PDOC"
            );
            assert_eq!(q.pending(), std::slice::from_ref(&entry));

            let root = tmp.path().join("Kindle");
            let target = mass_storage_kindle(&root);
            let mut seen = Vec::new();
            let r = q
                .flush_with(
                    &mut Conn::new(&target),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |i, n, name| seen.push(format!("{i}/{n} {name}")),
                )
                .unwrap();
            assert_eq!(seen, [format!("1/1 {LONG_READ}")]);
            let book = root.join("documents").join(LONG_READ);
            assert_eq!(r.delivered, std::slice::from_ref(&book));
            assert_eq!(cde_of(&std::fs::read(&book).unwrap()), "EBOK");
            let sdr: Vec<String> = std::fs::read_dir(book.with_extension("sdr"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert!(
                sdr.iter().any(|n| n.starts_with("XRAY.entities.")),
                "{sdr:?}"
            );
            let thumbs: Vec<String> = std::fs::read_dir(root.join("system/thumbnails"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert!(
                thumbs.iter().any(|n| n.ends_with("_EBOK_portrait.jpg")),
                "{thumbs:?}"
            );
            assert!(q.pending().is_empty(), "delivered entries leave the outbox");
            assert!(!entry.exists());
        }

        #[test]
        fn with_no_network_and_no_cached_lexicon_the_book_ships_with_xray_and_no_word_wise() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            q.add_prepared(&prepared_mini(), LONG_READ, None).unwrap();
            let root = tmp.path().join("Kindle");
            let target = mass_storage_kindle(&root);
            let r = q
                .flush_with(
                    &mut Conn::new(&target),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert_eq!(r.delivered.len(), 1);
            let sdr = root.join("documents").join(LONG_READ).with_extension("sdr");
            let names: Vec<String> = std::fs::read_dir(&sdr)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert!(names.iter().any(|n| n.starts_with("XRAY.")), "{names:?}");
            assert!(
                !names.iter().any(|n| n.starts_with("LanguageLayer.")),
                "{names:?}"
            );
            assert!(
                r.warnings.iter().any(|w| w.starts_with(LONG_READ)
                    && w.contains("Word Wise skipped")
                    && w.contains("push doesn't download")),
                "{:?}",
                r.warnings
            );
            assert!(
                !tmp.path()
                    .join("empty-cache")
                    .join(crate::wordwise::DB_FILE)
                    .exists(),
                "nothing was downloaded"
            );
        }

        #[test]
        fn a_prepared_book_to_an_mtp_kindle_probes_sends_and_prunes_in_one_session() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            q.add_prepared(&prepared_mini(), LONG_READ, None).unwrap();
            fake::reset(&["deckle-daily-2026-10-17.kfx", "deckle-daily-2026-10-18.kfx"]);
            let target = Target::Mtp(MtpInfo {
                vendor_id: deckle_transport::usb::AMAZON_VENDOR_ID,
                product_id: 1,
                serial: Some("G0001".into()),
                product: Some("Kindle".into()),
                bus: 1,
                address: 2,
            });
            // An MTP Kindle has no thumbnail folder: the owner chose features first for it.
            let mut profile = DeviceProfile::new("mtp:G0001", "Kindle");
            profile.cde_override = Some("ebok".into());
            let finishing = Finishing {
                profile: Some(profile),
                word_wise: WordWiseOptions {
                    level: 5,
                    database: Some(lexicon(tmp.path())),
                    cache_dir: tmp.path().join("cache"),
                },
                paper_pdf: false,
            };
            let prune = Prune {
                prefix: "deckle-daily-".into(),
                keep: 1,
                ..Default::default()
            };
            let r = {
                let mut conn = Conn::with_opener(&target, fake::open);
                q.flush_with(&mut conn, Some(&prune), &[], &finishing, &mut |_, _, _| {})
                    .unwrap()
            };
            assert_eq!(
                r.delivered,
                [PathBuf::from(format!("mtp://G0001/documents/{LONG_READ}"))]
            );
            assert_eq!(r.pruned, ["deckle-daily-2026-10-17.kfx"]);
            let sdr = LONG_READ.replace(".kfx", ".sdr");
            assert!(
                fake::in_documents(&sdr)
                    .iter()
                    .any(|n| n.starts_with("XRAY.entities.")),
                "{:?}",
                fake::in_documents(&sdr)
            );
            // The Word Wise probe read this Kindle (it hides `system/`) on the same session.
            assert!(
                r.warnings
                    .iter()
                    .any(|w| w.contains("hides its Word Wise dictionaries")),
                "{:?}",
                r.warnings
            );
            let ops = fake::ops();
            assert_eq!(fake::opens(), 1, "one connection");
            assert_eq!(ops.iter().filter(|&&o| o == op::OPEN_SESSION).count(), 1);
            assert_eq!(ops.first(), Some(&op::OPEN_SESSION));
            assert_eq!(ops.last(), Some(&op::CLOSE_SESSION));
            let first_send = ops.iter().position(|&o| o == op::SEND_OBJECT_INFO).unwrap();
            let last_send = ops.iter().rposition(|&o| o == op::SEND_OBJECT).unwrap();
            let probe = ops.iter().position(|&o| o == op::GET_STORAGE_IDS).unwrap();
            let pruned = ops.iter().rposition(|&o| o == op::DELETE_OBJECT).unwrap();
            assert!(probe < first_send, "the probe comes before the sends");
            assert!(last_send < pruned, "prune last");
            assert!(q.pending().is_empty());
        }

        #[test]
        fn a_corrupt_kpf_ships_the_fallback_under_the_same_name_with_a_warning() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_mini(), LONG_READ, None).unwrap();
            let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
            std::fs::write(entry.join("book.kpf"), b"not a KPF").unwrap();
            let root = tmp.path().join("Kindle");
            let target = mass_storage_kindle(&root);
            let r = q
                .flush_with(
                    &mut Conn::new(&target),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| {},
                )
                .unwrap();
            let book = root.join("documents").join(LONG_READ);
            assert_eq!(r.delivered, std::slice::from_ref(&book));
            assert_eq!(std::fs::read(&book).unwrap(), fallback);
            assert!(
                r.warnings
                    .iter()
                    .any(|w| w.starts_with(LONG_READ) && w.contains("repackage")),
                "{:?}",
                r.warnings
            );
            assert!(q.pending().is_empty());
        }

        #[test]
        fn an_unknown_prepared_version_ships_the_fallback() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_mini(), LONG_READ, None).unwrap();
            let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
            let json = std::fs::read_to_string(entry.join("prepared.json")).unwrap();
            let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
            v["version"] = 99.into();
            std::fs::write(entry.join("prepared.json"), v.to_string()).unwrap();
            let kindle = tmp.path().join("kindle");
            let r = q
                .flush_with(
                    &mut Conn::new(&Target::Folder(kindle.clone())),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert_eq!(std::fs::read(kindle.join(LONG_READ)).unwrap(), fallback);
            assert!(
                r.warnings.iter().any(|w| w.contains("version 99")),
                "{:?}",
                r.warnings
            );
        }

        #[test]
        fn a_book_queued_for_one_kindle_goes_only_to_that_kindle() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let mom = mass_storage_kindle(&tmp.path().join("Mom"));
            let dad = mass_storage_kindle(&tmp.path().join("Dad"));
            let p = prepared_mini();
            let fallback = fallback_kfx(&p).unwrap();
            let mom_id = crate::sync::device_id(&mom);
            q.add_prepared_for(&p, &fallback, LONG_READ, None, Some(&mom_id))
                .unwrap();

            let r = q
                .flush_with(
                    &mut Conn::new(&dad),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert!(r.delivered.is_empty());
            assert_eq!(r.waiting, [(LONG_READ.to_owned(), mom_id.clone())]);
            assert_eq!(q.pending().len(), 1);

            let r = q
                .flush_with(
                    &mut Conn::new(&mom),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| {},
                )
                .unwrap();
            assert_eq!(
                r.delivered,
                [tmp.path().join("Mom/documents").join(LONG_READ)]
            );
            assert!(q.pending().is_empty());
        }

        #[test]
        fn replaces_removes_prepared_entries_by_prefix_and_a_name_has_one_entry() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let p = prepared_mini();
            q.add_prepared(&p, "deckle-reads-2026-10-20-a.kfx", None)
                .unwrap();
            q.add_prepared(&p, "keep-me.kfx", None).unwrap();
            let src = tmp.path().join("plain.kfx");
            std::fs::write(&src, b"KFX").unwrap();
            // A finished file and a prepared book never share a name: the newer one wins.
            q.add(&src, "keep-me.kfx", None).unwrap();
            q.add_prepared(
                &p,
                "deckle-reads-2026-10-21-b.kfx",
                Some("deckle-reads-2026-10-20"),
            )
            .unwrap();
            let names: Vec<String> = q
                .pending()
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, ["deckle-reads-2026-10-21-b.book", "keep-me.kfx"]);
            let opened = Cell::new(0);
            let r = q
                .flush_with(
                    &mut Conn::new(&Target::Folder(tmp.path().join("k"))),
                    None,
                    &[],
                    &uncached(tmp.path()),
                    &mut |_, _, _| opened.set(opened.get() + 1),
                )
                .unwrap();
            assert_eq!(opened.get(), 2);
            assert_eq!(r.delivered.len(), 2);
        }
    }

    // Native KFX phase 4: an entry holding the built-in converter's book, `book.kfx`.
    mod built_in {
        use super::*;

        use crate::pipeline::{KindleConverter, XRayMode, prepare};

        const NAME: &str = "Links.kfx";

        /// `links.epub` up to the built-in converter's KFX, no Previewer anywhere.
        fn prepared_native() -> Prepared {
            let opts = RunOptions {
                kindle_converter: KindleConverter::Native,
                recaps: None,
                preset: None,
                cover: Default::default(),
                cde_type: CdeType::Pdoc,
                cde_override: None,
                amazon_match: false,
                generated_cover: None,
                metadata_fill: false,
                typography: false,
                popup_notes: false,
                verified_real_asin: false,
                asin: None,
                pages: None,
                target: Target::Folder(std::env::temp_dir()),
                previewer: Some(PathBuf::from("/nonexistent/previewer")),
                keep_work_dir: false,
                xray: XRayMode::Off,
                llm: None,
                wikipedia: false,
                word_wise: None,
                replaces: Vec::new(),
                originals: None,
            };
            prepare(
                &deckle_kfx::fixtures::kfxgen("sources/links.epub"),
                &opts,
                &mut |_| {},
            )
            .expect("prepared")
        }

        fn flush_to(q: &Queue, kindle: &Path) -> FlushReport {
            q.flush_with(
                &mut Conn::new(&Target::Folder(kindle.to_path_buf())),
                None,
                &[],
                &Finishing::default(),
                &mut |_, _, _| {},
            )
            .unwrap()
        }

        fn shipped_fallback(r: &FlushReport) -> bool {
            r.warnings
                .iter()
                .any(|w| w.contains("not finished for this Kindle"))
        }

        /// A leftover half-written entry that can't be removed stops the add: otherwise its
        /// stale `book.kfx` would sit beside the new book and `load_prepared` would take it.
        #[test]
        #[cfg(unix)]
        fn add_stops_on_a_leftover_part_it_cannot_remove() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let locked = stuck_part(&q.dir.join("Links.book.part"));
            let got = q.add_prepared(&prepared_native(), NAME, None);
            unlock(&locked, &q.dir.join("Links.book"));
            assert_eq!(
                got.unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
            assert!(!q.dir.join("Links.book").exists());
        }

        #[test]
        fn the_version_stays_and_a_built_in_entry_loads_as_its_kfx() {
            assert_eq!(PREPARED_VERSION, 1);
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_native(), NAME, None).unwrap();
            let json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(entry.join("prepared.json")).unwrap())
                    .unwrap();
            assert_eq!(json["version"], 1);
            assert!(!entry.join("book.kpf").exists());
            let p = load_prepared(&entry, NAME).unwrap();
            assert_eq!(p.kind, BookKind::Kfx);
            assert_eq!(p.book, entry.join("book.kfx"));
        }

        #[test]
        fn a_hand_written_kpf_entry_still_finishes() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.dir.join("Mini.book");
            std::fs::create_dir_all(&entry).unwrap();
            std::fs::copy(
                deckle_kfx::fixtures::path("deckle-mini.kpf"),
                entry.join("book.kpf"),
            )
            .unwrap();
            std::fs::write(entry.join("fallback.kfx"), b"fallback").unwrap();
            let file = PreparedFile {
                version: 1,
                input: PathBuf::from("mini.epub"),
                info: BookInfo {
                    title: "Mini".into(),
                    language: "en".into(),
                    ..Default::default()
                },
                wishes: Wishes::default(),
            };
            std::fs::write(
                entry.join("prepared.json"),
                serde_json::to_vec(&file).unwrap(),
            )
            .unwrap();
            assert_eq!(
                load_prepared(&entry, "Mini.kfx").unwrap().kind,
                BookKind::Kpf
            );
            let kindle = tmp.path().join("kindle");
            let r = flush_to(&q, &kindle);
            assert_eq!(r.delivered, [kindle.join("Mini.kfx")]);
            assert!(!shipped_fallback(&r), "{:?}", r.warnings);
            assert!(
                std::fs::read(kindle.join("Mini.kfx"))
                    .unwrap()
                    .starts_with(b"CONT")
            );
        }

        #[test]
        fn an_entry_with_both_books_finishes_the_built_in_one() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_native(), NAME, None).unwrap();
            std::fs::write(entry.join("book.kpf"), b"not a KPF").unwrap();
            assert_eq!(load_prepared(&entry, NAME).unwrap().kind, BookKind::Kfx);
            let kindle = tmp.path().join("kindle");
            let r = flush_to(&q, &kindle);
            assert_eq!(r.delivered, [kindle.join(NAME)]);
            assert!(!shipped_fallback(&r), "{:?}", r.warnings);
        }

        #[test]
        fn a_corrupt_built_in_book_ships_the_fallback() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_native(), NAME, None).unwrap();
            let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
            std::fs::write(entry.join("book.kfx"), b"not a KFX").unwrap();
            let kindle = tmp.path().join("kindle");
            let r = flush_to(&q, &kindle);
            assert_eq!(r.delivered, [kindle.join(NAME)]);
            assert_eq!(std::fs::read(kindle.join(NAME)).unwrap(), fallback);
            assert!(
                r.warnings
                    .iter()
                    .any(|w| w.starts_with(NAME) && w.contains("repackage")),
                "{:?}",
                r.warnings
            );
            assert!(q.pending().is_empty());
        }

        #[test]
        fn a_built_in_book_that_is_a_mobi_is_not_finished_as_fixed_layout() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_native(), NAME, None).unwrap();
            let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/comic/fixed-layout-rtl.mobi"),
                entry.join("book.kfx"),
            )
            .unwrap();
            let kindle = tmp.path().join("kindle");
            let r = flush_to(&q, &kindle);
            assert_eq!(r.delivered, [kindle.join(NAME)]);
            assert_eq!(std::fs::read(kindle.join(NAME)).unwrap(), fallback);
            assert!(shipped_fallback(&r), "{:?}", r.warnings);
        }

        #[test]
        fn an_older_build_ships_the_fallback_of_a_built_in_entry() {
            let tmp = tempfile::tempdir().unwrap();
            let q = Queue::new(tmp.path().join("outbox"));
            let entry = q.add_prepared(&prepared_native(), NAME, None).unwrap();
            let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
            // What an older Deckle's `load_prepared` makes of the entry: its `book.kpf`, always.
            let file: PreparedFile =
                serde_json::from_slice(&std::fs::read(entry.join("prepared.json")).unwrap())
                    .unwrap();
            assert_eq!(file.version, PREPARED_VERSION);
            let old = Prepared::from_parts(
                file.input,
                file.info,
                entry.join("book.kpf"),
                file.wishes,
                Some(NAME.to_owned()),
            );
            let kindle = tmp.path().join("kindle");
            let (path, warnings) = deliver_loaded(
                Ok(old),
                &entry,
                NAME,
                &mut Conn::new(&Target::Folder(kindle.clone())),
                &Finishing::default(),
            )
            .unwrap();
            assert_eq!(path, kindle.join(NAME));
            assert_eq!(std::fs::read(&path).unwrap(), fallback);
            assert!(
                warnings[0].contains("not finished for this Kindle (repackage: "),
                "{warnings:?}"
            );
        }
    }
}
