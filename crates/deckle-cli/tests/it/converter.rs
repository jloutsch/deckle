// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line without Kindle Previewer: reflowable books go to the built-in converter
//! (native KFX design, "Integration (phase 4)"). Never the real Previewer: `DECKLE_PREVIEWER`
//! names a file that isn't there, and every book is delivered to a temp folder.
use assert_cmd::Command;
use std::path::{Path, PathBuf};

const NOTE: &str = "Kindle Previewer is not installed; using the built-in converter.";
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

/// An EPUB whose only chapter holds MathML, which the built-in converter can't do yet.
fn math_book(dir: &Path) -> PathBuf {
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
         <math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math></body></html>",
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

#[test]
fn run_without_previewer_writes_a_kfx_and_says_so_once() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    // Two books, one line: the note is per process.
    let second = tmp.path().join("second.epub");
    std::fs::copy(links(), &second).unwrap();
    let o = deckle(tmp.path())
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
    assert_eq!(stderr(&o).matches(NOTE).count(), 1, "{}", stderr(&o));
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
    assert_eq!(stderr(&o).matches(NOTE).count(), 1, "{}", stderr(&o));
}

#[test]
fn native_and_auto_say_nothing_about_previewer() {
    for (flag, env) in [(Some("native"), None), (None, Some("auto"))] {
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
        .arg("convert")
        .arg(links())
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(std::fs::read(&out).unwrap().starts_with(b"CONT"));
    assert_eq!(stderr(&o).matches(NOTE).count(), 1, "{}", stderr(&o));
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
    let book = math_book(tmp.path());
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
            text.contains("convert: OEBPS/c0.xhtml: math cannot be converted"),
            "{converter}: {text}"
        );
        assert_eq!(text.contains(HINT), hint, "{converter}: {text}");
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
    assert_eq!(stderr(&o).matches(NOTE).count(), 1, "{}", stderr(&o));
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
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/deckle")
    } else if cfg!(windows) {
        home.join("AppData/deckle")
    } else {
        home.join(".config/deckle")
    };
    std::fs::create_dir_all(&dir).unwrap();
    // No network: the horoscope is written here.
    std::fs::write(dir.join("digest.toml"), "sections = [\"horoscope\"]\n").unwrap();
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
    assert_eq!(stderr(&o).matches(NOTE).count(), 1, "{}", stderr(&o));
}
