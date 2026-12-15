// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line without Kindle Previewer: reflowable books go to the built-in converter
//! (native KFX design, "Integration (phase 4)"). Never the real Previewer: `DECKLE_PREVIEWER`
//! names a file that isn't there, and every book is delivered to a temp folder.
use assert_cmd::Command;
use std::path::{Path, PathBuf};

const NOTE: &str = "Kindle Previewer is not installed; using the built-in converter.";
/// A book's warning when the built-in converter stood in for a missing Previewer under
/// `previewer`.
const MADE: &str =
    "convert: made by the built-in converter (beta); Kindle Previewer is not installed";
const HINT: &str = "Kindle Previewer can convert this book if you install it.";

/// `deckle` with its home, caches and configs in `home`, and no Previewer.
fn deckle(home: &Path) -> Command {
    let mut c = Command::cargo_bin("deckle").unwrap();
    c.env("HOME", home)
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("APPDATA", home.join("AppData"))
        .env("LOCALAPPDATA", home.join("AppData"))
        .env("DECKLE_PREVIEWER", home.join("no-previewer"))
        .env_remove("DECKLE_KINDLE_CONVERTER");
    c
}

fn links() -> PathBuf {
    deckle_kfx::fixtures::kfxgen("sources/links.epub")
}

fn fixed_layout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/comic/fixed-layout-rtl.epub")
}

/// An EPUB whose only chapter holds an SVG picture, which the built-in converter can't do yet
/// (it writes math as text without Previewer, but not this).
fn svg_book(dir: &Path) -> PathBuf {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut put = |name: &str, text: &str| {
        z.start_file(name, stored).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    };
    put("mimetype", "application/epub+zip");
    put(
        "META-INF/container.xml",
        "<?xml version=\"1.0\"?><container version=\"1.0\" \
         xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile \
         full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\
         </rootfiles></container>",
    );
    put(
        "OEBPS/content.opf",
        "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" \
         unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"id\">urn:uuid:cli-converter-test</dc:identifier>\
         <dc:title>Sums</dc:title><dc:creator>Test Author</dc:creator>\
         <dc:language>en</dc:language></metadata><manifest>\
         <item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\" \
         media-type=\"application/xhtml+xml\"/>\
         <item id=\"c0\" href=\"c0.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
         <spine><itemref idref=\"c0\"/></spine></package>",
    );
    put(
        "OEBPS/nav.xhtml",
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" \
         xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Contents</title></head>\
         <body><nav epub:type=\"toc\"><ol><li><a href=\"c0.xhtml\">One</a></li></ol></nav>\
         </body></html>",
    );
    put(
        "OEBPS/c0.xhtml",
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head>\
         <title>One</title></head><body><h1>One</h1><p>Sums.</p>\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">\
         <rect width=\"9\" height=\"9\"/></svg></body></html>",
    );
    let path = dir.join("sums.epub");
    std::fs::write(&path, z.finish().unwrap().into_inner()).unwrap();
    path
}

fn kfx_files(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    found.retain(|p| p.extension().is_some_and(|e| e == "kfx"));
    found
}

fn stderr(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// The `previewer` setting stood in for a missing Previewer on each of `books` made: each book's
/// warning says so, and the once-per-process note doesn't say it again.
fn said_made_by_built_in(o: &std::process::Output, books: usize) {
    let out = String::from_utf8_lossy(&o.stdout);
    assert_eq!(out.matches(MADE).count(), books, "{out}");
    assert!(!stderr(o).contains(NOTE), "{}", stderr(o));
}

/// The default (`auto`) chose the built-in converter, so nothing says Previewer stood in.
fn said_nothing_about_previewer(o: &std::process::Output) {
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(!out.contains(MADE), "{out}");
    assert!(!stderr(o).contains("Previewer"), "{}", stderr(o));
}

#[test]
fn run_under_previewer_without_previewer_writes_a_kfx_and_says_so_once() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    // Two books, each with its warning, and no note besides.
    let second = tmp.path().join("second.epub");
    std::fs::copy(links(), &second).unwrap();
    let o = deckle(tmp.path())
        .env("DECKLE_KINDLE_CONVERTER", "previewer")
        .args(["--json", "run"])
        .arg(links())
        .arg(&second)
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    for r in v.as_array().unwrap() {
        assert!(r["error"].is_null(), "{r}");
        let kfx = PathBuf::from(r["delivered"].as_str().unwrap());
        assert_eq!(kfx.extension().unwrap(), "kfx");
        assert!(std::fs::read(&kfx).unwrap().starts_with(b"CONT"));
    }
    said_made_by_built_in(&o, 2);
}

#[test]
fn converter_previewer_without_previewer_still_uses_the_built_in_converter() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let o = deckle(tmp.path())
        .arg("run")
        .arg(links())
        .args(["--converter", "previewer", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(kfx_files(&out).len(), 1);
    said_made_by_built_in(&o, 1);
}

#[test]
fn native_and_auto_say_nothing_about_previewer() {
    // `(None, None)` is the default, `auto`.
    for (flag, env) in [(Some("native"), None), (None, Some("auto")), (None, None)] {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut c = deckle(tmp.path());
        c.arg("run").arg(links());
        if let Some(f) = flag {
            c.args(["--converter", f]);
        }
        if let Some(e) = env {
            c.env("DECKLE_KINDLE_CONVERTER", e);
        }
        let o = c.arg("--to").arg(&out).output().unwrap();
        assert!(o.status.success(), "{flag:?} {env:?}: {}", stderr(&o));
        assert_eq!(kfx_files(&out).len(), 1, "{flag:?} {env:?}");
        assert!(!stderr(&o).contains("Previewer"), "{}", stderr(&o));
    }
}

#[test]
fn convert_without_previewer_writes_a_kfx() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("book.kfx");
    let o = deckle(tmp.path())
        .env("DECKLE_KINDLE_CONVERTER", "previewer")
        .arg("convert")
        .arg(links())
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(std::fs::read(&out).unwrap().starts_with(b"CONT"));
    said_made_by_built_in(&o, 1);
}

#[test]
fn a_fixed_layout_book_keeps_the_not_installed_error() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for converter in ["previewer", "native", "auto"] {
        let o = deckle(tmp.path())
            .arg("run")
            .arg(fixed_layout())
            .args(["--converter", converter, "--to"])
            .arg(&out)
            .output()
            .unwrap();
        assert!(!o.status.success(), "{converter}");
        let text = String::from_utf8_lossy(&o.stdout);
        assert!(
            text.contains("Kindle Previewer is not installed; download it from"),
            "{converter}: {text}"
        );
        assert!(!stderr(&o).contains(NOTE), "{converter}: {}", stderr(&o));
        assert!(kfx_files(&out).is_empty());
    }
    let o = deckle(tmp.path())
        .arg("convert")
        .arg(fixed_layout())
        .arg("-o")
        .arg(tmp.path().join("fixed.kfx"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("Kindle Previewer is not installed"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn a_refused_book_without_previewer_says_previewer_can_convert_it() {
    let tmp = tempfile::tempdir().unwrap();
    let book = svg_book(tmp.path());
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for (converter, hint) in [("previewer", true), ("auto", true), ("native", false)] {
        let o = deckle(tmp.path())
            .arg("run")
            .arg(&book)
            .args(["--converter", converter, "--to"])
            .arg(&out)
            .output()
            .unwrap();
        assert!(!o.status.success(), "{converter}");
        let text = String::from_utf8_lossy(&o.stdout);
        assert!(
            text.contains("convert: OEBPS/c0.xhtml: SVG pictures cannot be converted"),
            "{converter}: {text}"
        );
        assert_eq!(text.contains(HINT), hint, "{converter}: {text}");
        // Nothing was made, so no book's warning: the default's note says what was used.
        assert!(!text.contains(MADE), "{converter}: {text}");
        let noted = usize::from(converter == "previewer");
        assert_eq!(stderr(&o).matches(NOTE).count(), noted, "{converter}");
    }
}

#[test]
fn an_unknown_converter_in_the_environment_is_an_error_naming_the_three() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let o = deckle(tmp.path())
        .env("DECKLE_KINDLE_CONVERTER", "bogus")
        .arg("run")
        .arg(links())
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("DECKLE_KINDLE_CONVERTER"), "{err}");
    assert!(err.contains("bogus"), "{err}");
    assert!(
        err.contains("previewer") && err.contains("native") && err.contains("auto"),
        "{err}"
    );
    assert!(kfx_files(&out).is_empty());

    // An empty value is unset: the default.
    let o = deckle(tmp.path())
        .env("DECKLE_KINDLE_CONVERTER", "")
        .arg("run")
        .arg(links())
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    said_nothing_about_previewer(&o);
}

#[test]
fn every_converting_command_takes_the_flag() {
    for cmd in [
        &["run"][..],
        &["convert"],
        &["kindle", "upgrade"],
        &["library", "reprocess"],
        &["digest", "run"],
    ] {
        let o = Command::cargo_bin("deckle")
            .unwrap()
            .args(cmd)
            .arg("--help")
            .output()
            .unwrap();
        let help = String::from_utf8_lossy(&o.stdout);
        assert!(help.contains("--converter"), "{cmd:?}: {help}");
        assert!(help.contains("DECKLE_KINDLE_CONVERTER"), "{cmd:?}: {help}");
    }
}

fn paper_config(home: &Path) {
    paper_config_with(home, "");
}

/// A paper that needs no network (the horoscope is written here), with `extra` appended.
fn paper_config_with(home: &Path, extra: &str) {
    digest_toml(home, &format!("sections = [\"horoscope\"]\n{extra}"));
}

fn digest_toml(home: &Path, text: &str) {
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/deckle")
    } else if cfg!(windows) {
        home.join("AppData/deckle")
    } else {
        home.join(".config/deckle")
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("digest.toml"), text).unwrap();
}

/// A run to `device` pushes the queued paper to the first Kindle found; one on USB (MTP)
/// can't be hidden with `DECKLE_MOUNTS`, so such a test is skipped when one is connected.
fn usb_kindle_connected() -> bool {
    let found = !deckle_transport::usb::detect().is_empty();
    if found {
        eprintln!("skipped: a Kindle is connected over USB, and this run would send to it");
    }
    found
}

/// A fake Kindle's drive, found through `DECKLE_MOUNTS`.
fn fake_kindle(root: &Path) {
    std::fs::create_dir_all(root.join("documents")).unwrap();
    std::fs::create_dir_all(root.join("system")).unwrap();
    std::fs::write(
        root.join("system/version.txt"),
        "Kindle 5.16.2.1.1 (4184940002)\n",
    )
    .unwrap();
}

/// A Kobo's drive, found through `DECKLE_MOUNTS`: `.kobo/version` and its (empty) database.
fn fake_kobo(root: &Path) {
    std::fs::create_dir_all(root.join(".kobo")).unwrap();
    std::fs::write(
        root.join(".kobo/version"),
        "N4181,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000390\n",
    )
    .unwrap();
    rusqlite::Connection::open(root.join(".kobo/KoboReader.sqlite"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE content (ContentID TEXT, ContentType TEXT, Title TEXT, \
             Attribution TEXT, ___PercentRead INTEGER, DateLastRead TEXT, ReadStatus INTEGER, \
             BookID TEXT); CREATE TABLE Bookmark (BookmarkID TEXT, VolumeID TEXT, \
             ContentID TEXT, Text TEXT, Annotation TEXT, DateCreated TEXT);",
        )
        .unwrap();
}

fn export_to(dir: &Path) -> String {
    format!(
        "\n[[export]]\nname = \"iPad\"\ndir = {:?}\n",
        dir.display().to_string()
    )
}

/// Deckle's cache under `home`, as `default_cache_dir` finds it with [`deckle`]'s variables.
fn cache_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Caches/deckle")
    } else if cfg!(windows) {
        home.join("AppData/deckle")
    } else {
        home.join(".cache/deckle")
    }
}

fn outbox_papers(home: &Path) -> Vec<PathBuf> {
    let mut found = kfx_files(&cache_dir(home).join("outbox"));
    found.retain(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("deckle-daily-"))
    });
    found
}

#[test]
fn digest_run_without_previewer_makes_a_kindle_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    paper_config(&home);
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let o = deckle(&home)
        .args(["--json", "digest", "run", "--date", "2026-10-23", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    let notes = v["build"]["notes"].to_string();
    assert!(!notes.contains("no Kindle copy"), "{notes}");
    let kfx = kfx_files(&out);
    assert_eq!(kfx.len(), 1, "{kfx:?}");
    assert!(std::fs::read(&kfx[0]).unwrap().starts_with(b"CONT"));
    said_nothing_about_previewer(&o);
}

/// No Previewer, default setting, export folders, and a Kindle this household has: named in
/// `[sync.devices]`, or plugged in. The built-in converter makes its copy; the export still goes.
#[test]
fn digest_run_with_a_kindle_known_and_no_previewer_makes_a_kindle_copy() {
    // Plugged in (a fake drive, found first): delivered there.
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ipad = tmp.path().join("iPad");
    let kindle = tmp.path().join("Kindle");
    fake_kindle(&kindle);
    paper_config_with(&home, &export_to(&ipad));
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &kindle)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    assert!(!v["build"]["notes"].to_string().contains("no Kindle copy"));
    assert_eq!(kfx_files(&kindle.join("documents")).len(), 1);
    assert!(ipad.join("deckle-daily-2026-10-23.epub").is_file());

    // Named, not plugged in: queued for it.
    if usb_kindle_connected() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ipad = tmp.path().join("iPad");
    let mounts = tmp.path().join("mounts");
    std::fs::create_dir_all(&mounts).unwrap();
    paper_config_with(
        &home,
        &format!(
            "{}\n[sync.devices.'G000AAAA']\nname = \"Mom's Kindle\"\n",
            export_to(&ipad)
        ),
    );
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &mounts)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    assert!(!v["build"]["notes"].to_string().contains("no Kindle copy"));
    assert_eq!(outbox_papers(&home).len(), 1);
    assert!(ipad.join("deckle-daily-2026-10-23.epub").is_file());
}

/// The default paper's weather page, under the default setting with no Previewer, a Kindle
/// plugged in and an export folder: the built-in converter makes the Kindle copy and the run
/// succeeds (the phase 4 review's C-1). Offline here, the page holds the almanac and no
/// forecast; the strip itself is `kindle_paper`'s test and `own_books`.
#[test]
fn digest_run_with_the_weather_page_makes_a_kindle_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ipad = tmp.path().join("iPad");
    let kindle = tmp.path().join("Kindle");
    fake_kindle(&kindle);
    digest_toml(
        &home,
        &format!(
            "sections = [\"weather\", \"horoscope\"]\nlatitude = 35.35\nlongitude = -79.9\n{}",
            export_to(&ipad)
        ),
    );
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &kindle)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    let sections = v["build"]["sections"].to_string();
    assert!(sections.contains("\"weather\""), "{sections}");
    assert_eq!(kfx_files(&kindle.join("documents")).len(), 1);
    assert!(ipad.join("deckle-daily-2026-10-23.epub").is_file());
}

/// No Previewer, nothing set up: the run failed with "not installed"; now the built-in
/// converter makes the Kindle copy, which waits in the outbox.
#[test]
fn digest_run_with_nothing_set_up_and_no_previewer_makes_a_kindle_copy() {
    if usb_kindle_connected() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let mounts = tmp.path().join("mounts");
    std::fs::create_dir_all(&mounts).unwrap();
    paper_config(&home);
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &mounts)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    assert_eq!(outbox_papers(&home).len(), 1);
    said_nothing_about_previewer(&o);
}

/// A Kobo household with no Previewer that chose the built-in converter: the Kobo gets its
/// KEPUB and the Kindle copy is made too.
#[test]
fn native_makes_a_kindle_copy_for_a_kobo_household() {
    if usb_kindle_connected() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let kobo = tmp.path().join("KOBOeReader");
    fake_kobo(&kobo);
    paper_config(&home);
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &kobo)
        .args([
            "--json",
            "digest",
            "run",
            "--converter",
            "native",
            "--date",
            "2026-10-23",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["run"]["error"].is_null(), "{}", v["run"]);
    assert_eq!(v["epub_queued"], true);
    assert!(!v["build"]["notes"].to_string().contains("no Kindle copy"));
    assert_eq!(outbox_papers(&home).len(), 1);
    assert!(
        kobo.join("Deckle/deckle-daily-2026-10-23.kepub.epub")
            .is_file()
    );
    assert!(!stderr(&o).contains(NOTE), "{}", stderr(&o));
}

/// The desktop app's saved setting reaches a run with no flag and no variable (a scheduled
/// paper's job passes no environment); the variable still wins over it.
#[test]
fn the_apps_saved_converter_applies_without_flag_or_variable() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let app = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/com.casavargas.deckle")
    } else if cfg!(windows) {
        home.join("AppData/com.casavargas.deckle")
    } else {
        home.join(".config/com.casavargas.deckle")
    };
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("settings.json"),
        r#"{"kindle_converter":"native"}"#,
    )
    .unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    // `native`: no notice that `previewer` stood in for Previewer.
    let o = deckle(&home)
        .arg("run")
        .arg(links())
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(!stderr(&o).contains(NOTE), "{}", stderr(&o));
    // The variable wins: `previewer`, which says so.
    let o = deckle(&home)
        .env("DECKLE_KINDLE_CONVERTER", "previewer")
        .arg("run")
        .arg(links())
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    said_made_by_built_in(&o, 1);
    // An unknown saved word is the default, not an error.
    std::fs::write(app.join("settings.json"), r#"{"kindle_converter":"bogus"}"#).unwrap();
    let o = deckle(&home)
        .arg("run")
        .arg(links())
        .arg("--to")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    said_nothing_about_previewer(&o);
}

/// A book dropped in the Inbox of a Kobo household with no Previewer: under the default
/// (`auto`) or `previewer` its Kobo copy is the only one, as before the built-in converter;
/// under `native` the Kindle copy is queued too.
#[test]
fn the_inbox_makes_a_kindle_copy_for_a_kobo_household_only_when_asked() {
    if usb_kindle_connected() {
        return;
    }
    // The variable, the default (an empty variable is unset), and `digest run`'s own flag,
    // which reaches the Inbox scan.
    for (converter, flag, kindle_copy) in [
        ("", None, false),
        ("auto", None, false),
        ("previewer", None, false),
        ("native", None, true),
        ("previewer", Some("native"), true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let kobo = tmp.path().join("KOBOeReader");
        fake_kobo(&kobo);
        let inbox = tmp.path().join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::copy(links(), inbox.join("Links.epub")).unwrap();
        // Old enough for the scan to take it.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
        std::fs::File::options()
            .write(true)
            .open(inbox.join("Links.epub"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        paper_config_with(
            &home,
            &format!("\n[reading]\ninbox = {:?}\n", inbox.display().to_string()),
        );
        let mut c = deckle(&home);
        c.env("DECKLE_MOUNTS", &kobo)
            .env("DECKLE_KINDLE_CONVERTER", converter)
            .args(["--json", "digest", "run", "--date", "2026-10-23"]);
        if let Some(f) = flag {
            c.args(["--converter", f]);
        }
        let o = c.output().unwrap();
        let converter = format!("{converter} {flag:?}");
        assert!(o.status.success(), "{converter}: {}", stderr(&o));
        assert!(
            !inbox.join("Links.epub").exists(),
            "{converter}: still in the Inbox"
        );
        assert!(!inbox.join("Unreadable").exists(), "{converter}");
        let queued: Vec<String> = std::fs::read_dir(cache_dir(&home).join("outbox"))
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|n| !n.starts_with("deckle-daily-"))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(!queued.is_empty(), kindle_copy, "{converter}: {queued:?}");
        let on_kobo = std::fs::read_dir(kobo.join("Deckle"))
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().contains("Links"));
        assert!(on_kobo, "{converter}: the Kobo got its copy");
    }
}

/// A Kobo household whose `[sync.devices]` holds only the Kobo's own entry (documented in
/// `docs/daily.md`), no Previewer: no Kindle copy, the same note as before the built-in converter.
#[test]
fn a_kobo_entry_in_sync_devices_is_not_a_kindle() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let kobo = tmp.path().join("KOBOeReader");
    fake_kobo(&kobo);
    paper_config_with(&home, "\n[sync.devices.'kobo/N4181']\nprune = false\n");
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &kobo)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["run"], serde_json::Value::Null);
    let notes = v["build"]["notes"].to_string();
    assert!(notes.contains("no Kindle copy"), "{notes}");
    assert!(outbox_papers(&home).is_empty());
    assert!(!stderr(&o).contains(NOTE), "{}", stderr(&o));
}

/// A Kobo household with no Previewer, nothing set: the default (`auto`) makes no Kindle copy,
/// as before the built-in converter; the Kobo still gets its copy.
#[test]
fn with_only_a_kobo_and_no_previewer_the_default_makes_no_kindle_copy() {
    if usb_kindle_connected() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let kobo = tmp.path().join("KOBOeReader");
    fake_kobo(&kobo);
    paper_config(&home);
    let o = deckle(&home)
        .env("DECKLE_MOUNTS", &kobo)
        .args(["--json", "digest", "run", "--date", "2026-10-23"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let notes = v["build"]["notes"].to_string();
    assert!(notes.contains("no Kindle copy"), "{notes}");
    assert!(outbox_papers(&home).is_empty());
    assert!(
        kobo.join("Deckle/deckle-daily-2026-10-23.kepub.epub")
            .is_file()
    );
}
