//! A panic in a decoder or parser Deckle calls, caught and not printed.

use std::cell::Cell;
use std::panic::{self, UnwindSafe};
use std::sync::Once;

thread_local! {
    /// Set while [`quietly`] runs on this thread: a panic here is caught and reported as an
    /// error, so the panic hook stays silent.
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// `f`, with a panic caught and not printed; the error is `"{what} failed: {message}"`.
///
/// The app shows the last lines of a Daily run's stderr as its log, so a panic Deckle catches
/// must not print there. The global hook is replaced once, by one that stays silent on a thread
/// inside `quietly` and passes every other panic to the hook it replaced. Swapping the hook
/// around each call instead would race with other threads doing the same at once. A hook set
/// later by anyone else replaces this one, and caught panics then print again.
///
/// So that a bug can still be found, the message travels in the error: the payload text alone,
/// on one line, cut to 200 characters. The file and line, which name the dependency's path on
/// this machine, stay out. A payload that is not text gives `"{what} failed"`.
pub fn quietly<T>(what: &str, f: impl FnOnce() -> T + UnwindSafe) -> Result<T, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.with(Cell::get) {
                previous(info);
            }
        }));
    });
    let was = QUIET.with(|q| q.replace(true));
    let result = panic::catch_unwind(f);
    QUIET.with(|q| q.set(was));
    result.map_err(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        let Some(message) = message else {
            return format!("{what} failed");
        };
        // One line, and at most 200 characters: a message that quotes the file must not fill
        // the Daily's log.
        let mut text = message.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > 200 {
            text = text.chars().take(199).chain(['…']).collect();
        }
        format!("{what} failed: {text}")
    })
}
