// SPDX-License-Identifier: GPL-3.0-or-later
//! Books in the Inbox (save-to-paper design §10): each one is prepared (or, for a KFX,
//! copied as it is) into the outbox, which `deckle digest push`/`watch` finishes for the Kindle
//! that takes it and delivers. `deckle-digest` finds and moves the files; this is the
//! conversion step it can't do.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use deckle_core::deliver::{Target, device_filename};
use deckle_core::pipeline::{KindleConverter, RunOptions, XRayMode, prepare};
use deckle_core::queue::Queue;
use deckle_digest::inbox::{ScanReport, Skip, scan_for_kindles};
use deckle_digest::reading::ReadingQueue;

/// Puts a book (not a KFX) into the outbox, meant for the Kindle whose id is given (else for
/// any); the real one is [`pipeline`].
pub(crate) type Convert<'a> = dyn FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip> + 'a;

/// Scans `dir`: articles into `reading`, books into `outbox` through `convert`. A book in a
/// subfolder named after one of `kindles` ((name, id)) is meant for that Kindle.
pub(crate) fn scan(
    dir: &Path,
    reading: &ReadingQueue,
    outbox: &Queue,
    now: SystemTime,
    kindles: &[(String, String)],
    convert: &mut Convert,
) -> ScanReport {
    scan_for_kindles(dir, reading, now, kindles, &mut |book, owner| {
        send_later(book, outbox, owner, convert)
    })
}

/// Adds one book to the outbox: a KFX as it is, anything else converted first.
fn send_later(
    book: &Path,
    outbox: &Queue,
    owner: Option<&str>,
    convert: &mut Convert,
) -> Result<(), Skip> {
    let retry = |e: std::io::Error| Skip::Retry(format!("outbox: {e}"));
    let is_kfx = book
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("kfx"));
    if is_kfx {
        // The outbox only holds `*.kfx`, so `Book.KFX` is queued as `Book.kfx`.
        let stem = book.file_stem().unwrap_or_default().to_string_lossy();
        outbox
            .add_for(book, &format!("{stem}.kfx"), None, owner)
            .map_err(retry)?;
        return Ok(());
    }
    convert(book, outbox, owner)
}

/// The `deckle run` pipeline up to the KPF, queued as a prepared book named like `deckle run`
/// names it. At push it gets the cover rule's choice for that Kindle, X-Ray and Word Wise at
/// the default level (device-aware build §4.5), by `kindle_converter` (the caller's
/// `converter()`; its error makes every book wait). A book that needs Kindle Previewer (fixed
/// layout, or the setting picks one that won't start) waits in the Inbox until it can be used.
pub(crate) fn pipeline(
    kindle_converter: Result<KindleConverter, String>,
) -> impl FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip> {
    pipeline_with(None, kindle_converter)
}

/// [`pipeline`] with Kindle Previewer at `previewer` (else found as `deckle run` finds it).
pub(crate) fn pipeline_with(
    previewer: Option<PathBuf>,
    kindle_converter: Result<KindleConverter, String>,
) -> impl FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip> {
    move |book, outbox, owner| {
        let kindle_converter = kindle_converter
            .clone()
            .map_err(|e| Skip::Retry(format!("can't convert books yet: {e}")))?;
        let opts = RunOptions {
            kindle_converter,
            recaps: None,
            preset: None,
            cover: Default::default(),
            cde_type: deckle_kfx::convert::CdeType::Pdoc,
            cde_override: None,
            amazon_match: false,
            generated_cover: Some(None),
            metadata_fill: false,
            typography: false,
            popup_notes: false,
            verified_real_asin: false,
            asin: None,
            pages: None,
            // `prepare` delivers nothing: the Kindle is known at push.
            target: Target::Folder(std::env::temp_dir()),
            previewer: previewer.clone(),
            keep_work_dir: false,
            xray: XRayMode::Auto,
            llm: None,
            wikipedia: false,
            word_wise: Some(Default::default()),
            replaces: Vec::new(),
            originals: None,
        };
        let mut prepared = prepare(book, &opts, &mut |_| {}).map_err(|mut r| {
            crate::converter_notes(&mut r, &opts);
            let e = r.error.unwrap_or_else(|| "not converted".into());
            match crate::waits_for_previewer(&e) {
                Some(why) => Skip::Retry(format!("can't convert books yet: {why}")),
                None => Skip::Unreadable(e),
            }
        })?;
        crate::converter_notes(&mut prepared.report, &opts);
        let name = device_filename(&prepared.report.info);
        outbox
            .add_prepared_owned(&prepared, &name, None, owner)
            .map_err(|e| match e.kind() {
                // the book converted but can't build even for a folder
                std::io::ErrorKind::InvalidData => Skip::Unreadable(e.to_string()),
                _ => Skip::Retry(format!("outbox: {e}")),
            })?;
        Ok(())
    }
}

/// `kindle` for each book, after a copy for a Kobo or a PocketBook when `kobo` is their outbox
/// (other readers design §8): imported and cleaned, which needs no Previewer. When the Kindle's
/// copy has to wait (for Previewer) and `kindle_in_use` (Deckle has seen a Kindle), the book
/// stays in the Inbox with a hidden marker, so a later scan makes only the Kindle's copy (#37);
/// with no Kindle on record it leaves with the e-reader's copy alone. A book the Kindle's
/// conversion refuses after the e-reader's copy is written also leaves the Inbox (not to
/// `Unreadable/`), and the refusal is said.
pub(crate) fn with_readers(
    kobo: Option<Queue>,
    kindle_in_use: bool,
    mut kindle: impl FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip>,
) -> impl FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip> {
    move |book, outbox, owner| {
        let Some(k) = &kobo else {
            return kindle(book, outbox, owner);
        };
        let marker = ereader_marker(book);
        let stamp = file_stamp(book);
        let done = stamp.is_some() && std::fs::read_to_string(&marker).ok() == stamp;
        if !done {
            write_ereader_copy(book, k)?;
        }
        match kindle(book, outbox, owner) {
            Err(Skip::Retry(why)) if kindle_in_use => {
                if let Some(s) = &stamp {
                    let _ = std::fs::write(&marker, s);
                }
                Err(Skip::Retry(format!(
                    "the e-reader copy is queued; the Kindle copy waits: {why}"
                )))
            }
            other => {
                let _ = std::fs::remove_file(&marker);
                match other {
                    Err(Skip::Retry(_)) => Ok(()),
                    Err(Skip::Unreadable(why)) => {
                        eprintln!("inbox: {}: no Kindle copy: {why}", book.display());
                        Ok(())
                    }
                    other => other,
                }
            }
        }
    }
}

/// `.<name>.ereader` beside `book`: its e-reader copy was queued while its Kindle copy waits.
fn ereader_marker(book: &Path) -> PathBuf {
    let name = book.file_name().unwrap_or_default().to_string_lossy();
    book.with_file_name(format!(".{name}.ereader"))
}

/// The book's size and modified time, so a different file under the same name isn't taken as
/// already copied.
fn file_stamp(book: &Path) -> Option<String> {
    let m = std::fs::metadata(book).ok()?;
    let modified = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(format!("{} {}", m.len(), modified.as_nanos()))
}

/// The Kobo or PocketBook copy of `book`, into the e-reader outbox `k`.
fn write_ereader_copy(book: &Path, k: &Queue) -> Result<(), Skip> {
    {
        // The Kindle copy's X-Ray options: the heuristic, no LLM or Wikipedia, so no recaps.
        let opts = deckle_core::reader::BookOptions {
            whos_who: Some(Default::default()),
            recaps: None,
        };
        let bytes = deckle_core::reader::book_epub(book, &opts).map_err(Skip::Unreadable)?;
        let stem = book.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{}.epub", deckle_core::deliver::sanitize(&stem));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&k.dir)?;
            let tmp = k.dir.join(format!("{name}.part"));
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, k.dir.join(&name))
        };
        write().map_err(|e| Skip::Retry(format!("e-reader outbox: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Setup {
        _tmp: tempfile::TempDir,
        inbox: PathBuf,
        reading: ReadingQueue,
        outbox: Queue,
    }

    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let inbox = tmp.path().join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        Setup {
            reading: ReadingQueue::new(tmp.path().join("reading.jsonl")),
            outbox: Queue::new(tmp.path().join("outbox")),
            inbox,
            _tmp: tmp,
        }
    }

    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_secs(60)
    }

    /// Stands in for Previewer: queues `<stem>.kfx` and counts its calls.
    fn fake(
        calls: &mut Vec<PathBuf>,
    ) -> impl FnMut(&Path, &Queue, Option<&str>) -> Result<(), Skip> + '_ {
        |book, outbox, _| {
            calls.push(book.to_path_buf());
            let stem = book.file_stem().unwrap().to_string_lossy().into_owned();
            let work = tempfile::tempdir().unwrap();
            let kfx = work.path().join("book.kfx");
            std::fs::write(&kfx, b"converted").unwrap();
            outbox.add(&kfx, &format!("{stem}.kfx"), None).unwrap();
            Ok(())
        }
    }

    fn names(q: &Queue) -> Vec<String> {
        q.pending()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_book_in_a_kindles_folder_is_queued_for_that_kindle() {
        let s = setup();
        let mom = s.inbox.join("Mom's Kindle");
        std::fs::create_dir_all(&mom).unwrap();
        std::fs::write(mom.join("Ready.kfx"), b"KFX").unwrap();
        std::fs::write(mom.join("Dune.epub"), b"epub").unwrap();
        let kindles = [("Mom's Kindle".to_owned(), "G000AAAA".to_owned())];
        let mut owners = Vec::new();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &kindles,
            &mut |book: &Path, outbox: &Queue, owner: Option<&str>| {
                owners.push(owner.map(str::to_owned));
                let kfx = book.with_extension("built");
                std::fs::write(&kfx, b"converted").unwrap();
                outbox.add_for(&kfx, "Dune.kfx", None, owner).unwrap();
                Ok(())
            },
        );
        assert_eq!(r.sent.len(), 2, "{:?}", r.retry);
        assert_eq!(owners, [Some("G000AAAA".to_owned())]);
        for entry in s.outbox.pending() {
            assert_eq!(
                Queue::owner(&entry).as_deref(),
                Some("G000AAAA"),
                "{entry:?}"
            );
        }
        assert_eq!(names(&s.outbox), ["Dune.kfx", "Ready.kfx"]);
    }

    #[test]
    fn an_epub_is_converted_into_the_outbox_in_one_scan() {
        let s = setup();
        std::fs::write(s.inbox.join("Dune.epub"), b"epub").unwrap();
        std::fs::write(s.inbox.join("Notes.docx"), b"docx").unwrap();
        let mut calls = Vec::new();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        assert_eq!(calls.len(), 2);
        assert_eq!(r.sent.len(), 2, "{:?} {:?}", r.unreadable, r.retry);
        assert_eq!(names(&s.outbox), ["Dune.kfx", "Notes.kfx"]);
        assert!(s.inbox.join("Sent/Dune.epub").exists());
        assert!(s.inbox.join("Sent/Notes.docx").exists());
        assert!(!s.inbox.join("Dune.epub").exists());
    }

    #[test]
    fn a_kfx_is_queued_as_it_is() {
        let s = setup();
        std::fs::write(s.inbox.join("Ready.KFX"), b"KFX bytes").unwrap();
        let mut calls = Vec::new();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        assert!(calls.is_empty(), "no conversion for a KFX");
        assert_eq!(r.sent.len(), 1);
        assert_eq!(names(&s.outbox), ["Ready.kfx"]);
        assert_eq!(std::fs::read(&s.outbox.pending()[0]).unwrap(), b"KFX bytes");
        assert!(s.inbox.join("Sent/Ready.KFX").exists());
    }

    #[test]
    fn a_failed_conversion_goes_to_unreadable_with_the_reason() {
        let s = setup();
        std::fs::write(s.inbox.join("Broken.epub"), b"junk").unwrap();
        let mut failing = |_: &Path, _: &Queue, _: Option<&str>| -> Result<(), Skip> {
            Err(Skip::Unreadable("inspect: not a zip".into()))
        };
        let r = scan(&s.inbox, &s.reading, &s.outbox, later(), &[], &mut failing);
        assert!(r.sent.is_empty());
        assert!(s.outbox.pending().is_empty());
        assert!(s.inbox.join("Unreadable/Broken.epub").exists());
        let why = std::fs::read_to_string(s.inbox.join("Unreadable/Broken.epub.txt")).unwrap();
        assert_eq!(why, "inspect: not a zip\n");
    }

    #[test]
    fn a_kindle_copy_that_has_to_wait_is_retried_without_a_second_ereader_copy() {
        // #37: the Kobo's copy is written once; the book stays until the Kindle's is made
        let s = setup();
        let kobo = Queue::new(s._tmp.path().join("epub-outbox"));
        let book = s.inbox.join("Book.epub");
        std::fs::copy(deckle_kfx::fixtures::path("deckle-mini.epub"), &book).unwrap();
        let mut tries = 0;
        let kindle = |_: &Path, _: &Queue, _: Option<&str>| -> Result<(), Skip> {
            tries += 1;
            if tries == 1 {
                Err(Skip::Retry("Kindle Previewer not found".into()))
            } else {
                Ok(())
            }
        };
        let mut convert = with_readers(Some(kobo.clone()), true, kindle);
        let r = scan(&s.inbox, &s.reading, &s.outbox, later(), &[], &mut convert);
        assert_eq!(r.retry.len(), 1, "{r:?}");
        assert!(r.retry[0].1.contains("Kindle"), "{}", r.retry[0].1);
        assert!(book.exists(), "the book waits for its Kindle copy");
        let copy = kobo.dir.join("Book.epub");
        assert!(copy.exists());
        // the Kobo takes its copy; the next scan makes only the Kindle's
        std::fs::remove_file(&copy).unwrap();
        let r = scan(&s.inbox, &s.reading, &s.outbox, later(), &[], &mut convert);
        assert_eq!(r.sent.len(), 1, "{r:?}");
        assert!(!copy.exists(), "the e-reader copy isn't written twice");
        assert!(s.inbox.join("Sent/Book.epub").exists());
        let left: Vec<_> = std::fs::read_dir(&s.inbox)
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().unwrap().is_file())
            .map(|e| e.file_name())
            .collect();
        assert!(left.is_empty(), "no marker is left behind: {left:?}");
    }

    #[test]
    fn with_no_kindle_on_record_an_ereader_book_is_sent_without_waiting() {
        let s = setup();
        let kobo = Queue::new(s._tmp.path().join("epub-outbox"));
        std::fs::copy(
            deckle_kfx::fixtures::path("deckle-mini.epub"),
            s.inbox.join("Book.epub"),
        )
        .unwrap();
        let kindle = |_: &Path, _: &Queue, _: Option<&str>| -> Result<(), Skip> {
            Err(Skip::Retry("Kindle Previewer not found".into()))
        };
        let mut convert = with_readers(Some(kobo.clone()), false, kindle);
        let r = scan(&s.inbox, &s.reading, &s.outbox, later(), &[], &mut convert);
        assert_eq!(r.sent.len(), 1, "{r:?}");
        assert!(kobo.dir.join("Book.epub").exists());
    }

    #[test]
    fn without_previewer_a_book_waits_in_the_inbox() {
        let s = setup();
        std::fs::write(s.inbox.join("Later.epub"), b"epub").unwrap();
        let mut missing = |_: &Path, _: &Queue, _: Option<&str>| -> Result<(), Skip> {
            Err(Skip::Retry("Kindle Previewer not found".into()))
        };
        let r = scan(&s.inbox, &s.reading, &s.outbox, later(), &[], &mut missing);
        assert_eq!(r.retry.len(), 1);
        assert!(s.inbox.join("Later.epub").exists());
        assert!(s.outbox.pending().is_empty());
    }

    #[test]
    fn a_fresh_book_waits_for_the_next_scan() {
        let s = setup();
        std::fs::write(s.inbox.join("Copying.epub"), b"epub").unwrap();
        let mut calls = Vec::new();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            SystemTime::now(),
            &[],
            &mut fake(&mut calls),
        );
        assert!(calls.is_empty());
        assert!(r.sent.is_empty());
        assert!(s.inbox.join("Copying.epub").exists());
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        assert_eq!(r.sent.len(), 1);
    }

    #[test]
    fn articles_still_go_to_your_reading() {
        let s = setup();
        std::fs::write(
            s.inbox.join("link.url"),
            "[InternetShortcut]\nURL=https://ex.com/a\n",
        )
        .unwrap();
        std::fs::write(s.inbox.join("Book.epub"), b"epub").unwrap();
        let mut calls = Vec::new();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        assert_eq!(r.queued, 1);
        assert_eq!(r.sent.len(), 1);
        assert!(s.inbox.join("Saved/link.url").exists());
        assert_eq!(s.reading.load()[0].url.as_deref(), Some("https://ex.com/a"));
        assert_eq!(names(&s.outbox), ["Book.kfx"]);
    }

    /// The e-reader's copy is written; a Kindle conversion that refuses the book doesn't move
    /// it to `Unreadable/`: it leaves the Inbox like any book the e-reader took, whether or not
    /// a Kindle is on record (unlike a Kindle copy that waits, which holds the book for #37).
    #[test]
    fn a_book_the_e_reader_took_is_not_unreadable_when_the_kindle_copy_is_refused() {
        for kindle_in_use in [true, false] {
            let s = setup();
            std::fs::copy(
                deckle_kfx::fixtures::kfxgen("sources/links.epub"),
                s.inbox.join("Links.epub"),
            )
            .unwrap();
            let kobo = Queue::new(s._tmp.path().join("outbox-epub"));
            let refused = |_: &Path, _: &Queue, _: Option<&str>| -> Result<(), Skip> {
                Err(Skip::Unreadable(
                    "convert: OEBPS/c0.xhtml: math cannot be converted".into(),
                ))
            };
            let r = scan(
                &s.inbox,
                &s.reading,
                &s.outbox,
                later(),
                &[],
                &mut with_readers(Some(kobo.clone()), kindle_in_use, refused),
            );
            assert!(
                r.unreadable.is_empty(),
                "{kindle_in_use}: {:?}",
                r.unreadable
            );
            assert_eq!(r.sent.len(), 1, "{kindle_in_use}: {r:?}");
            assert!(!s.inbox.join("Unreadable").exists());
            assert!(!s.inbox.join("Links.epub").exists());
            assert!(!s.inbox.join(".Links.epub.ereader").exists());
            assert!(kobo.dir.join("Links.epub").is_file());
            assert!(s.outbox.pending().is_empty());
        }
    }

    /// Without Previewer a reflowable book goes to the built-in converter and is queued as
    /// `book.kfx`; a fixed-layout book still waits in the Inbox for Previewer.
    #[test]
    fn without_previewer_the_built_in_converter_queues_a_book_and_fixed_layout_waits() {
        let s = setup();
        std::fs::copy(
            deckle_kfx::fixtures::kfxgen("sources/links.epub"),
            s.inbox.join("Links.epub"),
        )
        .unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/comic/fixed-layout-rtl.epub"),
            s.inbox.join("Comic.epub"),
        )
        .unwrap();
        let missing = s._tmp.path().join("no-previewer");
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut pipeline_with(Some(missing), Ok(KindleConverter::Previewer)),
        );
        assert_eq!(r.sent.len(), 1, "{:?} {:?}", r.unreadable, r.retry);
        assert!(r.unreadable.is_empty(), "{:?}", r.unreadable);
        let [(file, why)] = r.retry.as_slice() else {
            panic!("{:?}", r.retry);
        };
        assert!(file.ends_with("Comic.epub"), "{file:?}");
        assert!(
            why.starts_with("can't convert books yet: Kindle Previewer is not installed"),
            "{why}"
        );
        assert!(s.inbox.join("Comic.epub").exists());
        let entry = &s.outbox.pending()[0];
        assert!(entry.join("book.kfx").is_file(), "{entry:?}");
    }

    /// Device-aware build §4.5: an Inbox book is queued up to the KPF, asking for X-Ray and
    /// Word Wise, and finished at push for the Kindle that takes it.
    #[test]
    #[cfg(unix)]
    fn a_book_is_queued_prepared_asking_for_xray_and_word_wise() {
        let s = setup();
        std::fs::copy(
            deckle_kfx::fixtures::path("deckle-mini.epub"),
            s.inbox.join("Mini.epub"),
        )
        .unwrap();
        let r = scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut pipeline_with(
                Some(crate::tests::fake_previewer()),
                Ok(KindleConverter::Previewer),
            ),
        );
        assert_eq!(r.sent.len(), 1, "{:?} {:?}", r.unreadable, r.retry);
        assert_eq!(
            names(&s.outbox),
            ["Testwright, Jane - Deckle Mini Fixture.book"]
        );
        let entry = &s.outbox.pending()[0];
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(entry.join("prepared.json")).unwrap()).unwrap();
        assert_eq!(json["wishes"]["xray"], "auto");
        assert_eq!(json["wishes"]["word_wise"], 5);
        assert_eq!(json["wishes"]["cde_override"], serde_json::Value::Null);

        let kindle = s._tmp.path().join("kindle");
        let flushed = s
            .outbox
            .flush(&Target::Folder(kindle.clone()), None)
            .unwrap();
        assert_eq!(
            flushed.delivered,
            [kindle.join("Testwright, Jane - Deckle Mini Fixture.kfx")]
        );
    }

    #[test]
    fn with_no_kindle_the_book_stays_queued_for_push() {
        // Scanning never delivers: the book waits in the outbox until a push or watch finds
        // a Kindle, which then flushes it like the edition.
        let s = setup();
        std::fs::write(s.inbox.join("Queued.epub"), b"epub").unwrap();
        let mut calls = Vec::new();
        scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        scan(
            &s.inbox,
            &s.reading,
            &s.outbox,
            later(),
            &[],
            &mut fake(&mut calls),
        );
        assert_eq!(names(&s.outbox), ["Queued.kfx"]);
        let kindle = s._tmp.path().join("kindle");
        std::fs::create_dir_all(&kindle).unwrap();
        let flushed = s
            .outbox
            .flush(&Target::Folder(kindle.clone()), None)
            .unwrap();
        assert_eq!(flushed.delivered.len(), 1);
        assert!(kindle.join("Queued.kfx").exists());
        assert!(s.outbox.pending().is_empty());
    }
}
