// SPDX-License-Identifier: GPL-3.0-or-later
//! Tomorrow's paper, so far, for the Daily tab (tomorrow's paper design §4–§7): the view from
//! local files, the polite headline refresh, and Stop the presses.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use deckle_digest::chrono::{DateTime, Utc};
use deckle_digest::chrono_tz::Tz;
use deckle_digest::next::plan::NextPaper;

/// Paper `paper`'s config (`None`: the main paper at `digest`), with its stop and reading queue
/// beside `digest` (as they are beside the real one).
fn config_at(digest: &Path, paper: Option<&str>) -> Result<deckle_digest::Config, String> {
    let mut cfg = match digest.exists() {
        true => {
            deckle_digest::papers::load_one(digest, paper.unwrap_or(deckle_digest::papers::MAIN))?
        }
        false => deckle_digest::Config::parse(deckle_digest::config::STARTER)?,
    };
    cfg.press_path = Some(digest.with_file_name("press.json"));
    if cfg.reading.queue_path.is_none() {
        cfg.reading.queue_path = Some(digest.with_file_name("reading.jsonl"));
    }
    Ok(cfg)
}

/// Tomorrow's paper from local files: `cache` is the digest cache folder (`next.json`, and the
/// EPUBs `digest run` leaves, in the paper's own work folder). `readership` is the main
/// paper's file; another paper keeps its own.
pub fn next_at(
    digest: &Path,
    paper: Option<&str>,
    readership: &Path,
    cache: &Path,
    now: DateTime<Tz>,
    at: Option<(u8, u8)>,
) -> Result<NextPaper, String> {
    let cfg = config_at(digest, paper)?;
    let readership = cfg
        .state_file("readership.json")
        .unwrap_or_else(|| readership.to_path_buf());
    let built = match cache.parent() {
        Some(base) => cfg.work_dir(base),
        None => cache.to_path_buf(),
    };
    Ok(deckle_readership::sizes::next_paper(
        &cfg,
        now,
        at,
        &readership,
        &cache.join("next.json"),
        &built,
    ))
}

/// Stops the next scheduled edition (`on`), or restarts the presses.
fn stop_at(
    digest: &Path,
    paper: Option<&str>,
    on: bool,
    at: Option<(u8, u8)>,
    now: DateTime<Tz>,
) -> Result<(), String> {
    let cfg = config_at(digest, paper)?;
    let stop = match on {
        true => Some(
            deckle_digest::press::scheduled(at, None, now, &cfg.schedule.days)
                .next
                .map(|n| n.date_naive())
                .ok_or("nothing is scheduled; there's no press to stop")?,
        ),
        false => None,
    };
    deckle_digest::press::write_stop(&cfg.press_state(), stop)
}

fn digest_path() -> PathBuf {
    deckle_digest::config::default_path()
}

fn cache_dir() -> PathBuf {
    deckle_core::wordwise::default_cache_dir().join("digest")
}

/// The installed time of paper `paper`'s job (`None`: the main paper).
fn schedule_at(paper: Option<&str>) -> Option<(u8, u8)> {
    let slug = paper.unwrap_or(deckle_digest::papers::MAIN);
    deckle_digest::schedule::status()
        .papers
        .into_iter()
        .find(|p| p.slug == slug)
        .and_then(|p| p.at)
        .and_then(|a| deckle_digest::schedule::parse_at(&a).ok())
}

fn now() -> DateTime<Tz> {
    Utc::now().with_timezone(&deckle_digest::tz::local_tz())
}

pub fn daily_next(paper: Option<String>) -> Result<NextPaper, String> {
    next_at(
        &digest_path(),
        paper.as_deref(),
        &deckle_readership::state_path(),
        &cache_dir(),
        now(),
        schedule_at(paper.as_deref()),
    )
}

use deckle_digest::{Config, Gathered, newspaper::EarlierStory};
use std::sync::{Arc, Mutex};
pub mod press;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Live,
    Studio,
    Desk,
    Press,
}

struct Loaded {
    writing_revision: (u64, u64),
    mode: Mode,
    pdf: Mutex<Option<Arc<press::Cached>>>,
    id: u64,
    locked: bool,
    cfg: Config,
    gathered: Gathered,
    history: Vec<EarlierStory>,
}
static LAST: Mutex<Option<Arc<Loaded>>> = Mutex::new(None);

/// A single, replaceable proof. The snapshot number is only a freshness check. Never
/// use it to choose a paper or to read another configuration's gathered stories.
pub fn daily_proof(
    paper: Option<String>,
    date: String,
    snapshot: Option<u64>,
    section: Option<String>,
    studio: Option<deckle_digest::design::Design>,
    desk: Option<deckle_digest::desk::Desk>,
) -> Result<Option<deckle_digest::render::proof::Proof>, String> {
    let mode = match (studio.is_some(), desk.is_some()) {
        (true, true) => return Err("Choose one preview mode".into()),
        (true, false) => Mode::Studio,
        (false, true) => Mode::Desk,
        _ => Mode::Live,
    };
    let Some(loaded) = load_proof(paper, date, snapshot, mode)? else {
        return Ok(None);
    };
    let g = prepare(&loaded, studio, desk)?;
    Ok(Some(deckle_digest::render::proof::prepared(
        loaded.id,
        &g,
        section.as_deref(),
    )))
}

fn load_proof(
    paper: Option<String>,
    date: String,
    snapshot: Option<u64>,
    mode: Mode,
) -> Result<Option<Arc<Loaded>>, String> {
    static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    static LOAD: Mutex<()> = Mutex::new(());
    let mut cfg = config_at(&digest_path(), paper.as_deref())?;
    // Only the studio can re-style a gather. Keep every source setting in the cache key.
    if mode == Mode::Studio {
        cfg.design = None;
        cfg.sunday_design = None;
    }
    if mode == Mode::Desk {
        cfg.desk = Default::default();
    }
    let day = date.parse().map_err(|_| "Invalid edition date")?;
    let locked = deckle_digest::next::approval::exists(&cfg, day);
    let writing_revision = if locked {
        (0, 0)
    } else {
        (pen::load(&cfg)?.revision, serial::revision(&cfg)?)
    };
    let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
    let loaded = if let Some(id) = snapshot {
        let Some(found) = last().clone().filter(|s| {
            s.writing_revision == writing_revision
                && s.mode == mode
                && s.locked == locked
                && s.id == id
                && s.cfg == cfg
                && s.gathered.edition.date == day
        }) else {
            return Ok(None);
        };
        found
    } else {
        let _guard = LOAD.lock().map_err(|_| "Preview unavailable")?;
        if daily_next(paper)?.date != day {
            return Ok(None);
        }
        let id = ID.fetch_add(1, Ordering::Relaxed);
        let (gathered, history) = match deckle_digest::next::approval::load(&cfg, day)? {
            Some(g) => (g, Vec::new()),
            None => deckle_cli::gather_proof(&digest_path(), &cfg, day)?,
        };
        let fresh = Arc::new(Loaded {
            writing_revision,
            id,
            locked,
            mode,
            pdf: Mutex::new(None),
            cfg: cfg.clone(),
            gathered,
            history,
        });
        *last() = Some(fresh.clone());
        fresh
    };
    Ok(Some(loaded))
}

fn prepare(
    loaded: &Loaded,
    studio: Option<deckle_digest::design::Design>,
    desk: Option<deckle_digest::desk::Desk>,
) -> Result<Gathered, String> {
    let mut g = loaded.gathered.clone();
    if !loaded.locked {
        let edits = deckle_digest::next::edits::load(&loaded.cfg, g.edition.date)?;
        if let Some(design) = studio {
            g.edition.design = design;
        }
        deckle_digest::render::proof::apply(
            &mut g,
            &loaded.history,
            &edits,
            desk.as_ref().unwrap_or(&loaded.cfg.desk),
        );
    }
    Ok(g)
}

static WRITER: Mutex<()> = Mutex::new(());
use deckle_digest::next::{pen, serial};

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SerialAction {
    Bookmark {
        revision: u64,
        date: Option<deckle_digest::chrono::NaiveDate>,
    },
    Summary {
        revision: u64,
        index: usize,
        restore: bool,
    },
    Aids {
        revision: u64,
        previous: bool,
        recap: bool,
        cards: bool,
    },
    Read,
    Stop {
        revision: u64,
    },
    Prepare {
        path: PathBuf,
        start: deckle_digest::chrono::NaiveDate,
        minutes: u16,
        #[serde(default)]
        diary: bool,
        #[serde(default)]
        book_order: bool,
        selection: Option<serial::Selection>,
    },
}

pub fn daily_serial(paper: Option<String>, change: SerialAction) -> Result<serial::View, String> {
    // Model inference can take minutes. Only serialize the final revision check and write.
    let summary = if let SerialAction::Summary {
        revision,
        index,
        restore: false,
    } = &change
    {
        let cfg = config_at(&digest_path(), paper.as_deref())?;
        Some(serial::local::summarize(&cfg, *revision, *index)?)
    } else {
        None
    };
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    match change {
        SerialAction::Summary {
            revision, index, ..
        } => serial::local::apply(&cfg, revision, index, summary),
        SerialAction::Aids {
            revision,
            previous,
            recap,
            cards,
        } => serial::aids(&cfg, revision, previous, recap, cards),
        SerialAction::Bookmark { revision, date } => serial::bookmark(&cfg, revision, date),
        SerialAction::Read => serial::current(&cfg),
        SerialAction::Stop { revision } => serial::stop(&cfg, revision),
        SerialAction::Prepare {
            path,
            start,
            minutes,
            diary,
            book_order,
            selection,
        } => {
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
                || !crate::books::library_catalog(None)
                    .entries
                    .iter()
                    .any(|r| r.entry.path == path)
            {
                return Err("Choose an EPUB from Books.".into());
            }
            serial::prepare_order(&cfg, &path, start, minutes, diary, book_order, selection)
        }
    }
}

pub fn serial_evidence(
    paper: Option<String>,
    revision: u64,
    through: deckle_digest::chrono::NaiveDate,
    action: deckle_digest::next::serial::evidence::Action,
) -> Result<serial::evidence::Board, String> {
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    serial::evidence::board(&cfg, revision, through, action)
}
pub fn serial_atlas(
    paper: Option<String>,
    revision: u64,
    through: deckle_digest::chrono::NaiveDate,
) -> Result<Vec<serial::Event>, String> {
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    serial::atlas(&cfg, revision, through)
}
pub fn serial_profiles(
    paper: Option<String>,
    revision: u64,
    through: deckle_digest::chrono::NaiveDate,
) -> Result<Vec<serial::Profile>, String> {
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    serial::profiles(&cfg, revision, through)
}

pub fn serial_collect(
    paper: Option<String>,
    revision: u64,
    to: String,
    range: Option<serial::CatchUp>,
) -> Result<(), String> {
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    serial::export(&cfg, revision, Path::new(&to), range)
}

pub fn daily_magazine(
    paper: Option<String>,
    change: deckle_digest::next::magazine::Change,
) -> Result<pen::Book, String> {
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    deckle_digest::next::magazine::save(&cfg, change)
}

pub fn daily_pen(paper: Option<String>, change: Option<pen::Change>) -> Result<pen::Book, String> {
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    if let Some(change) = change {
        pen::save(&cfg, change)
    } else {
        pen::load(&cfg)
    }
}

pub fn daily_pen_preview(body: String) -> Result<String, String> {
    if body.len() > 400_000 {
        return Err("The manuscript is too long.".into());
    }
    Ok(pen::markdown(&body))
}

/// Apply a single intent to a fresh local view. A stale browser cannot edit a different issue.
pub fn daily_edit(
    paper: Option<String>,
    date: String,
    change: deckle_digest::next::edits::Change,
) -> Result<NextPaper, String> {
    let _guard = WRITER.lock().map_err(|_| "Edition editor unavailable")?;
    let draft = daily_next(paper.clone())?;
    if draft.date.to_string() != date {
        return Err("The edition date changed. Refresh the paper.".into());
    }
    let cfg = config_at(&digest_path(), paper.as_deref())?;
    use deckle_digest::next::{
        approval,
        edits::{self, Change},
    };
    match change {
        Change::Unlock => approval::unlock(&cfg, draft.date)?,
        Change::Lock { snapshot, edits } => {
            let loaded = LAST
                .lock()
                .map_err(|_| "Preview unavailable")?
                .clone()
                .filter(|s| {
                    !s.locked
                        && s.mode == Mode::Live
                        && s.id == snapshot
                        && s.cfg == cfg
                        && s.gathered.edition.date == draft.date
                })
                .ok_or("Reload the preview before locking.")?;
            if loaded.writing_revision != (pen::load(&cfg)?.revision, serial::revision(&cfg)?) {
                return Err("The writing changed. Reload the preview before locking.".into());
            }
            if edits != edits::load(&cfg, draft.date)? {
                return Err("The layout changed. Check the preview.".into());
            }
            let mut g = loaded.gathered.clone();
            deckle_digest::render::proof::apply(&mut g, &loaded.history, &edits, &cfg.desk);
            approval::lock(&cfg, &g)?;
        }
        other => edits::update(&cfg, now().date_naive(), &draft, other)?,
    }
    daily_next(paper)
}

/// Runs `f` unless another call holding `flag` is still running; says whether it ran.
fn single_flight(flag: &AtomicBool, f: impl FnOnce()) -> bool {
    if flag.swap(true, Ordering::AcqRel) {
        return false;
    }
    f();
    flag.store(false, Ordering::Release);
    true
}

/// A refresh in progress: a focus while one runs doesn't start a second over the same feeds.
static REFRESHING: AtomicBool = AtomicBool::new(false);

/// Checks the feeds for headlines (each URL at most twice an hour), then the view.
pub fn daily_next_refresh(paper: Option<String>) -> Result<NextPaper, String> {
    let view = daily_next(paper.clone())?;
    if view.locked {
        return Ok(view);
    }
    let mut out = Ok(());
    single_flight(&REFRESHING, || {
        out = config_at(&digest_path(), paper.as_deref()).and_then(|cfg| {
            let path = cache_dir().join("next.json");
            let mut cache = deckle_digest::next::live::LiveCache::load(&path);
            deckle_digest::next::live::refresh(&cfg, &mut cache, Utc::now(), &deckle_digest::Http);
            cache.save(&path)
        });
    });
    out?;
    daily_next(paper)
}

/// Stop the presses is the household's (one `press.json`, as in the CLI): it stops the
/// selected paper's next edition date for every paper.
pub fn press_stop(on: bool, paper: Option<String>) -> Result<NextPaper, String> {
    stop_at(
        &digest_path(),
        paper.as_deref(),
        on,
        schedule_at(paper.as_deref()),
        now(),
    )?;
    daily_next(paper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use deckle_digest::chrono::{Days, TimeZone};

    fn now() -> DateTime<Tz> {
        let ny: Tz = "America/New_York".parse().unwrap();
        ny.with_ymd_and_hms(2026, 10, 22, 15, 8, 0)
            .single()
            .unwrap()
    }

    fn files() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let digest = dir.path().join("digest.toml");
        std::fs::write(
            &digest,
            "sections = [\"reading\", \"weather\", \"horoscope\"]\n",
        )
        .unwrap();
        (dir, digest)
    }

    #[test]
    fn next_at_reads_files_only() {
        let (dir, digest) = files();
        let p = next_at(
            &digest,
            None,
            &dir.path().join("readership.json"),
            &dir.path().join("cache"),
            now(),
            Some((5, 30)),
        )
        .unwrap();
        assert_eq!(p.date, now().date_naive() + Days::new(1));
        assert_eq!(p.plan[0].key, "reading");
        assert_eq!(p.week.len(), 6);
    }

    #[test]
    fn press_stop_round_trip() {
        let (dir, digest) = files();
        let paper = |d: &std::path::Path| {
            next_at(
                d,
                None,
                &dir.path().join("r.json"),
                &dir.path().join("c"),
                now(),
                Some((5, 30)),
            )
            .unwrap()
        };
        stop_at(&digest, None, true, Some((5, 30)), now()).unwrap();
        let p = paper(&digest);
        assert_eq!(p.press.stopped, Some(now().date_naive() + Days::new(1)));
        assert_eq!(p.date, now().date_naive() + Days::new(2));
        assert!(dir.path().join("press.json").exists());
        stop_at(&digest, None, false, Some((5, 30)), now()).unwrap();
        assert_eq!(paper(&digest).press.stopped, None);
    }

    #[test]
    fn another_paper_has_its_own_plan_and_sent_days() {
        let (dir, digest) = files();
        deckle_digest::papers::create(&digest, "kid", "Kid Courier", "Maya").unwrap();
        // Yesterday's Kid Courier was built, in its own work folder; the main paper's wasn't.
        let yesterday = now().date_naive() - Days::new(1);
        let work = dir.path().join("digest/papers/kid");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(
            work.join(format!("deckle-daily-kid-{yesterday}.epub")),
            b"x",
        )
        .unwrap();
        let cache = dir.path().join("digest");
        let p = next_at(
            &digest,
            Some("kid"),
            &dir.path().join("r.json"),
            &cache,
            now(),
            Some((7, 0)),
        )
        .unwrap();
        assert_eq!(p.paper, "Kid Courier");
        let main = next_at(
            &digest,
            None,
            &dir.path().join("r.json"),
            &cache,
            now(),
            Some((5, 30)),
        )
        .unwrap();
        let sent = |p: &NextPaper| {
            p.week
                .iter()
                .filter(|d| matches!(d.state, deckle_digest::next::WeekState::Sent))
                .count()
        };
        assert_eq!((sent(&p), sent(&main)), (1, 0));
        use deckle_digest::next::edits::{self, Change};
        let kid = config_at(&digest, Some("kid")).unwrap();
        edits::update(&kid, now().date_naive(), &p, Change::Limit(Some(3))).unwrap();
        assert_eq!(edits::load(&kid, p.date).unwrap().limit, Some(3));
        assert_eq!(
            edits::load(&config_at(&digest, None).unwrap(), p.date)
                .unwrap()
                .limit,
            None
        );
    }

    #[test]
    fn press_stop_without_schedule_errors() {
        let (_dir, digest) = files();
        assert_eq!(
            stop_at(&digest, None, true, None, now()),
            Err("nothing is scheduled; there's no press to stop".to_owned())
        );
    }
}

#[cfg(test)]
mod flight_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn one_refresh_at_a_time() {
        let flag = AtomicBool::new(false);
        let mut ran = 0;
        // while one runs, a second asks and is turned away
        assert!(single_flight(&flag, || {
            assert!(!single_flight(&flag, || unreachable!("ran twice")));
            ran += 1;
        }));
        // and the flag is free again after
        assert!(single_flight(&flag, || ran += 1));
        assert_eq!(ran, 2);
    }
}
