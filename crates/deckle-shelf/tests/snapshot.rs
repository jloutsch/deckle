// SPDX-License-Identifier: GPL-3.0-or-later
//! Taking a snapshot of a Kindle's shelf (shelf design §4).

use std::path::Path;

use chrono::{DateTime, Duration, TimeZone, Utc};
use deckle_core::inventory::DeviceBook;
use deckle_core::vocab::VocabFiles;
use deckle_digest::shelf::store::{KindleSnapshot, Shelf};
use deckle_library::{Library, Metadata, SendRecord, Sidecar};
use deckle_shelf::{Read, books, record, snapshot, words};
use rusqlite::Connection;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 22, 12, 0, 0).unwrap()
}

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(rel),
    )
    .unwrap()
}

fn book(file: &str, title: Option<&str>, yjf: Option<Vec<u8>>) -> DeviceBook {
    DeviceBook {
        file: file.into(),
        format: "kfx".into(),
        title: title.map(str::to_owned),
        yjf,
        ..Default::default()
    }
}

fn read_of(books: Vec<DeviceBook>) -> Read {
    Read {
        books,
        skipped: 0,
        clippings: None,
        vocab: None,
        clippings_failed: false,
        vocab_failed: false,
        previous: None,
    }
}

/// A library holding one book whose send to `mtp:K` named `Odd.kfx` and ended at 5000.
fn library_with_send(root: &Path) -> Library {
    let dir = root.join("Author - Library Title");
    std::fs::create_dir_all(&dir).unwrap();
    let sidecar = Sidecar {
        schema: 1,
        asin: "B0LIBRDECK".into(),
        metadata: Metadata {
            title: "Library Title".into(),
            authors: vec!["Ada Author".into()],
            ..Default::default()
        },
        sends: vec![SendRecord {
            device: "mtp:K".into(),
            file: "Odd.kfx".into(),
            end: Some(5000),
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(
        dir.join("deckle.json"),
        serde_json::to_vec(&sidecar).unwrap(),
    )
    .unwrap();
    Library::new(root)
}

#[test]
fn books_get_titles_and_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = library_with_send(tmp.path());
    let yjf = fixture("yjf/book.yjf");
    let books = vec![
        book("Kept.kfx", Some("From The KFX"), Some(yjf.clone())),
        book("Odd.kfx", None, Some(yjf.clone())),
        book("Walden_B0ABCDEFGH.kfx", None, Some(yjf.clone())),
        book("NoPosition.kfx", Some("Unread"), None),
        book(
            "Corrupt.kfx",
            Some("Corrupt Book"),
            Some(b"nonsense".to_vec()),
        ),
    ];
    let (snap, errors) = snapshot(read_of(books), "Scribe", "mtp:K", Some(&lib), now());
    let by = |t: &str| snap.books.iter().find(|b| b.title == t);
    assert_eq!(by("From The KFX").unwrap().last, Some(54797));
    let odd = by("Library Title").expect("a library match supplies the title");
    assert_eq!(odd.end, Some(5000), "and the send's end");
    assert_eq!(by("Walden").unwrap().file, "Walden_B0ABCDEFGH.kfx");
    assert_eq!(
        snap.books.len(),
        3,
        "no position and a corrupt one are left out"
    );
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("Corrupt"), "{errors:?}");
    assert_eq!(snap.name, "Scribe");
    assert!(snap.seen.starts_with("2026-10-22"));
    let b = by("From The KFX").unwrap();
    assert_eq!((b.words_read, b.wpm.len()), (Some(9519), 4));
}

#[test]
fn titles_from_file_names() {
    for (file, want) in [
        ("Walden_B0ABCDEFGH.kfx", Some("Walden")),
        ("Walden-B0ABCDEFGH.kfx", Some("Walden")),
        ("Walden_EBOK.kfx", Some("Walden")),
        ("Walden_PDOC.kfx", Some("Walden")),
        ("Sub/Plain Name.kfx", Some("Plain Name")),
        (
            "Gosselin, Collin and Kingsley Baker, Allie - In the Shadow of Eight.kfx",
            Some("In the Shadow of Eight"),
        ),
        (
            "Devil Wears Prada, The - Lauren Weisberger.kfx",
            Some("Devil Wears Prada, The"),
        ),
        (
            "The Total Money Makeover (Dave Ramsey) (Z-Library)_5R5DBGF3VMJXRLJMLR2YOGTDMBMSLCBQ.azw3",
            Some("The Total Money Makeover (Dave Ramsey)"),
        ),
        (
            "Linux Basics for Hackers Getting Started with N... (Z-Library)_L555K6JG7DQMKPSNIVDYBRR33MV5MFWM.azw3",
            Some("Linux Basics for Hackers Getting Started with N..."),
        ),
        ("The Woman in Me_B0BL1LWW6H.azw3", Some("The Woman in Me")),
        (
            "Spare - Prince Harry, The Duke Of Sussex.mobi",
            Some("Spare - Prince Harry, The Duke Of Sussex"),
        ),
        ("B0ABCDEFGH_EBOK.kfx", None),
        ("B0ABCDEFGH.kfx", None),
        (".kfx", None),
        ("_EBOK.kfx", None),
    ] {
        assert_eq!(books::title_from_file(file).as_deref(), want, "{file}");
    }
}

#[test]
fn in_progress_counts_only_recent_unfinished_books() {
    let day = |days: i64| {
        Some(
            (now() - Duration::days(days))
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
        )
    };
    let b = |title: &str, days: i64, pct: i64| deckle_digest::shelf::store::BookSnap {
        title: title.into(),
        last: Some(pct),
        end: Some(100),
        last_read: day(days),
        ..Default::default()
    };
    let snap = KindleSnapshot {
        books: vec![
            b("recent", 3, 40),
            b("old", 200, 40),
            b("done", 3, 99),
            b("edge", 60, 10),
            b("past", 61, 10),
        ],
        ..Default::default()
    };
    assert_eq!(deckle_shelf::in_progress(&snap, now()), 2);
}

#[test]
fn a_store_tag_is_dropped_from_a_books_own_title() {
    let mut k = book(
        "Walden.kfx",
        Some("Vibe Coding (Gene Kim) (z-library.sk, 1lib.sk, z-lib.sk)"),
        Some(fixture("yjf/book.yjf")),
    );
    k.authors = vec![];
    let (snap, _) = snapshot(read_of(vec![k]), "Scribe", "mtp:S", None, now());
    assert_eq!(snap.books[0].title, "Vibe Coding (Gene Kim)");
}

#[test]
fn a_kindle_is_named_without_its_serial() {
    for (raw, want) in [
        ("Kindle Scribe G6G3X308536500ME", "Kindle Scribe"),
        ("Kindle Scribe", "Kindle Scribe"),
        ("Kindle Paperwhite", "Kindle Paperwhite"),
        ("Kindle 5.19.2 (467076 040)", "Kindle"),
        ("Kindle 5.16.2.1.1", "Kindle"),
        ("Kindle Paperwhite 5.19.2", "Kindle Paperwhite"),
        ("Kindle", "Kindle"),
    ] {
        assert_eq!(deckle_shelf::friendly_name(raw), want, "{raw}");
    }
}

#[test]
fn highlights_snapshot() {
    let mut clippings = fixture("clippings/variants.txt");
    clippings.extend_from_slice(
        "\nThe Morning Deckle \u{2014} Tuesday, October 20, 2026 (Deckle)\n- Your Highlight on Location 5-6 | Added on Tuesday, October 20, 2026 7:00:00 AM\n\nAn edition passage.\n==========\n"
            .as_bytes(),
    );
    let mut read = read_of(vec![]);
    read.clippings = Some(clippings);
    let (snap, _) = snapshot(read, "Paperwhite", "ms:P", None, now());
    assert!(snap.highlights_shared);
    assert!(
        snap.highlights.iter().all(|h| h.author != "Deckle"),
        "editions are dropped"
    );
    let noted: Vec<_> = snap
        .highlights
        .iter()
        .filter(|h| !h.notes.is_empty())
        .collect();
    assert_eq!(noted.len(), 1, "the note attaches to its highlight");
    let walden = noted[0];
    assert_eq!(
        (walden.title.as_str(), walden.author.as_str()),
        ("Walden", "Henry David Thoreau")
    );
    assert!(
        walden.text.ends_with("teach."),
        "the extended highlight replaced the first"
    );
    assert_eq!(walden.notes, ["read this again before the cabin trip"]);
    assert_eq!(walden.page.as_deref(), Some("88"));
    assert_eq!(
        walden.added.map(|d| d.to_string()).as_deref(),
        Some("2025-03-04")
    );

    let (none, _) = snapshot(read_of(vec![]), "Scribe", "mtp:S", None, now());
    assert!(!none.highlights_shared && none.highlights.is_empty());
}

#[test]
fn scribe_shaped_read() {
    let yjf = fixture("yjf/book.yjf");
    let (snap, errors) = snapshot(
        read_of(vec![book("A.kfx", Some("A"), Some(yjf))]),
        "Scribe",
        "mtp:S",
        None,
        now(),
    );
    assert!(errors.is_empty());
    assert!(!snap.highlights_shared && !snap.words_shared);
    assert!(!snap.books.is_empty());
}

fn make_vocab(dir: &Path) -> Connection {
    let c = Connection::open(dir.join("vocab.db")).unwrap();
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
         CREATE TABLE WORDS (id TEXT PRIMARY KEY, word TEXT, stem TEXT, lang TEXT, category INTEGER, timestamp INTEGER, profileid TEXT);
         CREATE TABLE LOOKUPS (id TEXT PRIMARY KEY, word_key TEXT, book_key TEXT, dict_key TEXT, pos TEXT, usage TEXT, timestamp INTEGER);
         CREATE TABLE BOOK_INFO (id TEXT PRIMARY KEY, asin TEXT, guid TEXT, lang TEXT, title TEXT, authors TEXT);
         INSERT INTO BOOK_INFO VALUES ('b1','B0','g','en','Walden','Thoreau');",
    )
    .unwrap();
    c
}

fn lookup(c: &Connection, id: &str, word: &str, lang: &str, category: i64, age: Duration) {
    let ms = (now() - age).timestamp_millis();
    c.execute(
        "INSERT INTO WORDS VALUES (?1, ?2, ?2, ?3, ?4, ?5, 'p')",
        rusqlite::params![format!("w-{id}"), word, lang, category, ms],
    )
    .unwrap();
    c.execute(
        "INSERT INTO LOOKUPS VALUES (?1, ?2, 'b1', 'd', 'n', ?3, ?4)",
        rusqlite::params![id, format!("w-{id}"), format!("a sentence with {word}"), ms],
    )
    .unwrap();
}

#[test]
fn vocab_read_filters_and_uses_wal() {
    let dir = tempfile::tempdir().unwrap();
    let c = make_vocab(dir.path());
    lookup(&c, "1", "ephemeral", "en", 0, Duration::days(2));
    lookup(&c, "2", "hund", "de", 0, Duration::days(2));
    lookup(&c, "3", "skipped", "en", 100, Duration::days(2));
    lookup(&c, "4", "ancient", "en", 0, Duration::days(15));
    c.execute_batch("PRAGMA wal_checkpoint(FULL);").unwrap();
    // This lookup lives only in the write-ahead log while the connection stays open.
    c.execute_batch("PRAGMA wal_autocheckpoint=0;").unwrap();
    lookup(&c, "5", "newest", "en", 0, Duration::hours(3));
    let files = VocabFiles {
        db: std::fs::read(dir.path().join("vocab.db")).unwrap(),
        wal: std::fs::read(dir.path().join("vocab.db-wal")).ok(),
    };
    assert!(
        files.wal.as_ref().is_some_and(|w| !w.is_empty()),
        "the lookup is in the WAL"
    );
    let got = words::read(&files, now() - Duration::days(14), &|w| {
        (w == "ephemeral").then(|| "hopeful".to_owned())
    })
    .unwrap();
    let names: Vec<&str> = got.iter().map(|w| w.word.as_str()).collect();
    assert_eq!(
        names,
        ["newest", "ephemeral"],
        "newest first; de, category 100 and 15 days out"
    );
    assert_eq!(got[1].definition.as_deref(), Some("hopeful"));
    assert_eq!(got[1].book, "Walden");
    assert_eq!(got[1].usage, "a sentence with ephemeral");
    assert!(
        got[1].at.ends_with('Z') && got[1].at.starts_with("2026-10-20"),
        "{}",
        got[1].at
    );
    drop(c);
}

#[test]
fn a_bad_vocab_db_is_an_error_not_a_panic() {
    let files = VocabFiles {
        db: b"not sqlite".to_vec(),
        wal: None,
    };
    assert!(words::read(&files, now() - Duration::days(14), &|_| None).is_err());
}

fn snap_with_highlight() -> KindleSnapshot {
    KindleSnapshot {
        name: "Paperwhite".into(),
        seen: "2026-10-20".into(),
        highlights_shared: true,
        highlights: vec![Default::default()],
        ..Default::default()
    }
}

#[test]
fn record_keeps_other_kindles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shelf.json");
    let first = record(&path, "P", snap_with_highlight()).unwrap();
    assert_eq!(
        first.describe(),
        "Shelf: 0 books in progress, 1 highlight source, 0 words"
    );
    let scribe = KindleSnapshot {
        name: "Scribe".into(),
        seen: "2026-10-22".into(),
        ..Default::default()
    };
    record(&path, "S", scribe).unwrap();
    let shelf = Shelf::load(&path).unwrap();
    assert_eq!(
        shelf.kindles["P"].highlights.len(),
        1,
        "the Paperwhite's highlights survive"
    );
    assert!(shelf.kindles["S"].highlights.is_empty());
}

#[test]
fn a_long_usage_is_trimmed_at_a_word_boundary() {
    let long = "word ".repeat(80);
    let dir = tempfile::tempdir().unwrap();
    let c = make_vocab(dir.path());
    let ms = (now() - Duration::days(1)).timestamp_millis();
    c.execute(
        "INSERT INTO WORDS VALUES ('w1','verbose','verbose','en',0,?1,'p')",
        [ms],
    )
    .unwrap();
    c.execute(
        "INSERT INTO LOOKUPS VALUES ('l1','w1','b1','d','n',?1,?2)",
        rusqlite::params![long, ms],
    )
    .unwrap();
    c.execute_batch("PRAGMA wal_checkpoint(FULL);").unwrap();
    let files = VocabFiles {
        db: std::fs::read(dir.path().join("vocab.db")).unwrap(),
        wal: None,
    };
    let got = words::read(&files, now() - Duration::days(14), &|_| None).unwrap();
    let u = &got[0].usage;
    assert!(u.chars().count() <= 161, "{}", u.chars().count());
    assert!(u.ends_with('\u{2026}'), "{u}");
    assert!(!u.trim_end_matches('\u{2026}').ends_with(' '));
    assert!(u.starts_with("word word"));
}

#[test]
fn a_failed_read_keeps_what_the_last_plug_in_found() {
    let previous = KindleSnapshot {
        name: "Paperwhite".into(),
        seen: "2026-10-20".into(),
        highlights_shared: true,
        highlights: vec![Default::default()],
        words_shared: true,
        words: vec![Default::default()],
        ..Default::default()
    };
    let mut read = read_of(vec![]);
    read.clippings_failed = true;
    read.vocab_failed = true;
    read.previous = Some(previous);
    let (snap, _) = snapshot(read, "Paperwhite", "ms:P", None, now());
    assert!(snap.highlights_shared && snap.highlights.len() == 1);
    assert!(snap.words_shared && snap.words.len() == 1);
    // With no failure, a missing file really means nothing shared.
    let mut read = read_of(vec![]);
    read.previous = Some(KindleSnapshot {
        highlights_shared: true,
        highlights: vec![Default::default()],
        ..Default::default()
    });
    let (snap, _) = snapshot(read, "Paperwhite", "ms:P", None, now());
    assert!(!snap.highlights_shared && snap.highlights.is_empty());
}

#[test]
fn anki_csv_has_every_english_word_once_newest_first() {
    use deckle_shelf::anki;
    let dir = tempfile::tempdir().unwrap();
    let c = make_vocab(dir.path());
    lookup(&c, "1", "ephemeral", "en", 0, Duration::days(400));
    lookup(&c, "2", "hund", "de", 0, Duration::days(2));
    lookup(&c, "3", "mastered", "en", 100, Duration::days(2));
    lookup(&c, "4", "Ephemeral", "en", 0, Duration::days(3));
    c.execute_batch("PRAGMA wal_checkpoint(FULL);").unwrap();
    lookup(&c, "5", "newest", "en", 0, Duration::hours(3));
    c.execute(
        "UPDATE LOOKUPS SET usage = 'She said \"go\",\nthen left.' WHERE id = '5'",
        [],
    )
    .unwrap();
    let files = VocabFiles {
        db: std::fs::read(dir.path().join("vocab.db")).unwrap(),
        wal: std::fs::read(dir.path().join("vocab.db-wal")).ok(),
    };
    let out = dir.path().join("cards/words.csv");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(&out, "stale content that must not survive\n").unwrap();
    // No Word Wise database: the definition column is empty and nothing is fetched.
    let n = anki::export(&files, &out, &|_| None).unwrap();
    assert_eq!(n, 2, "ephemeral once (both cases, newest kept) and newest");
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "#separator:Comma");
    assert_eq!(
        lines[3],
        format!(
            "\"newest\",\"\",\"She said \"\"go\"\", then left.\",\"Walden\",\"{}\"",
            (now() - Duration::hours(3)).format("%Y-%m-%d")
        )
    );
    assert!(lines[4].starts_with("\"Ephemeral\","), "{}", lines[4]);
    assert_eq!(lines.len(), 5);
    anki::export(&files, &out, &|_| None).unwrap();
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        text,
        "byte-identical"
    );
    drop(c);
}

// ---- a Kobo (other readers design §8.2) ----

#[test]
fn a_kobos_books_and_highlights_make_a_snapshot() {
    let book = deckle_core::kobo::Book {
        content_id: "file:///mnt/onboard/Books/mill.kepub.epub".into(),
        title: "The Mill".into(),
        authors: vec!["Ann Lee".into()],
        percent: 42.0,
        last_read: Some("2026-10-20T21:15:03Z".into()),
    };
    let clip = b"The Mill (Ann Lee)\n- Your Highlight | Added on Tuesday, October 20, 2026 \
                 9:15:03 PM\n\nThe wheel turned.\n==========\n"
        .to_vec();
    let snap = deckle_shelf::kobo_snapshot(vec![book], Some(clip), false, "Kobo", None, now());
    assert_eq!(snap.name, "Kobo");
    assert_eq!(snap.books[0].file, "Books/mill.kepub.epub");
    assert_eq!(
        deckle_digest::shelf::select::percent(&snap.books[0], false),
        Some((42, false))
    );
    assert!(snap.highlights_shared);
    assert_eq!(snap.highlights.len(), 1);
    assert!(!snap.words_shared);
    assert_eq!(deckle_shelf::in_progress(&snap, now()), 1);
}

#[test]
fn a_failed_kobo_read_keeps_the_last_highlights() {
    let first = deckle_shelf::kobo_snapshot(
        Vec::new(),
        Some(
            b"T (A)\n- Your Highlight | Added on Tuesday, October 20, 2026 9:15:03 PM\n\nx\n==========\n"
                .to_vec(),
        ),
        false,
        "Kobo",
        None,
        now(),
    );
    let again =
        deckle_shelf::kobo_snapshot(Vec::new(), None, true, "Kobo", Some(first.clone()), now());
    assert_eq!(again.highlights, first.highlights);
}

/// Damaged in a folder where no copy can be kept: the record is refused. Skipped as root.
#[cfg(unix)]
#[test]
fn no_shelf_save_when_no_copy_could_be_kept() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let ro = dir.path().join("ro");
    std::fs::create_dir(&ro).unwrap();
    let path = ro.join("shelf.json");
    let truncated = br#"{"kindles": {"P": {"name": "Kindle Paperwhite", "seen": "2026-1"#;
    std::fs::write(&path, truncated).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(ro.join("probe"), b"").is_ok() {
        eprintln!("skipped: running as root");
        return;
    }
    assert!(record(&path, "S", KindleSnapshot::default()).is_err());
    assert!(Shelf::default().save(&path).is_err());
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), truncated);
    assert_eq!(std::fs::read_dir(&ro).unwrap().count(), 1);
}

/// jloutsch/deckle#93: a shelf.json that does not parse is not replaced by this connection's
/// snapshot.
#[test]
fn a_damaged_shelf_file_is_never_saved_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shelf.json");
    let truncated = br#"{"kindles": {"P": {"name": "Kindle Paperwhite", "seen": "2026-1"#;
    std::fs::write(&path, truncated).unwrap();
    let snap = KindleSnapshot {
        name: "Scribe".into(),
        seen: "2026-10-22".into(),
        ..Default::default()
    };
    let e = record(&path, "S", snap).unwrap_err();
    assert!(e.contains(&path.display().to_string()), "{e}");
    assert!(e.contains("shelf.json.damaged-"), "{e}");
    assert_eq!(std::fs::read(&path).unwrap(), truncated);
}
