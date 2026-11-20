// SPDX-License-Identifier: GPL-3.0-or-later
//! All integration tests in one binary: one link instead of one per file.

mod accessibility;
mod backup;
mod bind;
mod cli;
mod converter;
mod cookbook;
#[cfg(unix)]
mod cookbook_delivery;
mod daemon;
mod export;
mod fb2;
mod highlights;
mod interests;
mod kfx_anchors;
#[cfg(unix)]
mod kindles;
mod kobo;
mod koreader;
#[cfg(unix)]
mod learn;
mod lint;
mod markdown;
mod mobi;
mod morgue;
mod odt;
mod own_books;
#[cfg(unix)]
mod papers;
mod pocketbook;
mod press;
mod puzzle;
mod puzzle_book;
mod reader_server;
mod readership;
mod remarkable;
mod rtf;
mod search;
mod series;
mod shelf;
mod upgrade;
mod words;

mod press_worker;

/// A Kindle Previewer that is there but won't start (a file that isn't a program), in `dir`.
/// The default setting still picks it, so nothing is converted for a Kindle; a missing
/// Previewer would leave a reflowable book to the built-in converter instead.
pub(crate) fn previewer_that_wont_start(dir: &std::path::Path) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let p = dir.join("not-a-previewer");
    std::fs::write(&p, b"not a program").unwrap();
    p
}
