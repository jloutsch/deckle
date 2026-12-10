// SPDX-License-Identifier: GPL-3.0-or-later
//! The headless daemon's scheduling rule (Linux Docker design): when is a paper's edition due,
//! given the clock, what already printed, and the last failed try. Pure, so it's tested without
//! a clock; the daemon loop only feeds it.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::config::Day;
use crate::schedule::Schedule;

/// Local hour before which a missed edition is still caught up (a restart at 9 prints).
pub const CATCH_UP_UNTIL: u8 = 12;
/// A failed attempt isn't retried for this long.
pub const RETRY_EVERY_MIN: i64 = 15;
/// A paper always runs on time: from its minute through the next this-many minutes, any hour.
const ON_TIME_MIN: u32 = 15;
/// An edition that wasn't missed through downtime (it failed today, or another paper's build
/// held the daemon at its press time) is still printed for this long after its press time, or
/// until [`CATCH_UP_UNTIL`] if that's later (#39). Six hours is what a 05:30 paper gets anyway.
const LATE_FOR_MIN: u32 = 6 * 60;

/// What the daemon remembers between restarts (`/config/deckle/daemon.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DaemonState {
    /// Paper slug -> the edition date last printed.
    pub printed: BTreeMap<String, NaiveDate>,
    /// Paper slug -> when the last failed try began.
    pub last_attempt: BTreeMap<String, DateTime<Utc>>,
    /// When this daemon started; not saved. `None`: it just started, so anything already past
    /// its window was missed through downtime.
    #[serde(skip)]
    pub up_since: Option<DateTime<Utc>>,
}

impl DaemonState {
    /// Missing state is a fresh start. It can be rebuilt (`decide` at worst repeats one
    /// edition), so state that does not parse is a fresh start too, said in one line, with a
    /// copy of it kept beside it.
    pub fn load(path: &Path) -> DaemonState {
        deckle_core::state_file::rebuildable(path).value
    }

    /// Written aside, synced, then renamed, so a crash never leaves half a file. Refused while
    /// the file on disk can't be read (a root-owned copy) or no copy of a damaged one was kept.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        deckle_core::state_file::save_rebuildable::<DaemonState>(path, &bytes)
            .map_err(io::Error::other)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Run,
    Wait,
    Done,
    Skip(SkipWhy),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SkipWhy {
    NotToday,
    /// Missed its on-time window, and it's past `until` (local minutes after midnight): noon,
    /// or later for an edition that wasn't missed through downtime.
    Missed {
        until: u32,
    },
    RetryLater,
}

fn weekday(d: Day) -> Weekday {
    match d {
        Day::Mon => Weekday::Mon,
        Day::Tue => Weekday::Tue,
        Day::Wed => Weekday::Wed,
        Day::Thu => Weekday::Thu,
        Day::Fri => Weekday::Fri,
        Day::Sat => Weekday::Sat,
        Day::Sun => Weekday::Sun,
    }
}

/// Whether `job`'s edition is due at `now`. `exists`: today's edition is already on disk
/// (Morgue sidecar), whatever printed it.
pub fn decide(job: &Schedule, now: DateTime<Tz>, state: &DaemonState, exists: bool) -> Decision {
    if !job.days.is_empty() && !job.days.iter().any(|d| weekday(*d) == now.weekday()) {
        return Decision::Skip(SkipWhy::NotToday);
    }
    // Keyed on the date, not the clock, so a DST repeat of the hour can't print twice.
    if exists || state.printed.get(&job.slug) == Some(&now.date_naive()) {
        return Decision::Done;
    }
    let at = u32::from(job.hour) * 60 + u32::from(job.minute);
    let minute = now.hour() * 60 + now.minute();
    if minute < at {
        return Decision::Wait;
    }
    let on_time = minute < at + ON_TIME_MIN;
    let noon = u32::from(CATCH_UP_UNTIL) * 60;
    // The local date and minute of an instant, to compare with today's press time.
    let local = |t: &DateTime<Utc>| {
        let t = t.with_timezone(&now.timezone());
        (t.date_naive(), t.hour() * 60 + t.minute())
    };
    let today = now.date_naive();
    let failed_today = state
        .last_attempt
        .get(&job.slug)
        .is_some_and(|t| local(t).0 == today && local(t).1 >= at);
    let up_at_press = state.up_since.is_some_and(|t| local(&t) <= (today, at));
    let until = if failed_today || up_at_press {
        noon.max(at + LATE_FOR_MIN)
    } else {
        noon
    };
    if !on_time && minute >= until {
        return Decision::Skip(SkipWhy::Missed { until });
    }
    // A future-dated attempt (clock stepped back) is stale, or it would block retries for hours.
    let recent_failure = state.last_attempt.get(&job.slug).is_some_and(|t| {
        let age = now.with_timezone(&Utc) - *t;
        age >= chrono::Duration::zero() && age < chrono::Duration::minutes(RETRY_EVERY_MIN)
    });
    if recent_failure {
        Decision::Skip(SkipWhy::RetryLater)
    } else {
        Decision::Run
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::TimeZone;

    use super::*;

    const NY: Tz = chrono_tz::America::New_York;
    const NOON: SkipWhy = SkipWhy::Missed { until: 12 * 60 };

    fn job(hour: u8, minute: u8, days: &[Day]) -> Schedule {
        Schedule {
            hour,
            minute,
            days: days.to_vec(),
            slug: "main".into(),
            exe: PathBuf::from("deckle"),
            config: None,
        }
    }

    /// 2026-10-26 is a Monday.
    fn at(h: u32, m: u32) -> DateTime<Tz> {
        NY.with_ymd_and_hms(2026, 10, 26, h, m, 0).unwrap()
    }

    fn morning(now: DateTime<Tz>) -> Decision {
        decide(&job(5, 30, &[]), now, &DaemonState::default(), false)
    }

    fn printed_on(date: NaiveDate) -> DaemonState {
        let mut s = DaemonState::default();
        s.printed.insert("main".into(), date);
        s
    }

    #[test]
    fn before_time_waits() {
        assert_eq!(morning(at(5, 29)), Decision::Wait);
    }

    #[test]
    fn at_time_runs() {
        assert_eq!(morning(at(5, 30)), Decision::Run);
    }

    #[test]
    fn restart_at_9_catches_up() {
        assert_eq!(morning(at(9, 0)), Decision::Run);
    }

    #[test]
    fn restart_after_noon_skips() {
        assert_eq!(morning(at(12, 0)), Decision::Skip(NOON));
    }

    #[test]
    fn afternoon_paper_runs_on_time() {
        let d = decide(&job(14, 0, &[]), at(14, 5), &DaemonState::default(), false);
        assert_eq!(d, Decision::Run);
    }

    #[test]
    fn afternoon_paper_late_skips() {
        let d = decide(&job(14, 0, &[]), at(14, 20), &DaemonState::default(), false);
        assert_eq!(d, Decision::Skip(NOON));
    }

    #[test]
    fn printed_today_is_done() {
        let s = printed_on(at(5, 31).date_naive());
        assert_eq!(
            decide(&job(5, 30, &[]), at(5, 31), &s, false),
            Decision::Done
        );
    }

    #[test]
    fn existing_edition_is_done() {
        let d = decide(&job(5, 30, &[]), at(6, 0), &DaemonState::default(), true);
        assert_eq!(d, Decision::Done);
    }

    #[test]
    fn wrong_day_skips() {
        let d = decide(
            &job(5, 30, &[Day::Sat]),
            at(6, 0),
            &DaemonState::default(),
            false,
        );
        assert_eq!(d, Decision::Skip(SkipWhy::NotToday));
        let d = decide(
            &job(5, 30, &[Day::Mon]),
            at(6, 0),
            &DaemonState::default(),
            false,
        );
        assert_eq!(d, Decision::Run);
    }

    #[test]
    fn failed_run_retries_until_noon() {
        let mut s = DaemonState::default();
        s.last_attempt
            .insert("main".into(), at(5, 30).with_timezone(&Utc));
        let j = job(5, 30, &[]);
        assert_eq!(
            decide(&j, at(5, 40), &s, false),
            Decision::Skip(SkipWhy::RetryLater)
        );
        assert_eq!(decide(&j, at(5, 46), &s, false), Decision::Run);
        assert_eq!(decide(&j, at(12, 5), &s, false), Decision::Skip(NOON));
    }

    /// #39: a retry 15 minutes on is past the on-time window; an afternoon paper used to be
    /// dropped there, and so did one due at 11:45 or later.
    #[test]
    fn a_failed_afternoon_paper_is_retried_for_six_hours() {
        for (h, m) in [(14u32, 0u32), (11, 50)] {
            let j = job(h as u8, m as u8, &[]);
            let mut s = DaemonState::default();
            s.last_attempt
                .insert("main".into(), at(h, m).with_timezone(&Utc));
            let later = |min: i64| at(h, m) + chrono::Duration::minutes(min);
            assert_eq!(
                decide(&j, later(14), &s, false),
                Decision::Skip(SkipWhy::RetryLater)
            );
            assert_eq!(decide(&j, later(15), &s, false), Decision::Run, "{h}:{m}");
            assert_eq!(decide(&j, later(5 * 60), &s, false), Decision::Run);
            let until = (h * 60 + m) + 6 * 60;
            assert_eq!(
                decide(&j, later(6 * 60), &s, false),
                Decision::Skip(SkipWhy::Missed { until })
            );
        }
    }

    /// A failure yesterday doesn't stretch today's window.
    #[test]
    fn yesterdays_failure_is_not_todays() {
        let mut s = DaemonState::default();
        s.last_attempt.insert(
            "main".into(),
            (at(14, 0) - chrono::Duration::days(1)).with_timezone(&Utc),
        );
        assert_eq!(
            decide(&job(14, 0, &[]), at(14, 20), &s, false),
            Decision::Skip(NOON)
        );
    }

    /// #39: another paper's long build held the daemon past this one's on-time window.
    #[test]
    fn a_paper_held_up_by_another_build_still_prints() {
        let s = DaemonState {
            up_since: Some(at(13, 0).with_timezone(&Utc)),
            ..DaemonState::default()
        };
        assert_eq!(
            decide(&job(14, 0, &[]), at(14, 40), &s, false),
            Decision::Run
        );
        // a restart after the press time is still a missed edition, caught up only before noon
        let s = DaemonState {
            up_since: Some(at(14, 30).with_timezone(&Utc)),
            ..DaemonState::default()
        };
        assert_eq!(
            decide(&job(14, 0, &[]), at(14, 40), &s, false),
            Decision::Skip(NOON)
        );
    }

    #[test]
    fn future_dated_attempt_does_not_block_retries() {
        // The clock stepped back (or the RTC was ahead at boot) after the failed attempt.
        let mut s = DaemonState::default();
        s.last_attempt
            .insert("main".into(), at(6, 40).with_timezone(&Utc));
        assert_eq!(
            decide(&job(5, 30, &[]), at(5, 40), &s, false),
            Decision::Run
        );
    }

    #[test]
    fn daemon_restart_inside_the_minute_prints_once() {
        let now = NY.with_ymd_and_hms(2026, 10, 26, 5, 30, 30).unwrap();
        let s = printed_on(now.date_naive());
        assert_eq!(decide(&job(5, 30, &[]), now, &s, false), Decision::Done);
    }

    #[test]
    fn dst_fall_back_does_not_reprint() {
        // 2026-11-01: 01:30 happens twice (EDT, then EST).
        let second = NY.with_ymd_and_hms(2026, 11, 1, 1, 30, 0).latest().unwrap();
        let first = NY
            .with_ymd_and_hms(2026, 11, 1, 1, 30, 0)
            .earliest()
            .unwrap();
        assert!(second > first);
        let s = printed_on(first.date_naive());
        assert_eq!(decide(&job(1, 30, &[]), second, &s, false), Decision::Done);
    }

    #[test]
    fn state_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deckle/daemon.json");
        let mut s = printed_on(NaiveDate::from_ymd_opt(2026, 10, 26).unwrap());
        s.last_attempt
            .insert("main".into(), at(5, 30).with_timezone(&Utc));
        s.save(&path).unwrap();
        assert_eq!(DaemonState::load(&path), s);
    }

    #[test]
    fn corrupt_state_loads_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.json");
        assert_eq!(DaemonState::load(&path), DaemonState::default());
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(DaemonState::load(&path), DaemonState::default());
    }
}
