// SPDX-License-Identifier: GPL-3.0-only
//! A time limit on one conversion: [`with_deadline`] sets it for the calling thread, and the
//! loops a book controls call [`check`] (or [`check_now`]), which fail with [`TimedOut`] once it
//! has passed. With no deadline set a check costs one thread-local read and changes nothing.
//!
//! Once a check has seen the deadline pass, every later check on the thread fails at once, so
//! a [`TimedOut`] that some caller reads as an ordinary failure and passes over is raised again
//! by the next check; `read_book`, `convert` and `generate` check once more before they return.
//!
//! Nothing in the conversion starts a thread, so the deadline reaches all of its work.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// The deadline [`with_deadline`] set has passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TimedOut;

#[derive(Clone, Copy)]
struct State {
    deadline: Option<Instant>,
    /// Calls to [`check`] since the clock was last read, wrapping at 256.
    calls: u8,
    /// A check has seen the deadline pass.
    passed: bool,
}

const NONE: State = State {
    deadline: None,
    calls: 0,
    passed: false,
};

thread_local! {
    static STATE: Cell<State> = const { Cell::new(NONE) };
}

/// `f`, run with a deadline `d` from now on this thread; the deadline before (or none) is back
/// when `f` returns or unwinds. A `d` too large for the clock sets none.
///
/// Nested, the earlier of the two deadlines holds inside, and a stop either has seen holds on
/// both sides: a stop seen inside ends the outer run too. Past the outermost call nothing is
/// kept, so the next conversion on the thread starts clear.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the entry point that runs a conversion on its own thread calls it"
    )
)]
pub(crate) fn with_deadline<T>(d: Duration, f: impl FnOnce() -> T) -> T {
    struct Restore(State);
    impl Drop for Restore {
        fn drop(&mut self) {
            STATE.with(|s| {
                let mut outer = self.0;
                if outer.deadline.is_some() {
                    outer.passed |= s.get().passed;
                }
                s.set(outer);
            });
        }
    }
    let outer = STATE.with(Cell::get);
    let own = Instant::now().checked_add(d);
    let state = State {
        deadline: match (outer.deadline, own) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        },
        passed: outer.passed,
        ..NONE
    };
    let _restore = Restore(STATE.with(|s| s.replace(state)));
    f()
}

/// [`TimedOut`] once the deadline has passed: for a loop over small pieces of work (an element,
/// 64 bytes of a file), it reads the clock once every 256 calls.
pub(crate) fn check() -> Result<(), TimedOut> {
    STATE.with(|s| {
        let mut state = s.get();
        let Some(deadline) = state.deadline else {
            return Ok(());
        };
        state.calls = state.calls.wrapping_add(1);
        if state.calls == 0 {
            state.passed |= Instant::now() >= deadline;
        }
        s.set(state);
        if state.passed { Err(TimedOut) } else { Ok(()) }
    })
}

/// [`check`], reading the clock on every call: for a loop whose pieces each take a millisecond
/// or more (a file, a picture, a font, a chapter), where 256 of them could run for minutes.
pub(crate) fn check_now() -> Result<(), TimedOut> {
    STATE.with(|s| {
        let mut state = s.get();
        let Some(deadline) = state.deadline else {
            return Ok(());
        };
        state.passed |= Instant::now() >= deadline;
        s.set(state);
        if state.passed { Err(TimedOut) } else { Ok(()) }
    })
}

/// A check has seen the deadline pass: for a caller that reads an error raised by a check it
/// cannot tell from another (the selector matching stops as its own limit stops it).
pub(crate) fn passed() -> bool {
    STATE.with(|s| s.get().passed)
}

#[cfg(test)]
mod shapes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_deadline_a_check_never_fails() {
        for _ in 0..1_000 {
            assert_eq!(check(), Ok(()));
            assert_eq!(check_now(), Ok(()));
        }
    }

    #[test]
    fn a_check_fails_once_the_deadline_passes_and_from_then_on() {
        with_deadline(Duration::from_millis(20), || {
            assert_eq!(check_now(), Ok(()));
            std::thread::sleep(Duration::from_millis(30));
            // `check` reads the clock within 256 calls.
            assert!((0..256).any(|_| check().is_err()));
            assert_eq!(check(), Err(TimedOut));
            assert_eq!(check_now(), Err(TimedOut));
        });
        // The deadline goes with `with_deadline`.
        assert_eq!(check(), Ok(()));
        assert_eq!(check_now(), Ok(()));
    }

    #[test]
    fn a_nested_deadline_keeps_the_earlier_of_the_two() {
        for inner in [Duration::from_secs(3_600), Duration::MAX] {
            with_deadline(Duration::ZERO, || {
                with_deadline(inner, || assert_eq!(check_now(), Err(TimedOut)));
            });
        }
        with_deadline(Duration::from_secs(3_600), || {
            with_deadline(Duration::ZERO, || assert_eq!(check_now(), Err(TimedOut)));
        });
    }

    #[test]
    fn a_stop_seen_inside_a_nested_deadline_stays_seen_outside_it() {
        with_deadline(Duration::from_secs(3_600), || {
            with_deadline(Duration::ZERO, || assert_eq!(check_now(), Err(TimedOut)));
            assert!(passed());
            assert_eq!(check(), Err(TimedOut));
            assert_eq!(check_now(), Err(TimedOut));
        });
        // And one seen outside is seen inside, by a `check` that reads no clock.
        with_deadline(Duration::ZERO, || {
            assert_eq!(check_now(), Err(TimedOut));
            with_deadline(Duration::from_secs(3_600), || {
                assert!(passed());
                assert_eq!(check(), Err(TimedOut));
            });
        });
        // Not past the outermost: the next conversion on the thread starts clear.
        assert!(!passed());
        assert_eq!(check_now(), Ok(()));
    }

    #[test]
    fn the_deadline_before_is_back_after_a_nested_one_and_after_a_panic() {
        with_deadline(Duration::from_secs(3_600), || {
            // Passed, but no check saw it.
            with_deadline(Duration::ZERO, || ());
            assert_eq!(check_now(), Ok(()));
            let unwound = std::panic::catch_unwind(|| {
                with_deadline(Duration::ZERO, || panic!("stop"));
            });
            assert!(unwound.is_err());
            assert_eq!(check_now(), Ok(()));
        });
        with_deadline(Duration::MAX, || assert_eq!(check_now(), Ok(())));
    }
}
