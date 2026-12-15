// SPDX-License-Identifier: GPL-3.0-or-later
use assert_cmd::Command;

#[test]
fn help_lists_all_subcommands() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .arg("--help")
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    for sub in ["inspect", "normalize", "convert", "send", "devices", "run"] {
        assert!(s.contains(sub), "missing subcommand {sub} in:\n{s}");
    }
}

#[test]
fn devices_without_a_kindle_succeeds_with_a_message() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["devices"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("Kindle") || text.contains("thumbnails"),
        "{text}"
    );
}

#[test]
fn send_copies_a_kfx_under_its_title() {
    let kfx = std::fs::read(deckle_kfx::fixtures::path(
        "deckle-mini-pdoc-nopages.golden.kfx",
    ))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("whatever.kfx");
    std::fs::write(&src, &kfx).unwrap();
    let to = dir.path().join("out");
    std::fs::create_dir(&to).unwrap();
    Command::cargo_bin("deckle")
        .unwrap()
        .args(["send"])
        .arg(&src)
        .arg("--to")
        .arg(&to)
        .assert()
        .success();
    let sent: Vec<_> = std::fs::read_dir(&to).unwrap().flatten().collect();
    assert_eq!(sent.len(), 1);
    let name = sent[0].file_name().to_string_lossy().into_owned();
    assert!(name.ends_with(".kfx") && name != "whatever.kfx", "{name}");
    assert_eq!(std::fs::read(sent[0].path()).unwrap(), kfx);
}

#[test]
fn send_copies_a_pdf_under_its_own_name() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Write-on Probe.pdf");
    std::fs::write(&src, b"%PDF-1.4\n%%EOF\n").unwrap();
    let to = dir.path().join("out");
    std::fs::create_dir(&to).unwrap();
    Command::cargo_bin("deckle")
        .unwrap()
        .args(["send"])
        .arg(&src)
        .arg("--to")
        .arg(&to)
        .assert()
        .success();
    assert_eq!(
        std::fs::read(to.join("Write-on Probe.pdf")).unwrap(),
        b"%PDF-1.4\n%%EOF\n"
    );
}

#[test]
fn send_refuses_a_file_a_kindle_cannot_open() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("notes.docx");
    std::fs::write(&src, b"PK\x03\x04").unwrap();
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["send"])
        .arg(&src)
        .arg("--to")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("deckle run"), "{err}");
}

#[test]
fn convert_from_kpf_matches_the_golden() {
    let golden = std::fs::read(deckle_kfx::fixtures::path(
        "deckle-mini-pdoc-nopages.golden.kfx",
    ))
    .unwrap();
    let doc = deckle_kfx::container::read_kfx(&golden).unwrap();
    let out = tempfile::tempdir().unwrap();
    let kfx = out.path().join("out.kfx");
    Command::cargo_bin("deckle")
        .unwrap()
        .args(["convert"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.kpf"))
        .args(["-o"])
        .arg(&kfx)
        .args([
            "--cde",
            "pdoc",
            "--asin",
            "B0DECK000002",
            "--no-authors",
            "--container-id",
            &doc.container_id,
            "--creator",
            &doc.creator,
        ])
        .assert()
        .success();
    assert_eq!(std::fs::read(&kfx).unwrap(), golden);
}

#[test]
fn inspect_json_reports_the_title() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["--json", "inspect"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["title"], "Deckle Mini Fixture");
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_fake_previewer_from_the_cli() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let out = tempfile::tempdir().unwrap();
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .args(["--json", "run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--to"])
        .arg(out.path())
        .args(["--previewer"])
        .arg(&fake)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&res.stdout).unwrap();
    assert!(
        v[0]["delivered"]
            .as_str()
            .unwrap()
            .ends_with("Deckle Mini Fixture.kfx")
    );
    // The Open Library metadata fill is off unless asked for: no lookup, no outcome.
    assert!(v[0]["metadata_fill"].is_null(), "{}", v[0]);
    assert!(v[0]["stage_ms"].get("fill").is_none(), "{}", v[0]);
    // So is the typography pass.
    assert!(v[0]["normalize"]["typography"].is_null(), "{}", v[0]);
    // And the pop-up notes pass.
    assert!(v[0]["normalize"]["notes"].is_null(), "{}", v[0]);
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_typography_reports_what_it_changed() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let out = tempfile::tempdir().unwrap();
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--to"])
        .arg(out.path())
        .args(["--previewer"])
        .arg(&fake)
        .arg("--typography")
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let s = String::from_utf8(res.stdout).unwrap();
    assert!(s.contains("Typography: ") && s.contains(" quotes, "), "{s}");
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_popup_notes_reports_what_it_converted() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let epub = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/notes/indesign.epub");
    let out = tempfile::tempdir().unwrap();
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run"])
        .arg(&epub)
        .args(["--to"])
        .arg(out.path())
        .args(["--previewer"])
        .arg(&fake)
        .arg("--popup-notes")
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let s = String::from_utf8(res.stdout).unwrap();
    assert!(
        s.contains("Notes: 3 pop-ups (0 already marked, 3 detected), 1 one-way link left"),
        "{s}"
    );
}

#[test]
fn run_help_offers_popup_notes_off_by_default() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run", "--help"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    let line = s
        .lines()
        .find(|l| l.contains("--popup-notes"))
        .unwrap_or_else(|| panic!("no --popup-notes in:\n{s}"));
    assert!(
        line.contains("[=<"),
        "the true/false value is optional: {line}"
    );
    assert!(s.contains("pop-up notes"), "{s}");
}

#[test]
fn run_help_offers_typography_off_by_default() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run", "--help"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    let line = s
        .lines()
        .find(|l| l.contains("--typography"))
        .unwrap_or_else(|| panic!("no --typography in:\n{s}"));
    assert!(
        line.contains("[=<"),
        "the true/false value is optional: {line}"
    );
    assert!(s.contains("curly quotes"), "{s}");
}

#[test]
fn run_help_offers_the_metadata_fill_off_by_default() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    let line = s
        .lines()
        .find(|l| l.contains("--fill-metadata"))
        .unwrap_or_else(|| panic!("no --fill-metadata in:\n{s}"));
    // A plain switch: it takes no value and has no default that turns it on.
    assert!(!line.contains('<'), "{line}");
    assert!(!s.contains("[default: true]"), "{s}");
    assert!(
        s.contains("Open Library") && s.contains("off by default"),
        "{s}"
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_takes_a_word_document() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let docx = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/docx/deckle-mini.docx");
    let out = tempfile::tempdir().unwrap();
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .args(["--json", "run"])
        .arg(&docx)
        .args(["--to"])
        .arg(out.path())
        .args(["--previewer"])
        .arg(&fake)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&res.stdout).unwrap();
    assert_eq!(v[0]["info"]["title"], "Deckle Mini Document");
    assert!(v[0]["delivered"].as_str().unwrap().ends_with(".kfx"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_takes_a_text_file() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let txt = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/txt/gutenberg-mini.txt");
    let out = tempfile::tempdir().unwrap();
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .args(["--json", "run"])
        .arg(&txt)
        .args(["--to"])
        .arg(out.path())
        .args(["--previewer"])
        .arg(&fake)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&res.stdout).unwrap();
    assert_eq!(v[0]["info"]["title"], "The Deckle Mini Novel");
    assert!(v[0]["delivered"].as_str().unwrap().ends_with(".kfx"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_takes_a_saved_web_page_and_reports_a_stub() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let tmp = tempfile::tempdir().unwrap();
    let para = "The council met again tonight to argue about the new library and its roof. ";
    let page = tmp.path().join("essay.html");
    std::fs::write(
        &page,
        format!(
            "<html><head><title>The Roof Question</title></head><body><article>\
             <h1>The Roof Question</h1>{}</article></body></html>",
            format!("<p>{para}</p>").repeat(40)
        ),
    )
    .unwrap();
    let stub = tmp.path().join("paywall.htm");
    std::fs::write(&stub, "<html><body><p>Subscribe.</p></body></html>").unwrap();
    let out = tmp.path().join("out");
    // Deckle's cache (the built EPUBs) and config live under this HOME, not the real one.
    let home = tmp.path().join("home");
    let res = Command::cargo_bin("deckle")
        .unwrap()
        .env("HOME", &home)
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .args(["--json", "run"])
        .arg(&page)
        .arg(&stub)
        .args(["--xray", "off", "--word-wise", "off", "--to"])
        .arg(&out)
        .args(["--previewer"])
        .arg(&fake)
        .output()
        .unwrap();
    assert!(!res.status.success(), "the stub fails the run");
    let v: serde_json::Value = serde_json::from_slice(&res.stdout).unwrap();
    assert_eq!(v[0]["input"], page.to_string_lossy().as_ref());
    assert_eq!(v[0]["info"]["title"], "The Roof Question");
    assert!(
        v[0]["delivered"]
            .as_str()
            .unwrap()
            .ends_with("The Roof Question.kfx"),
        "{}",
        v[0]
    );
    assert!(
        v[1]["error"].as_str().unwrap().contains("under 120 words"),
        "{}",
        v[1]
    );
}

fn save(queue: &std::path::Path, args: &[&str]) -> (bool, String) {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .env("DECKLE_READING_QUEUE", queue)
        .arg("save")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

#[test]
fn save_list_remove_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let q = dir.path().join("reading.jsonl");
    let (ok, text) = save(&q, &["https://ex.com/a"]);
    assert!(ok && text.contains("saved r-"), "{text}");
    let id = text
        .split_whitespace()
        .find(|w| w.starts_with("r-"))
        .unwrap()
        .to_owned();
    let (_, list) = save(&q, &["--list"]);
    assert!(
        list.contains(&id) && list.contains("pending") && list.contains("https://ex.com/a"),
        "{list}"
    );
    let (ok, _) = save(&q, &["--remove", &id]);
    assert!(ok);
    let (_, list) = save(&q, &["--list"]);
    assert!(!list.contains(&id), "{list}");
}

#[test]
fn save_duplicate_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let q = dir.path().join("reading.jsonl");
    save(&q, &["https://ex.com/a"]);
    let (ok, text) = save(&q, &["https://ex.com/a#again"]);
    assert!(ok && text.contains("already saved"), "{text}");
}

#[test]
fn bookmarklet_prints_javascript_without_a_token() {
    let dir = tempfile::tempdir().unwrap();
    let q = dir.path().join("reading.jsonl");
    let (ok, text) = save(&q, &["--bookmarklet"]);
    assert!(ok, "{text}");
    let js = text
        .lines()
        .find(|l| l.starts_with("javascript:"))
        .unwrap_or_default();
    // It runs inside the page it's clicked on, so it carries no token; Deckle's own page asks.
    assert!(js.contains("127.0.0.1:47219/save?url="), "{text}");
    assert!(!text.contains("token"), "{text}");
    // The listener's token is still made, for that page.
    assert!(dir.path().join("bookmarklet.token").exists());
}

#[test]
fn bookmarklet_prints_save_recipe_beside_save_to_paper() {
    let dir = tempfile::tempdir().unwrap();
    let q = dir.path().join("reading.jsonl");
    let (ok, text) = save(&q, &["--bookmarklet"]);
    assert!(ok, "{text}");
    let scripts: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("javascript:"))
        .collect();
    assert_eq!(scripts.len(), 2, "{text}");
    assert!(!scripts[0].contains("kind="), "the paper's comes first");
    assert!(scripts[1].contains("/save?kind=recipe&url="), "{text}");
}

#[test]
fn bookmarklet_page_prints_the_install_page() {
    let dir = tempfile::tempdir().unwrap();
    let q = dir.path().join("reading.jsonl");
    let (ok, page) = save(&q, &["--bookmarklet", "--page"]);
    assert!(ok, "{page}");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    assert!(
        page.contains("Drag each button to your bookmarks bar"),
        "{page}"
    );
    let token = std::fs::read_to_string(dir.path().join("bookmarklet.token")).unwrap();
    assert!(!page.contains(token.trim()), "the page carries no token");
    // --page needs --bookmarklet.
    let (ok, text) = save(&q, &["--page"]);
    assert!(!ok && text.contains("--bookmarklet"), "{text}");
}

#[test]
fn digest_email_has_password_test_and_forget() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["digest", "email", "--help"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    for sub in ["password", "test", "forget"] {
        assert!(s.contains(sub), "missing {sub} in:\n{s}");
    }
}

/// The starter config's `[email]` is commented out, so these stop before the keychain or the
/// network: no test touches either.
fn email_with_starter(args: &[&str], stdin: &str) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("digest.toml");
    std::fs::write(&cfg, deckle_digest::config::STARTER).unwrap();
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["digest", "--config"])
        .arg(&cfg)
        .arg("email")
        .args(args)
        .write_stdin(stdin)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn digest_email_needs_the_email_table_first() {
    let (ok, err) = email_with_starter(&["test"], "");
    assert!(!ok);
    assert!(
        err.contains("[email] needs to, from, smtp_host, username"),
        "{err}"
    );
    for args in [&["password", "--stdin"][..], &["forget"]] {
        let (ok, err) = email_with_starter(args, "not-a-real-password\n");
        assert!(!ok, "{args:?}");
        assert!(err.contains("username and smtp_host"), "{args:?}: {err}");
        assert!(!err.contains("not-a-real-password"), "{err}");
    }
}

#[test]
fn digest_subscribe_is_listed_with_its_flags() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["digest", "subscribe", "--help"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    for flag in ["username", "stdin", "test", "forget"] {
        assert!(s.contains(flag), "missing {flag} in:\n{s}");
    }
}

/// `digest subscribe` on a starter config in a temp folder; nothing here reaches the keychain
/// or the network.
fn subscribe_with_starter(args: &[&str], stdin: &str) -> (bool, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("digest.toml");
    std::fs::write(&cfg, deckle_digest::config::STARTER).unwrap();
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["digest", "--config"])
        .arg(&cfg)
        .arg("subscribe")
        .args(args)
        .write_stdin(stdin)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn digest_subscribe_lists_none_on_a_starter_config() {
    let (ok, out, err) = subscribe_with_starter(&[], "");
    assert!(ok, "{err}");
    assert!(out.contains("no subscriptions"), "{out}");
}

#[test]
fn digest_subscribe_needs_a_username_for_a_new_site() {
    let (ok, _, err) =
        subscribe_with_starter(&["gazette.example", "--stdin"], "not-a-real-password\n");
    assert!(!ok);
    assert!(err.contains("--username"), "{err}");
    assert!(!err.contains("not-a-real-password"), "{err}");
}

#[test]
fn digest_subscribe_refuses_a_site_that_names_another_host() {
    for site in [
        "gazette.example@evil.com",
        "gazette.example:8443",
        "gazette.example.",
    ] {
        let (ok, _, err) = subscribe_with_starter(
            &[site, "--username", "me@x.test", "--stdin"],
            "not-a-real-password\n",
        );
        assert!(!ok, "{site} was accepted");
        assert!(
            err.contains("use a host like yourpaper.com"),
            "{site}: {err}"
        );
    }
}

#[test]
fn digest_subscribe_refuses_an_empty_password_and_saves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("digest.toml");
    std::fs::write(&cfg, deckle_digest::config::STARTER).unwrap();
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["digest", "--config"])
        .arg(&cfg)
        .args([
            "subscribe",
            "gazette.example",
            "--username",
            "me@x.test",
            "--stdin",
        ])
        .write_stdin("\n")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("the password is empty"));
    assert_eq!(
        std::fs::read_to_string(&cfg).unwrap(),
        deckle_digest::config::STARTER
    );
}

#[test]
fn digest_subscribe_normalizes_the_site_in_the_config() {
    let (ok, _, err) = subscribe_with_starter(
        &[
            "https://www.Gazette.example/",
            "--username",
            "me@x.test",
            "--forget",
        ],
        "",
    );
    assert!(!ok);
    assert!(err.contains("no subscription for gazette.example"), "{err}");
}

/// `deckle` with HOME (so the config and cache folders) under `home`.
fn deckle_at(home: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("deckle").unwrap();
    c.env("HOME", home)
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("APPDATA", home.join("AppData"));
    c
}

#[test]
fn library_init_add_and_list() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let root = tmp.path().join("Library");
    let none = deckle_at(&home).args(["library", "list"]).output().unwrap();
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("library init"));
    deckle_at(&home)
        .args(["library", "init"])
        .arg(&root)
        .assert()
        .success();
    deckle_at(&home)
        .args(["library", "add"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .assert()
        .success();
    let out = deckle_at(&home).args(["library", "list"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("Testwright, Jane  Deckle Mini Fixture  [Fixture Series #2]"),
        "{text}"
    );
    let out = deckle_at(&home)
        .args(["--json", "library", "list"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v[0]["book"]["asin"].as_str().unwrap().ends_with("DECK"));
    let scan = deckle_at(&home).args(["library", "scan"]).output().unwrap();
    assert!(scan.status.success());
    assert!(String::from_utf8_lossy(&scan.stdout).contains("1 books in"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_adds_the_book_to_the_library_and_records_the_send() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let out = tmp.path().join("out");
    deckle_at(&home)
        .args(["library", "init"])
        .arg(tmp.path().join("Library"))
        .assert()
        .success();
    deckle_at(&home)
        .args(["run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--xray", "off", "--word-wise", "off", "--to"])
        .arg(&out)
        .args(["--previewer"])
        .arg(&fake)
        .assert()
        .success();
    let list = deckle_at(&home)
        .args(["--json", "library", "list"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    let send = &v[0]["book"]["sends"][0];
    assert!(
        send["device"].as_str().unwrap().starts_with("folder:"),
        "{v}"
    );
    assert!(
        send["file"]
            .as_str()
            .unwrap()
            .ends_with("Deckle Mini Fixture.kfx")
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn kindle_books_lists_what_run_sent_and_remove_takes_it_off() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let out = tmp.path().join("out");
    deckle_at(&home)
        .args(["library", "init"])
        .arg(tmp.path().join("Library"))
        .assert()
        .success();
    deckle_at(&home)
        .args(["run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--xray", "off", "--word-wise", "off", "--to"])
        .arg(&out)
        .args(["--previewer"])
        .arg(&fake)
        .assert()
        .success();
    std::fs::write(out.join("paper.pdf"), b"%PDF").unwrap();
    let books = deckle_at(&home)
        .args(["--json", "kindle", "books", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        books.status.success(),
        "{}",
        String::from_utf8_lossy(&books.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&books.stdout).unwrap();
    let rows = v["books"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{v}");
    let kfx = rows.iter().find(|r| r["book"]["format"] == "kfx").unwrap();
    assert_eq!(kfx["book"]["title"], "Deckle Mini Fixture");
    assert!(kfx["library"].is_string(), "matched to the library: {kfx}");
    let file = kfx["book"]["file"].as_str().unwrap().to_owned();
    let text = deckle_at(&home)
        .args(["kindle", "books", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&text.stdout).contains("in library"));
    // No terminal to ask in: refused without --yes.
    let refused = deckle_at(&home)
        .args(["kindle", "remove", &file, "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(out.join(&file).exists());
    deckle_at(&home)
        .args(["kindle", "remove", &file, "--yes", "--to"])
        .arg(&out)
        .assert()
        .success();
    assert!(!out.join(&file).exists());
    let list = deckle_at(&home)
        .args(["--json", "library", "list"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(
        v[0]["book"]["sends"],
        serde_json::json!([]),
        "send forgotten"
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn library_reprocess_updates_books_sent_before_engine_stamps() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let out = tmp.path().join("out");
    let root = tmp.path().join("Library");
    deckle_at(&home)
        .args(["library", "init"])
        .arg(&root)
        .assert()
        .success();
    deckle_at(&home)
        .args(["run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--xray", "off", "--word-wise", "off", "--to"])
        .arg(&out)
        .args(["--previewer"])
        .arg(&fake)
        .assert()
        .success();
    // As a Deckle from before engine stamps would have written it.
    let sidecar = root.join("Testwright, Jane/Deckle Mini Fixture/deckle.json");
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
    assert_eq!(v["sends"][0]["stamped"], true);
    v["sends"][0].as_object_mut().unwrap().remove("stamped");
    std::fs::write(&sidecar, serde_json::to_vec(&v).unwrap()).unwrap();

    let dry = deckle_at(&home)
        .args(["library", "reprocess", "--dry-run", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&dry.stdout).into_owned();
    assert!(dry.status.success(), "{text}");
    assert!(
        text.contains("sent before Deckle tracked versions"),
        "{text}"
    );
    assert!(text.contains("1 can be updated"), "{text}");
    let unchanged: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
    assert!(unchanged["sends"][0].get("stamped").is_none());

    let done = deckle_at(&home)
        .args(["library", "reprocess", "--yes", "--previewer"])
        .arg(&fake)
        .args(["--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    let after: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
    assert_eq!(after["sends"][0]["stamped"], true);
    let kfx: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "kfx"))
        .collect();
    assert_eq!(kfx.len(), 1, "one copy");
    let again = deckle_at(&home)
        .args(["library", "reprocess", "--dry-run", "--to"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&again.stdout).contains("is current"));
}

/// No Previewer: `library reprocess` still rebuilds, through the built-in converter (no
/// up-front check). The first send is made the same way.
#[test]
fn library_reprocess_works_without_previewer() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let out = tmp.path().join("out");
    let root = tmp.path().join("Library");
    let missing = tmp.path().join("no-previewer");
    deckle_at(&home)
        .args(["library", "init"])
        .arg(&root)
        .assert()
        .success();
    deckle_at(&home)
        .env_remove("DECKLE_KINDLE_CONVERTER")
        .args(["run"])
        .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
        .args(["--xray", "off", "--word-wise", "off", "--to"])
        .arg(&out)
        .args(["--previewer"])
        .arg(&missing)
        .assert()
        .success();
    let sidecar = root.join("Testwright, Jane/Deckle Mini Fixture/deckle.json");
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
    v["sends"][0].as_object_mut().unwrap().remove("stamped");
    std::fs::write(&sidecar, serde_json::to_vec(&v).unwrap()).unwrap();

    let done = deckle_at(&home)
        .env("DECKLE_KINDLE_CONVERTER", "previewer")
        .args(["library", "reprocess", "--yes", "--previewer"])
        .arg(&missing)
        .args(["--to"])
        .arg(&out)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(done.status.success(), "{text}");
    assert!(text.contains("OK    "), "{text}");
    // The book's own warning says `previewer` stood in for Previewer; no note besides.
    assert!(
        text.contains(
            "convert: made by the built-in converter (beta); Kindle Previewer is not installed"
        ),
        "{text}"
    );
    assert!(
        !text.contains("Kindle Previewer is not installed; using the built-in converter."),
        "{text}"
    );
    let after: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sidecar).unwrap()).unwrap();
    assert_eq!(after["sends"][0]["stamped"], true);
}

/// `deckle run` on the DOCX fixture (no cover) through the fake Previewer, with `extra` flags.
#[cfg(unix)] // the fake Previewer is a shell script
fn run_docx(extra: &[&str]) -> std::process::Output {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    let docx = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/docx/deckle-mini.docx");
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("deckle")
        .unwrap()
        .arg("run")
        .arg(docx)
        .arg("--to")
        .arg(out.path())
        .arg("--previewer")
        .arg(&fake)
        .args(extra)
        .output()
        .unwrap()
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_generates_a_cover_for_a_coverless_book_unless_told_not_to() {
    let res = run_docx(&["--cover-style", "rule"]);
    let s = String::from_utf8_lossy(&res.stdout);
    assert!(res.status.success(), "{s}");
    assert!(s.contains("Cover: generated (rule)"), "{s}");

    let res = run_docx(&["--json"]);
    let v: serde_json::Value = serde_json::from_slice(&res.stdout).unwrap();
    assert!(v[0]["normalize"]["cover_generated"].is_string(), "{}", v[0]);

    let res = run_docx(&["--no-generated-cover"]);
    let s = String::from_utf8_lossy(&res.stdout);
    assert!(res.status.success(), "{s}");
    assert!(!s.contains("Cover:"), "{s}");
}

#[test]
fn run_rejects_an_unknown_cover_style() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run", "x.epub", "--cover-style", "fancy"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("classic") && err.contains("band"), "{err}");
}

#[test]
fn unknown_style_lists_valid_presets() {
    let out = Command::cargo_bin("deckle")
        .unwrap()
        .args(["run", "book.epub", "--preset", "mystery"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("academic, novel, or manual"), "{error}");
}

#[test]
#[cfg(unix)]
fn preset_defaults_and_explicit_flags_reach_the_pipeline() {
    let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../deckle-core/tests/fake_previewer/ok.sh");
    for extra in [
        vec![],
        vec![
            "--typography=false",
            "--popup-notes=false",
            "--pages",
            "off",
            "--xray",
            "off",
            "--word-wise",
            "off",
        ],
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let out = Command::cargo_bin("deckle")
            .unwrap()
            .env("HOME", tmp.path())
            .env("XDG_CONFIG_HOME", tmp.path())
            .args(["--json", "run"])
            .arg(deckle_kfx::fixtures::path("deckle-mini.epub"))
            .args(["--preset", "academic", "--to"])
            .arg(tmp.path().join("out"))
            .arg("--previewer")
            .arg(&fake)
            .args(&extra)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let r = &report[0];
        assert_eq!(r["normalize"]["style_preset"], "academic");
        assert_eq!(r["normalize"]["typography"].is_null(), !extra.is_empty());
        assert_eq!(r["normalize"]["notes"].is_null(), !extra.is_empty());
        assert_eq!(r["pages"].is_null(), !extra.is_empty());
        assert!(r["word_wise"].is_null());
    }
}

/// Email sends the EPUB, so an email-only paper needs no Kindle Previewer (the Linux container
/// has none). The send itself fails here (nothing listens on 127.0.0.1:587); that is the usual "queued, reported" path.
#[test]
fn email_only_paper_builds_without_previewer() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/deckle")
    } else if cfg!(windows) {
        home.join("AppData/deckle")
    } else {
        home.join(".config/deckle")
    };
    std::fs::create_dir_all(&dir).unwrap();
    let morgue = tmp.path().join("morgue");
    std::fs::write(
        dir.join("digest.toml"),
        format!(
            "sections = [\"horoscope\"]\n\
             [morgue]\nfolder = {morgue:?}\n\
             [email]\nenabled = true\nto = \"x@kindle.com\"\nfrom = \"me@example.com\"\n\
             smtp_host = \"127.0.0.1\"\nsmtp_port = 587\nusername = \"me\"\n"
        ),
    )
    .unwrap();
    let o = deckle_at(&home)
        .env("DECKLE_SMTP_PASSWORD", "x")
        // Never a real Previewer.
        .env("DECKLE_PREVIEWER", home.join("no-previewer"))
        .env("PATH", "/nonexistent")
        // No real drive: with a Kindle plugged in, the run sends the paper to it.
        .env("DECKLE_MOUNTS", home.join("no-drives"))
        // Today: the Morgue keeps only a build for the day it is made.
        .args(["--json", "digest", "run"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!err.contains("Kindle Previewer is not installed"), "{err}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!("{e}: {}\n{err}", String::from_utf8_lossy(&o.stdout));
    });
    let notes = v["build"]["notes"].to_string();
    assert!(notes.contains("no Kindle copy"), "{notes}");
    let kept: Vec<_> = std::fs::read_dir(&morgue)
        .unwrap()
        .flat_map(|year| std::fs::read_dir(year.unwrap().path()).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".epub"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
}

#[test]
fn ai_extras_without_an_llm_fail_before_any_work() {
    for flag in ["--recaps", "--book-summary", "--series-recap"] {
        let out = Command::cargo_bin("deckle")
            .unwrap()
            .args([
                "run",
                "/nonexistent/book.epub",
                "--to",
                "/nonexistent/out",
                flag,
            ])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{flag}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.contains("--recaps, --book-summary and --series-recap need --llm"),
            "{flag}: {err}"
        );
    }
}
