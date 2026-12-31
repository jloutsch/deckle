// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;

use deckle_core::deliver::Target;
use deckle_core::pipeline::{RunOptions, RunReport, XRayMode, run};
use deckle_kfx::convert::CdeType;

#[cfg(unix)]
fn fake(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fake_previewer")
        .join(name)
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_fake_previewer_delivers_a_kfx_to_a_folder() {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: Some(None),
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(report.info.title, "Deckle Mini Fixture");
    assert!(report.normalize.cover_converted_to_jpeg);
    let delivered = report.delivered.clone().expect("delivered");
    assert_eq!(
        delivered,
        out.path()
            .join("Testwright, Jane - Deckle Mini Fixture.kfx")
    );
    let bytes = std::fs::read(&delivered).unwrap();
    assert!(bytes.starts_with(b"CONT"));
    let doc = deckle_kfx::container::read_kfx(&bytes).unwrap();
    // a generated, recognizable ASIN was stamped and the book is PDOC
    let md = doc
        .fragments
        .get_single(&deckle_kfx::ion::Sym::new("$490"))
        .unwrap();
    let s = format!("{:?}", md.value);
    assert!(s.contains("B0") && s.contains("DECK"), "{s}");
    assert!(s.contains("PDOC"));
    assert_eq!(report.pages, Some(45));
    assert_eq!(
        report.end_position,
        deckle_kfx::text::content_runs(&bytes).ok().map(|(_, e)| e),
        "pipeline_reports_end"
    );
    assert!(report.end_position.is_some());
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    for stage in ["inspect", "normalize", "convert", "repackage", "deliver"] {
        assert!(
            report.stage_ms.contains_key(stage),
            "missing timing for {stage}"
        );
    }
    // the JSON report round-trips
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("\"title\":\"Deckle Mini Fixture\""));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn enhanced_typesetting_refusal_is_reported_not_downgraded() {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("unsupported.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    let err = report.error.expect("error");
    assert!(err.starts_with("convert: "), "{err}");
    assert!(
        err.contains("Fixed layout books are not supported"),
        "{err}"
    );
    assert!(report.delivered.is_none());
}

#[cfg(unix)]
fn docx_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/docx/deckle-mini.docx")
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_word_document_runs_through_the_whole_pipeline() {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: true,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&docx_fixture(), &opts);
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(report.input, docx_fixture());
    // Metadata comes from the document, through the imported EPUB.
    assert_eq!(report.info.title, "Deckle Mini Document");
    assert_eq!(report.info.creators[0].name, "Jane Testwright");
    assert_eq!(report.info.toc.len(), 4);
    let delivered = report.delivered.clone().expect("delivered");
    // (the fake Previewer always returns the mini fixture's KPF, so the name is not checked)
    assert_eq!(delivered.parent(), Some(out.path()));
    assert!(std::fs::read(&delivered).unwrap().starts_with(b"CONT"));
    for stage in [
        "import",
        "inspect",
        "normalize",
        "convert",
        "repackage",
        "deliver",
    ] {
        assert!(report.stage_ms.contains_key(stage), "missing {stage}");
    }
    let work = report.work_dir.clone().expect("kept work dir");
    assert!(work.join("imported.epub").is_file());
    std::fs::remove_dir_all(work).ok();
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_broken_word_document_fails_at_import() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("notes.docx");
    std::fs::write(&bad, b"not really a document").unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(dir.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&bad, &opts);
    let err = report.error.expect("error");
    assert_eq!(
        err,
        "import: not a Word document: the file is not a zip archive"
    );
    assert!(!report.stage_ms.contains_key("inspect"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_plain_text_file_runs_through_the_whole_pipeline() {
    let txt =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/txt/gutenberg-mini.txt");
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: true,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&txt, &opts);
    assert_eq!(report.error, None, "{report:?}");
    // Metadata comes from the Gutenberg header, through the imported EPUB.
    assert_eq!(report.info.title, "The Deckle Mini Novel");
    assert_eq!(report.info.creators[0].name, "Ada Testwright");
    assert_eq!(report.info.toc.len(), 6);
    let delivered = report.delivered.clone().expect("delivered");
    assert!(std::fs::read(&delivered).unwrap().starts_with(b"CONT"));
    assert!(report.stage_ms.contains_key("import"));
    let work = report.work_dir.clone().expect("kept work dir");
    assert!(work.join("imported.epub").is_file());
    std::fs::remove_dir_all(work).ok();
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_text_pdf_runs_through_the_whole_pipeline_with_a_quality_note() {
    // Needs PDFium: tools/fetch-pdfium.sh, or DECKLE_PDFIUM.
    let pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf/book.pdf");
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: true,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&pdf, &opts);
    assert_eq!(report.error, None, "{report:?}");
    // The imported EPUB passed inspect: metadata and contents came through it.
    assert_eq!(report.info.title, "A Small Book");
    assert_eq!(report.info.creators[0].name, "B. Writer");
    assert_eq!(report.info.toc.len(), 2);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("reflowed from a PDF")),
        "{:?}",
        report.warnings
    );
    assert!(report.delivered.is_some());
    let work = report.work_dir.clone().expect("kept work dir");
    assert!(work.join("imported.epub").is_file());
    std::fs::remove_dir_all(work).ok();
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn an_empty_text_file_fails_at_import() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.txt");
    std::fs::write(&empty, b"\n\n").unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(dir.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&empty, &opts);
    assert_eq!(
        report.error.as_deref(),
        Some("import: the text file is empty")
    );
    assert!(!report.stage_ms.contains_key("inspect"));
}

#[test]
fn size_warning_text() {
    let mut r = RunReport::default();
    r.push_size_warning(25_467_398);
    assert_eq!(
        r.warnings,
        vec!["KFX is 25.5 MB; some devices lock up above 16 MB".to_string()]
    );
    let mut small = RunReport::default();
    small.push_size_warning(10 * 1024 * 1024);
    assert!(small.warnings.is_empty());
}

/// Real Previewer end to end, opt-in.
#[test]
fn real_previewer_end_to_end() {
    if std::env::var("DECKLE_PREVIEWER_REAL").ok().as_deref() != Some("1") {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: Some(None),
        target: Target::Folder(out.path().to_path_buf()),
        previewer: None,
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(report.error, None, "{report:?}");
    assert!(report.delivered.unwrap().exists());
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn missing_media_notice_from_previewer_reaches_the_report() {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("notice.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(report.error, None);
    assert!(
        report.warnings.iter().any(|w| w.contains("W14010")),
        "{:?}",
        report.warnings
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_progress_reports_each_stage_in_order() {
    use deckle_core::pipeline::run_with_progress;
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let mut seen: Vec<&'static str> = Vec::new();
    let report = run_with_progress(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        &opts,
        &mut |stage| seen.push(stage),
    );
    assert_eq!(report.error, None);
    assert_eq!(
        seen,
        ["inspect", "normalize", "convert", "repackage", "deliver"],
        "PDOC books get no enrich stage"
    );
}

#[test]
#[cfg(unix)]
fn ebok_runs_enrich_and_ships_the_xray_sidecar() {
    use deckle_core::pipeline::run_with_progress;
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Ebok,
        cde_override: Some(CdeType::Ebok),
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let mut seen: Vec<&'static str> = Vec::new();
    let report = run_with_progress(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        &opts,
        &mut |stage| seen.push(stage),
    );
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(
        seen,
        [
            "inspect",
            "normalize",
            "convert",
            "repackage",
            "enrich",
            "deliver"
        ]
    );
    // the mini fixture is chapter one of Pride and Prejudice: three recurring names
    let x = report.xray.as_ref().expect("xray summary");
    assert_eq!((x.people, x.terms, x.source.as_str()), (3, 0, "basic"));
    let asin = report.asin.clone().unwrap();
    let sdr = report.delivered.clone().unwrap().with_extension("sdr");
    let asc = sdr.join(format!("XRAY.entities.{asin}.asc"));
    assert!(asc.exists(), "{asc:?}");
    let db = rusqlite::Connection::open(&asc).unwrap();
    let labels: Vec<String> = db
        .prepare("SELECT label FROM entity WHERE id > 0 ORDER BY label")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(labels, ["Mr. Bennet", "Mr. Bingley", "Mrs. Bennet"]);
    let mut off = opts.clone();
    off.xray = XRayMode::Off;
    let mut seen: Vec<&'static str> = Vec::new();
    run_with_progress(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        &off,
        &mut |s| seen.push(s),
    );
    assert!(!seen.contains(&"enrich"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn run_with_progress_stops_at_the_failing_stage() {
    use deckle_core::pipeline::run_with_progress;
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("failed.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let mut seen: Vec<&'static str> = Vec::new();
    let report = run_with_progress(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        &opts,
        &mut |stage| seen.push(stage),
    );
    assert!(report.error.unwrap().starts_with("convert: "));
    assert_eq!(seen, ["inspect", "normalize", "convert"]);
}

#[test]
#[cfg(unix)]
fn mass_storage_target_gets_ebok_and_a_thumbnail_by_the_cover_rule() {
    use deckle_core::cover_rule::AsinChoice;
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("documents")).unwrap();
    std::fs::create_dir_all(root.path().join("system/thumbnails")).unwrap();
    std::fs::write(
        root.path().join("system/version.txt"),
        "Kindle 5.16.2.1.1 (4184940002)\n",
    )
    .unwrap();
    let device = deckle_core::deliver::detect_in(&[root.path().to_path_buf()]).remove(0);
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc, // ignored: the rule decides unless cde_override is set
        cde_override: None,
        asin: None,
        pages: None,
        target: Target::MassStorage(device),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(report.error, None, "{report:?}");
    let decision = report.decision.as_ref().expect("decision");
    assert_eq!(decision.cde, CdeType::Ebok);
    assert!(decision.write_thumbnail);
    assert_eq!(decision.asin, AsinChoice::Generated);
    assert_eq!(report.cde_type.as_deref(), Some("EBOK"));
    assert_eq!(report.firmware.as_deref(), Some("5.16.2.1.1"));
    assert!(
        !report.warnings.iter().any(|w| w.contains("over MTP")),
        "no MTP rows on a mass-storage Kindle: {:?}",
        report.warnings
    );
    let asin = report.asin.clone().unwrap();
    let thumb = root.path().join(format!(
        "system/thumbnails/thumbnail_{asin}_EBOK_portrait.jpg"
    ));
    assert!(thumb.exists(), "{thumb:?}");
    let img = image::load_from_memory(&std::fs::read(&thumb).unwrap()).unwrap();
    assert_eq!(img.height(), 500);
}

#[test]
#[cfg(unix)]
fn folder_target_is_pdoc_and_an_override_wins() {
    let out = tempfile::tempdir().unwrap();
    let mut opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: None,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let r = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(r.decision.unwrap().cde, CdeType::Pdoc);
    opts.cde_override = Some(CdeType::Ebok);
    let r = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    let d = r.decision.unwrap();
    assert_eq!(d.cde, CdeType::Ebok);
    assert!(d.reason.contains("override"));
}

/// A long read in `deckle digest run` is built into a folder and queued: the device is
/// unknown, so it ships as PDOC and X-Ray and Word Wise are never built (no `.sdr` to lose).
#[test]
#[cfg(unix)]
fn a_folder_build_asking_for_xray_and_word_wise_ships_no_sidecars() {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: None,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: Some(Default::default()),
        replaces: Vec::new(),
        originals: None,
    };
    let r = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(r.error, None, "{r:?}");
    assert_eq!(r.decision.as_ref().unwrap().cde, CdeType::Pdoc);
    assert!(r.xray.is_none() && r.word_wise.is_none(), "{r:?}");
    let kfx = r.delivered.unwrap();
    assert!(!kfx.with_extension("sdr").exists());
}

#[test]
fn a_failed_xray_is_a_warning_not_a_failed_run() {
    use deckle_core::deliver::DeliverOptions;
    use deckle_core::pipeline::attach_xray;
    let mut report = RunReport::default();
    let mut opts = DeliverOptions::default();
    attach_xray(&mut report, &mut opts, Err("no position map".into()));
    assert_eq!(report.error, None);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.starts_with("X-Ray skipped: no position map")),
        "{:?}",
        report.warnings
    );
    assert!(opts.sidecars.is_empty());
    assert!(report.xray.is_none());
}

#[test]
#[cfg(unix)]
fn an_ebok_book_ships_a_word_wise_sidecar_and_deckles_dictionary() {
    use deckle_core::wordwise::WordWiseOptions;
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ww.sqlite");
    let conn = deckle_wordwise::lexicon::create(&db, "test").unwrap();
    conn.execute_batch(
        "INSERT INTO senses VALUES (1, 'universally', 'adverb', 'everywhere', 'everywhere', NULL, 4);
         INSERT INTO forms VALUES ('universally', 1);",
    )
    .unwrap();
    drop(conn);
    let out = tmp.path().join("out");
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: Some(CdeType::Ebok),
        asin: Some("B0WWTESTDK".into()),
        pages: None,
        target: Target::Folder(out.clone()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: Some(WordWiseOptions {
            level: 5,
            database: Some(db),
            cache_dir: tmp.path().join("cache"),
        }),
        replaces: Vec::new(),
        originals: None,
    };
    let mut seen = Vec::new();
    let r = deckle_core::pipeline::run_with_progress(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        &opts,
        &mut |s| seen.push(s),
    );
    assert_eq!(r.error, None, "{r:?}");
    assert!(seen.contains(&"enrich"));
    let ww = r.word_wise.expect("word wise summary");
    assert_eq!(ww.dictionary, "deckle");
    assert!(ww.hints >= 10, "{ww:?}"); // the fixture repeats the sentence
    let sdr = r.delivered.unwrap().with_extension("sdr");
    let kll = sdr.join("LanguageLayer.en.B0WWTESTDK.kll");
    let c = rusqlite::Connection::open(&kll).unwrap();
    let acr: String = c
        .query_row("SELECT value FROM metadata WHERE key = 'acr'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(!acr.is_empty());
    assert!(out.join("system/kll/kll.en.zh.klld").exists());
    assert!(r.xray.is_none());
}

/// Enrichment is source-agnostic (spec 2026-10-21-source-agnostic-enrichment): a Word document
/// built as EBOK gets X-Ray and Word Wise exactly like an EPUB, because `enrich` reads the KFX.
#[test]
#[cfg(unix)]
fn a_word_document_built_as_ebok_ships_xray_and_word_wise_sidecars() {
    use deckle_core::pipeline::run_with_progress;
    use deckle_core::wordwise::WordWiseOptions;
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ww.sqlite");
    let conn = deckle_wordwise::lexicon::create(&db, "test").unwrap();
    conn.execute_batch(
        "INSERT INTO senses VALUES (1, 'universally', 'adverb', 'everywhere', 'everywhere', NULL, 4);
         INSERT INTO forms VALUES ('universally', 1);",
    )
    .unwrap();
    drop(conn);
    let out = tmp.path().join("out");
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Ebok,
        cde_override: Some(CdeType::Ebok),
        asin: Some("B0DOCXTEST".into()),
        pages: None,
        target: Target::Folder(out.clone()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: Some(WordWiseOptions {
            level: 5,
            database: Some(db),
            cache_dir: tmp.path().join("cache"),
        }),
        replaces: Vec::new(),
        originals: None,
    };
    let mut seen: Vec<&'static str> = Vec::new();
    let r = run_with_progress(&docx_fixture(), &opts, &mut |s| seen.push(s));
    assert_eq!(r.error, None, "{r:?}");
    assert_eq!(
        seen,
        [
            "import",
            "inspect",
            "normalize",
            "convert",
            "repackage",
            "enrich",
            "deliver"
        ]
    );
    // metadata is the document's, through the imported EPUB
    assert_eq!(r.info.title, "Deckle Mini Document");
    assert_eq!(r.decision.as_ref().unwrap().cde, CdeType::Ebok);
    // (the fake Previewer always returns the mini fixture's KPF: three recurring names)
    let x = r.xray.as_ref().expect("xray summary");
    assert_eq!((x.people, x.source.as_str()), (3, "basic"));
    let ww = r.word_wise.as_ref().expect("word wise summary");
    assert_eq!(ww.dictionary, "deckle");
    assert!(ww.hints >= 1, "{ww:?}");
    let sdr = r.delivered.clone().unwrap().with_extension("sdr");
    let asc = sdr.join("XRAY.entities.B0DOCXTEST.asc");
    assert!(asc.exists(), "{asc:?}");
    let kll = sdr.join("LanguageLayer.en.B0DOCXTEST.kll");
    assert!(kll.exists(), "{kll:?}");
    assert!(out.join("system/kll/kll.en.zh.klld").exists());
}

/// `kfx` with its container id and `kfxgen_payload_sha1` value zeroed.
#[cfg(unix)]
fn without_container_id(mut kfx: Vec<u8>) -> Vec<u8> {
    let id = deckle_kfx::container::read_kfx(&kfx).unwrap().container_id;
    let sha_key = b"kfxgen_payload_sha1\",value:\"";
    let mut blank = |needle: &[u8], skip: usize, len: usize| {
        let mut i = 0;
        while let Some(at) = kfx[i..].windows(needle.len()).position(|w| w == needle) {
            let from = i + at + skip;
            kfx[from..from + len].fill(b'0');
            i = from + len;
        }
    };
    blank(id.as_bytes(), 0, id.len());
    blank(sha_key, sha_key.len(), 40);
    kfx
}

/// Device-aware build §4.1: `run` is `finish(prepare(..))`, so splitting at the KPF changes
/// nothing a folder (or a Kindle) receives.
#[test]
#[cfg(unix)]
fn prepare_then_finish_to_a_folder_is_byte_identical_to_run() {
    use deckle_core::deliver::Conn;
    use deckle_core::pipeline::{finish, prepare};
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("run"), tmp.path().join("split"));
    let opts = |dir: &std::path::Path| RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: None,
        asin: None,
        pages: Some(None),
        target: Target::Folder(dir.to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Auto,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let epub = deckle_kfx::fixtures::path("deckle-mini.epub");
    let whole = run(&epub, &opts(&a));
    assert_eq!(whole.error, None, "{whole:?}");

    let split_opts = opts(&b);
    let mut stages = Vec::new();
    let prepared = prepare(&epub, &split_opts, &mut |s| stages.push(s)).expect("prepared");
    assert_eq!(stages, ["inspect", "normalize", "convert"]);
    assert!(prepared.book.exists());
    let report = finish(
        &prepared,
        &mut Conn::new(&split_opts.target),
        &split_opts,
        &mut |s| stages.push(s),
    );
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(
        stages,
        ["inspect", "normalize", "convert", "repackage", "deliver"]
    );
    let (x, y) = (whole.delivered.unwrap(), report.delivered.unwrap());
    assert_eq!(x.file_name(), y.file_name());
    // Every build draws a fresh random container id, and the payload digest covers it (two
    // `run`s differ there too): blank both, then every other byte must match.
    let (x, y) = (std::fs::read(&x).unwrap(), std::fs::read(&y).unwrap());
    assert_eq!(x.len(), y.len());
    assert!(
        without_container_id(x) == without_container_id(y),
        "the split build differs from run's"
    );
    assert_eq!(whole.asin, report.asin);
    assert_eq!(whole.pages, report.pages);
    assert_eq!(whole.warnings, report.warnings);
    assert_eq!(whole.info, report.info);
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_send_replaces_deckles_older_copy_under_another_name() {
    use deckle_kfx::convert::{ConvertOptions, kpf_to_kfx};
    let out = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::path("deckle-mini.epub");
    let info = deckle_core::inspect::inspect(&epub).unwrap();
    let asin = deckle_kfx::metadata::generate_asin(&deckle_core::pipeline::asin_seed(&info));
    // Deckle's copy from before a title fix, with its sidecars; and a store book.
    let kpf = deckle_kfx::fixtures::path("deckle-mini.kpf");
    let old = kpf_to_kfx(
        &kpf,
        &ConvertOptions {
            asin: Some(asin.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(out.path().join("Old Title.kfx"), &old.bytes).unwrap();
    std::fs::create_dir_all(out.path().join("Old Title.sdr")).unwrap();
    std::fs::write(out.path().join("Old Title.sdr/x.asc"), b"x").unwrap();
    let store = std::fs::read(deckle_kfx::fixtures::path("deckle-mini-pdoc.golden.kfx")).unwrap();
    std::fs::write(out.path().join("Store.kfx"), &store).unwrap();
    // The library's record names one more (an MTP-style hint); one that's gone is ignored.
    std::fs::write(out.path().join("Renamed by hand.kfx"), &store).unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: vec!["Renamed by hand.kfx".into(), "Long gone.kfx".into()],
        originals: None,
    };
    let report = run(&epub, &opts);
    assert_eq!(report.error, None, "{report:?}");
    let mut replaced = report.replaced.clone();
    replaced.sort();
    assert_eq!(replaced, ["Old Title.kfx", "Renamed by hand.kfx"]);
    let mut left: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["Store.kfx", "Testwright, Jane - Deckle Mini Fixture.kfx"]
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_send_keeps_another_book_that_shares_its_generated_asin() {
    use deckle_kfx::convert::{ConvertOptions, kpf_to_kfx};
    // Generated ASINs have four characters of hash: two books can share one (issue #42).
    assert_eq!(
        deckle_kfx::metadata::generate_asin(b"urn:isbn:9780140000161"),
        deckle_kfx::metadata::generate_asin(b"urn:isbn:9780140000643")
    );
    let out = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::path("deckle-mini.epub");
    let info = deckle_core::inspect::inspect(&epub).unwrap();
    let asin = deckle_kfx::metadata::generate_asin(&deckle_core::pipeline::asin_seed(&info));
    // Another book, with its own title and author, that happens to have this book's ASIN.
    let other = kpf_to_kfx(
        &deckle_kfx::fixtures::path("deckle-mini.kpf"),
        &ConvertOptions {
            asin: Some(asin.clone()),
            title: Some("A Different Book".into()),
            authors: Some(vec!["Someone Else".into()]),
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(
        out.path().join("Else, Someone - A Different Book.kfx"),
        &other.bytes,
    )
    .unwrap();
    std::fs::create_dir_all(out.path().join("Else, Someone - A Different Book.sdr")).unwrap();
    std::fs::write(
        out.path()
            .join("Else, Someone - A Different Book.sdr/x.asc"),
        b"x",
    )
    .unwrap();
    let opts = RunOptions {
        keep_work_dir: false,
        ..fill_opts(out.path(), false)
    };
    let report = run(&epub, &opts);
    assert_eq!(report.error, None, "{report:?}");
    assert!(report.replaced.is_empty(), "{:?}", report.replaced);
    assert!(
        out.path()
            .join("Else, Someone - A Different Book.sdr/x.asc")
            .exists()
    );
    let mut left: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "Else, Someone - A Different Book.kfx",
            "Else, Someone - A Different Book.sdr",
            "Testwright, Jane - Deckle Mini Fixture.kfx"
        ]
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("Else, Someone - A Different Book.kfx")),
        "{:?}",
        report.warnings
    );
}

/// Options for the mini fixture through the fake Previewer to a folder, with the metadata fill
/// on or off.
#[cfg(unix)]
fn fill_opts(out: &std::path::Path, metadata_fill: bool) -> RunOptions {
    RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: true,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    }
}

/// prepare (with `fetch` for the metadata fill) and finish to the folder.
#[cfg(unix)]
fn run_filling(
    opts: &RunOptions,
    fetch: &mut deckle_core::matcher::Fetcher,
) -> deckle_core::pipeline::RunReport {
    let prepared = deckle_core::pipeline::prepare_with(
        &deckle_kfx::fixtures::path("deckle-mini.epub"),
        opts,
        &mut |_| {},
        fetch,
    )
    .expect("prepared");
    deckle_core::pipeline::finish(
        &prepared,
        &mut deckle_core::deliver::Conn::new(&opts.target),
        opts,
        &mut |_| {},
    )
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn with_the_metadata_fill_off_the_pipeline_makes_no_request() {
    let out = tempfile::tempdir().unwrap();
    let opts = fill_opts(out.path(), false);
    let report = run_filling(&opts, &mut |url: &str| -> Result<String, String> {
        panic!("the metadata fill is off but the pipeline fetched {url}")
    });
    assert_eq!(report.error, None, "{report:?}");
    assert!(report.delivered.is_some());
    assert_eq!(report.metadata_fill, None);
    assert!(!report.stage_ms.contains_key("fill"));
    assert_eq!(report.info.description, None);
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn with_the_metadata_fill_on_empty_fields_reach_the_epub_previewer_converts() {
    let out = tempfile::tempdir().unwrap();
    let opts = fill_opts(out.path(), true);
    let mut urls = Vec::new();
    let report = run_filling(&opts, &mut |url: &str| {
        urls.push(url.to_owned());
        if url.starts_with("https://openlibrary.org/search.json?") {
            Ok(r#"{"docs":[{"key":"/works/OL1W","title":"Deckle Mini Fixture","author_name":["Jane Testwright"]}]}"#.into())
        } else if url == "https://openlibrary.org/works/OL1W.json" {
            Ok(r#"{"description":{"type":"/type/text","value":"A tiny book."},"subjects":["Testing"]}"#.into())
        } else {
            Err(format!("unexpected {url}"))
        }
    });
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(urls.len(), 2, "{urls:?}");
    assert_eq!(
        report.metadata_fill,
        Some(deckle_core::metadata_fill::FillOutcome::Filled {
            fields: vec!["description", "subjects"],
            source: "search",
        })
    );
    assert_eq!(report.info.description.as_deref(), Some("A tiny book."));
    // The book's own title, author and series are kept.
    assert_eq!(report.info.title, "Deckle Mini Fixture");
    assert_eq!(report.info.creators[0].name, "Jane Testwright");
    assert_eq!(report.info.series.as_ref().unwrap().name, "Fixture Series");
    let work = report.work_dir.clone().expect("kept work dir");
    let normalized = deckle_core::inspect::inspect(&work.join("normalized.epub")).unwrap();
    assert_eq!(normalized.description.as_deref(), Some("A tiny book."));
    assert_eq!(normalized.subjects, vec!["Testing".to_owned()]);
    assert!(report.stage_ms.contains_key("fill"));
    let _ = std::fs::remove_dir_all(work);
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_failed_metadata_lookup_is_a_warning_and_the_book_still_converts() {
    for body in [
        Err::<String, String>("Connection refused".into()),
        Ok("not json".into()),
    ] {
        let out = tempfile::tempdir().unwrap();
        let opts = fill_opts(out.path(), true);
        let report = run_filling(&opts, &mut |_: &str| body.clone());
        assert_eq!(report.error, None, "{report:?}");
        assert!(report.delivered.as_ref().is_some_and(|d| d.is_file()));
        assert!(
            matches!(
                report.metadata_fill,
                Some(deckle_core::metadata_fill::FillOutcome::Error { .. })
            ),
            "{:?}",
            report.metadata_fill
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.starts_with("metadata lookup failed: ")),
            "{:?}",
            report.warnings
        );
        assert_eq!(report.info.description, None);
        if let Some(w) = report.work_dir {
            let _ = std::fs::remove_dir_all(w);
        }
    }
}

/// The DOCX fixture through the pipeline with the work dir kept; returns the report and the
/// normalized EPUB's bytes.
#[cfg(unix)] // the fake Previewer is a shell script
fn docx_normalized(
    generated_cover: Option<Option<deckle_core::pipeline::CoverTemplate>>,
) -> (RunReport, Vec<u8>) {
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        cover: Default::default(),
        generated_cover,
        keep_work_dir: true,
        ..fill_opts(out.path(), false)
    };
    let report = run(&docx_fixture(), &opts);
    assert_eq!(report.error, None, "{report:?}");
    let work = report.work_dir.clone().expect("kept work dir");
    let bytes = std::fs::read(work.join("normalized.epub")).unwrap();
    std::fs::remove_dir_all(work).ok();
    (report, bytes)
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_word_document_gets_a_generated_cover() {
    let (report, epub) = docx_normalized(Some(None));
    let style = report.normalize.cover_generated.clone().expect("generated");
    assert!(
        style
            .parse::<deckle_core::pipeline::CoverTemplate>()
            .is_ok(),
        "{style}"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.epub");
    std::fs::write(&path, &epub).unwrap();
    let info = deckle_core::inspect::inspect(&path).unwrap();
    assert_eq!(info.cover_href.as_deref(), Some("deckle-cover.jpg"));
    // The same book always gets the same cover.
    assert_eq!(docx_normalized(Some(None)).1, epub);
    // An explicit style wins over the hash.
    let (r, _) = docx_normalized(Some(Some(deckle_core::pipeline::CoverTemplate::Rule)));
    assert_eq!(r.normalize.cover_generated.as_deref(), Some("rule"));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn with_generated_covers_off_a_word_document_normalizes_as_before() {
    let (report, epub) = docx_normalized(None);
    assert_eq!(report.normalize.cover_generated, None);
    // Today's output: the imported EPUB normalized with the default options.
    let dir = tempfile::tempdir().unwrap();
    let (imported, before) = (dir.path().join("i.epub"), dir.path().join("b.epub"));
    deckle_docx::convert(&docx_fixture(), &imported).unwrap();
    deckle_core::normalize::normalize(&imported, &before, &Default::default()).unwrap();
    assert_eq!(epub, std::fs::read(before).unwrap());
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn an_epub_with_a_cover_normalizes_the_same_with_generated_covers_on_or_off() {
    let normalized = |generated_cover| {
        let out = tempfile::tempdir().unwrap();
        let opts = RunOptions {
            cover: Default::default(),
            generated_cover,
            keep_work_dir: true,
            ..fill_opts(out.path(), false)
        };
        let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
        assert_eq!(report.normalize.cover_generated, None);
        let work = report.work_dir.clone().expect("kept work dir");
        let bytes = std::fs::read(work.join("normalized.epub")).unwrap();
        std::fs::remove_dir_all(work).ok();
        bytes
    };
    assert_eq!(normalized(Some(None)), normalized(None));
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn a_bound_book_runs_through_the_whole_pipeline() {
    use deckle_core::bind::{BindOptions, Part, bind};
    let tmp = tempfile::tempdir().unwrap();
    let txt = deckle_core::import::import(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/txt/gutenberg-mini.txt"),
        tmp.path(),
        "txt.epub",
    )
    .unwrap()
    .unwrap();
    let bound = tmp.path().join("bound.epub");
    bind(
        &[
            Part {
                epub: deckle_kfx::fixtures::path("deckle-mini.epub"),
                title: None,
            },
            Part {
                epub: txt.epub,
                title: None,
            },
        ],
        &BindOptions {
            title: "Two in One".into(),
            author: None,
        },
        &bound,
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let opts = RunOptions {
        kindle_converter: KindleConverter::Previewer,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.path().to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let report = run(&bound, &opts);
    assert_eq!(report.error, None, "{report:?}");
    assert_eq!(report.info.title, "Two in One");
    assert!(report.delivered.is_some());
}

#[test]
#[cfg(unix)]
fn markdown_file_and_folder_run_through_import_and_delivery() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/markdown");
    for (source, title) in [("mini.md", "Deckle Markdown Mini"), ("notes", "notes")] {
        let out = tempfile::tempdir().unwrap();
        let opts = fill_opts(out.path(), false);
        let mut stages = Vec::new();
        let r = deckle_core::pipeline::run_with_progress(&fixtures.join(source), &opts, &mut |s| {
            stages.push(s)
        });
        assert_eq!(r.error, None, "{r:?}");
        assert_eq!(r.info.title, title);
        assert_eq!(stages.first(), Some(&"import"));
        assert!(r.delivered.as_ref().unwrap().exists());
        assert!(r.work_dir.as_ref().unwrap().join("imported.epub").exists());
        if source == "notes" {
            assert!(r.warnings.iter().any(|w| w.contains("Missing")));
        }
        std::fs::remove_dir_all(r.work_dir.unwrap()).unwrap();
    }
}

#[test]
#[cfg(unix)]
#[ignore = "requires installed Kindle Previewer; run explicitly for import validation"]
fn markdown_real_previewer_smoke() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/markdown");
    for source in ["mini.md", "notes"] {
        let out = tempfile::tempdir().unwrap();
        let mut opts = fill_opts(out.path(), false);
        opts.previewer = None;
        opts.keep_work_dir = false;
        let report = run(&fixtures.join(source), &opts);
        assert_eq!(report.error, None, "{source}: {report:?}");
        let bytes = std::fs::read(report.delivered.unwrap()).unwrap();
        assert!(deckle_kfx::container::read_kfx(&bytes).is_ok());
    }
}

#[test]
#[cfg(unix)]
fn built_in_presets_reach_normalization_and_select_stage_defaults() {
    use deckle_core::preset::Preset;
    let out = tempfile::tempdir().unwrap();
    for preset in [Preset::Academic, Preset::Novel, Preset::Manual] {
        let mut opts = RunOptions {
            kindle_converter: KindleConverter::Previewer,
            recaps: None,
            preset: None,
            cover: Default::default(),
            cde_type: CdeType::Pdoc,
            asin: None,
            pages: Some(None),
            target: Target::Folder(out.path().to_path_buf()),
            previewer: Some(fake("ok.sh")),
            keep_work_dir: false,
            cde_override: None,
            amazon_match: false,
            generated_cover: Some(None),
            metadata_fill: false,
            typography: false,
            popup_notes: false,
            verified_real_asin: false,
            xray: XRayMode::Auto,
            llm: None,
            wikipedia: false,
            word_wise: None,
            replaces: Vec::new(),
            originals: None,
        };
        preset.apply(&mut opts);
        assert_eq!(opts.pages, Some(None));
        assert_eq!(
            opts.xray,
            if preset == Preset::Novel {
                XRayMode::Auto
            } else {
                XRayMode::Off
            }
        );
        assert!(opts.word_wise.is_none());
        assert!(!opts.amazon_match && !opts.metadata_fill && !opts.wikipedia && opts.llm.is_none());
        assert!(opts.cde_override.is_none());
        let report = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
        assert_eq!(report.error, None, "{report:?}");
        assert_eq!(report.normalize.style_preset, Some(preset));
        assert_eq!(
            report.normalize.typography.is_some(),
            preset != Preset::Manual
        );
        assert_eq!(report.normalize.notes.is_some(), preset != Preset::Manual);
        assert!(report.pages.is_some());
    }
}

#[test]
#[cfg(unix)]
fn fb2_and_zipped_fb2_run_through_import_and_delivery() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/fb2");
    for source in ["mini.fb2", "mini.fb2.zip"] {
        let out = tempfile::tempdir().unwrap();
        let opts = fill_opts(out.path(), false);
        let mut stages = Vec::new();
        let r = deckle_core::pipeline::run_with_progress(&fixtures.join(source), &opts, &mut |s| {
            stages.push(s)
        });
        assert_eq!(r.error, None, "{r:?}");
        assert_eq!(r.info.title, "The Deckle FB2 Mini");
        let creators: Vec<&str> = r.info.creators.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(creators, ["Ada K. Testwright", "Typesetter"]);
        let series = r.info.series.as_ref().unwrap();
        assert_eq!(
            (series.name.as_str(), series.index),
            ("Deckle Fixtures", Some(2.0))
        );
        assert!(r.info.cover_href.is_some());
        assert_eq!(stages.first(), Some(&"import"));
        assert!(r.delivered.as_ref().unwrap().exists());
        std::fs::remove_dir_all(r.work_dir.unwrap()).unwrap();
    }
}

#[test]
#[cfg(unix)]
#[ignore = "requires installed Kindle Previewer; run explicitly for import validation"]
fn fb2_real_previewer_smoke() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/fb2");
    for source in ["mini.fb2", "cp1251.fb2"] {
        let out = tempfile::tempdir().unwrap();
        let mut opts = fill_opts(out.path(), false);
        opts.previewer = None;
        opts.keep_work_dir = false;
        let report = run(&fixtures.join(source), &opts);
        assert_eq!(report.error, None, "{source}: {report:?}");
        let bytes = std::fs::read(report.delivered.unwrap()).unwrap();
        assert!(deckle_kfx::container::read_kfx(&bytes).is_ok());
    }
}

#[test]
#[cfg(unix)]
fn odt_and_flat_odt_run_through_import_and_delivery() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/odt");
    for source in ["mini.odt", "mini.fodt"] {
        let out = tempfile::tempdir().unwrap();
        let opts = fill_opts(out.path(), false);
        let mut stages = Vec::new();
        let r = deckle_core::pipeline::run_with_progress(&fixtures.join(source), &opts, &mut |s| {
            stages.push(s)
        });
        assert_eq!(r.error, None, "{r:?}");
        assert_eq!(r.info.title, "The Deckle ODT Mini");
        let creators: Vec<&str> = r.info.creators.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(creators, ["Ada Testwright"]);
        assert_eq!(r.info.language, "en-US");
        assert_eq!(stages.first(), Some(&"import"));
        assert!(r.delivered.as_ref().unwrap().exists());
        std::fs::remove_dir_all(r.work_dir.unwrap()).unwrap();
    }
}

#[test]
#[cfg(unix)]
#[ignore = "requires installed Kindle Previewer; run explicitly for import validation"]
fn odt_real_previewer_smoke() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/odt");
    for source in ["mini.odt", "mini.fodt"] {
        let out = tempfile::tempdir().unwrap();
        let mut opts = fill_opts(out.path(), false);
        opts.previewer = None;
        opts.keep_work_dir = false;
        let report = run(&fixtures.join(source), &opts);
        assert_eq!(report.error, None, "{source}: {report:?}");
        let bytes = std::fs::read(report.delivered.unwrap()).unwrap();
        assert!(deckle_kfx::container::read_kfx(&bytes).is_ok());
    }
}

#[test]
#[cfg(unix)]
fn rtf_runs_through_import_and_delivery() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/rtf");
    let out = tempfile::tempdir().unwrap();
    let opts = fill_opts(out.path(), false);
    let mut stages = Vec::new();
    let r = deckle_core::pipeline::run_with_progress(&fixtures.join("mini.rtf"), &opts, &mut |s| {
        stages.push(s)
    });
    assert_eq!(r.error, None, "{r:?}");
    assert_eq!(r.info.title, "The Deckle RTF Mini");
    assert_eq!(r.info.creators[0].name, "Ada Testwright");
    assert_eq!(r.info.language, "en-GB");
    assert_eq!(stages.first(), Some(&"import"));
    assert!(r.delivered.as_ref().unwrap().exists());
    std::fs::remove_dir_all(r.work_dir.unwrap()).unwrap();
}

#[test]
#[cfg(unix)]
#[ignore = "requires installed Kindle Previewer; run explicitly for import validation"]
fn rtf_real_previewer_smoke() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/rtf");
    for source in ["mini.rtf", "cyrillic.rtf", "japanese.rtf"] {
        let out = tempfile::tempdir().unwrap();
        let mut opts = fill_opts(out.path(), false);
        opts.previewer = None;
        opts.keep_work_dir = false;
        let report = run(&fixtures.join(source), &opts);
        assert_eq!(report.error, None, "{source}: {report:?}");
        let bytes = std::fs::read(report.delivered.unwrap()).unwrap();
        assert!(deckle_kfx::container::read_kfx(&bytes).is_ok());
    }
}

#[test]
#[cfg(unix)]
fn kindle_books_run_through_import_and_delivery() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mobi");
    for (source, title) in [
        ("mini6.mobi", "The Deckle MOBI Mini"),
        ("huff.mobi", "The Deckle MOBI Mini"),
        ("mini.azw3", "The Deckle AZW3 Mini"),
    ] {
        let out = tempfile::tempdir().unwrap();
        let opts = fill_opts(out.path(), false);
        let mut stages = Vec::new();
        let r = deckle_core::pipeline::run_with_progress(&fixtures.join(source), &opts, &mut |s| {
            stages.push(s)
        });
        assert_eq!(r.error, None, "{source}: {r:?}");
        assert_eq!(r.info.title, title);
        assert_eq!(r.info.creators[0].name, "Ada Testwright");
        assert_eq!(stages.first(), Some(&"import"));
        assert!(r.delivered.as_ref().unwrap().exists());
        std::fs::remove_dir_all(r.work_dir.unwrap()).unwrap();
    }
}

#[test]
#[cfg(unix)]
fn a_drm_protected_kindle_book_stops_at_import() {
    let out = tempfile::tempdir().unwrap();
    let src = out.path().join("store.azw3");
    std::fs::write(
        &src,
        deckle_mobi::fixture::build(&deckle_mobi::fixture::Book {
            title: "Store",
            drm: true,
            kf8: true,
            ..Default::default()
        }),
    )
    .unwrap();
    let opts = fill_opts(out.path(), false);
    let r = run(&src, &opts);
    let err = r.error.expect("refused");
    assert!(err.contains("never removes DRM"), "{err}");
    assert!(r.delivered.is_none());
}

#[test]
#[cfg(unix)]
#[ignore = "requires installed Kindle Previewer; run explicitly for import validation"]
fn mobi_real_previewer_smoke() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mobi");
    for source in ["mini6.mobi", "huff.mobi", "mini.azw3"] {
        let out = tempfile::tempdir().unwrap();
        let mut opts = fill_opts(out.path(), false);
        opts.previewer = None;
        opts.keep_work_dir = false;
        let report = run(&fixtures.join(source), &opts);
        assert_eq!(report.error, None, "{source}: {report:?}");
        let bytes = std::fs::read(report.delivered.unwrap()).unwrap();
        assert!(deckle_kfx::container::read_kfx(&bytes).is_ok());
    }
}

// ---------------------------------------------------------------------------------------------
// Chapter recaps (docs/superpowers/specs/2026-11-01-ai-extras-design.md)

/// An EPUB with two 900-word chapters, written into `dir`.
#[cfg(unix)]
fn recap_book(dir: &std::path::Path) -> PathBuf {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut put = |name: &str, body: &str| {
        z.start_file(name, stored).unwrap();
        z.write_all(body.as_bytes()).unwrap();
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
         <dc:identifier id=\"id\">urn:uuid:recaps-test</dc:identifier><dc:title>Recaps</dc:title>\
         <dc:creator>Test Author</dc:creator><dc:language>en</dc:language></metadata><manifest>\
         <item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\" media-type=\"application/xhtml+xml\"/>\
         <item id=\"c0\" href=\"c0.xhtml\" media-type=\"application/xhtml+xml\"/>\
         <item id=\"c1\" href=\"c1.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
         <spine><itemref idref=\"c0\"/><itemref idref=\"c1\"/></spine></package>",
    );
    put(
        "OEBPS/nav.xhtml",
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" \
         xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Contents</title></head><body>\
         <nav epub:type=\"toc\"><ol><li><a href=\"c0.xhtml\">One</a></li><li><a \
         href=\"c1.xhtml\">Two</a></li></ol></nav></body></html>",
    );
    let words: String = (0..900).map(|i| format!("word{i} ")).collect();
    for (i, title) in ["One", "Two"].iter().enumerate() {
        put(
            &format!("OEBPS/c{i}.xhtml"),
            &format!(
                "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head>\
                 <title>{title}</title></head><body><h1>{title}</h1><p>{words}</p></body></html>"
            ),
        );
    }
    let path = dir.join("recaps.epub");
    std::fs::write(&path, z.finish().unwrap().into_inner()).unwrap();
    path
}

/// A local OpenAI-compatible server that answers every request with the same recap; its port.
#[cfg(unix)]
fn fake_llm() -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&buf[..h]).to_ascii_lowercase();
                let len: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                if buf.len() >= h + 4 + len {
                    break;
                }
            }
            let body = serde_json::json!({"choices": [{"message": {"content": "A fake recap."},
                "finish_reason": "stop"}]})
            .to_string();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

#[cfg(unix)]
fn recap_options(out: &std::path::Path, llm: Option<deckle_core::xray::LlmConfig>) -> RunOptions {
    RunOptions {
        kindle_converter: KindleConverter::Previewer,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.to_path_buf()),
        previewer: Some(fake("ok.sh")),
        keep_work_dir: true,
        cde_override: None,
        amazon_match: false,
        generated_cover: None,
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm,
        wikipedia: false,
        recaps: Some(deckle_core::recaps::Extras::chapters(out.join("cache"))),
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    }
}

#[cfg(unix)]
fn local_llm(endpoint: String) -> deckle_core::xray::LlmConfig {
    deckle_core::xray::LlmConfig {
        provider: deckle_xray::llm::Provider::OpenAi,
        model: "test-model".into(),
        endpoint,
        api_key: String::new(),
    }
}

#[test]
#[cfg(unix)]
fn recaps_without_an_llm_warn_and_ship() {
    let dir = tempfile::tempdir().unwrap();
    let report = run(&recap_book(dir.path()), &recap_options(dir.path(), None));
    assert_eq!(report.error, None, "{report:?}");
    assert!(report.delivered.is_some());
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w == "Chapter recaps need an LLM; set one in Settings"),
        "{:?}",
        report.warnings
    );
    assert_eq!(report.recaps, None);
}

#[test]
#[cfg(unix)]
fn recaps_reach_the_normalized_epub() {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let llm = local_llm(format!("http://127.0.0.1:{}/v1", fake_llm()));
    let report = run(
        &recap_book(dir.path()),
        &recap_options(dir.path(), Some(llm)),
    );
    assert_eq!(report.error, None, "{report:?}");
    let summary = report.recaps.clone().expect("recaps summary");
    assert_eq!(summary.recapped, 2, "{summary:?}");
    assert!(report.stage_ms.contains_key("recaps"));
    let work = report.work_dir.clone().expect("work dir kept");
    let bytes = std::fs::read(work.join("normalized.epub")).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut found = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let mut s = String::new();
        if f.read_to_string(&mut s).is_ok() {
            found += s.matches("class=\"deckle-recap\"").count();
        }
    }
    assert_eq!(found, 2);
    let _ = std::fs::remove_dir_all(work);
}

#[test]
#[cfg(unix)]
fn an_unreachable_llm_is_a_warning_not_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let llm = local_llm("http://127.0.0.1:1/v1".into());
    let report = run(
        &recap_book(dir.path()),
        &recap_options(dir.path(), Some(llm)),
    );
    assert_eq!(report.error, None, "{report:?}");
    assert!(report.delivered.is_some());
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.starts_with("Chapter recap skipped for")),
        "{:?}",
        report.warnings
    );
    if let Some(w) = report.work_dir {
        let _ = std::fs::remove_dir_all(w);
    }
}

// The Kindle converter setting (native KFX phase 4, Task 7).

use deckle_core::pipeline::{BookKind, KindleConverter, Route, prepare, route};

const NOT_INSTALLED: &str = "previewer: Kindle Previewer is not installed; download it from \
                             https://kdp.amazon.com/en_US/help/topic/G202131170";

#[test]
fn route_picks_previewer_for_fixed_layout_and_the_setting_for_the_rest() {
    use KindleConverter::{Auto, Native, Previewer};
    let missing = NOT_INSTALLED
        .strip_prefix("previewer: ")
        .unwrap()
        .to_owned();
    for c in [Previewer, Native, Auto] {
        assert_eq!(route(c, true, true), Ok(Route::Previewer), "{c:?}");
        assert_eq!(route(c, true, false), Err(missing.clone()), "{c:?}");
    }
    assert_eq!(route(Previewer, false, true), Ok(Route::Previewer));
    assert_eq!(route(Previewer, false, false), Ok(Route::Native));
    for found in [true, false] {
        assert_eq!(route(Native, false, found), Ok(Route::Native));
        assert_eq!(route(Auto, false, found), Ok(Route::Native));
    }
}

#[test]
fn the_setting_reads_and_writes_in_lowercase_and_defaults_to_auto() {
    assert_eq!(KindleConverter::default(), KindleConverter::Auto);
    for (c, json) in [
        (KindleConverter::Previewer, "\"previewer\""),
        (KindleConverter::Native, "\"native\""),
        (KindleConverter::Auto, "\"auto\""),
    ] {
        assert_eq!(serde_json::to_string(&c).unwrap(), json);
        assert_eq!(serde_json::from_str::<KindleConverter>(json).unwrap(), c);
    }
}

/// Options to a folder under the converter setting `c`, with `previewer` as Previewer.
fn converter_opts(out: &std::path::Path, c: KindleConverter, previewer: PathBuf) -> RunOptions {
    RunOptions {
        kindle_converter: c,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        asin: None,
        pages: None,
        target: Target::Folder(out.to_path_buf()),
        previewer: Some(previewer),
        keep_work_dir: false,
        cde_override: None,
        amazon_match: false,
        generated_cover: None,
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    }
}

/// A path no Previewer is at (it wins over `DECKLE_PREVIEWER` and the usual places).
fn no_previewer() -> PathBuf {
    PathBuf::from("/nonexistent/previewer")
}

/// A one-chapter EPUB 3 at `dir/name` whose chapter body is `body`.
fn book_of(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
    book_with_contents(dir, name, "c0.xhtml", &[body])
}

/// An EPUB 3 at `dir/name` with a chapter `c<i>.xhtml` for each of `bodies`, its one contents
/// entry leading to `entry`.
fn book_with_contents(dir: &std::path::Path, name: &str, entry: &str, bodies: &[&str]) -> PathBuf {
    book_parts(dir, name, entry, bodies, false)
}

/// [`book_with_contents`]; with `stylesheet_in_spine`, a stylesheet listed first in the spine,
/// which the built-in converter leaves out with a warning.
fn book_parts(
    dir: &std::path::Path,
    name: &str,
    entry: &str,
    bodies: &[&str],
    stylesheet_in_spine: bool,
) -> PathBuf {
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
    let (css_item, css_ref) = if stylesheet_in_spine {
        put("OEBPS/s.css", "p { margin: 0 }");
        (
            "<item id=\"s\" href=\"s.css\" media-type=\"text/css\"/>",
            "<itemref idref=\"s\"/>",
        )
    } else {
        ("", "")
    };
    let items: String = (0..bodies.len())
        .map(|i| {
            format!("<item id=\"c{i}\" href=\"c{i}.xhtml\" media-type=\"application/xhtml+xml\"/>")
        })
        .collect();
    let spine: String = (0..bodies.len())
        .map(|i| format!("<itemref idref=\"c{i}\"/>"))
        .collect();
    put(
        "OEBPS/content.opf",
        &format!(
            "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" \
         unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"id\">urn:uuid:converter-test</dc:identifier><dc:title>Sums</dc:title>\
         <dc:creator>Test Author</dc:creator><dc:language>en</dc:language></metadata><manifest>\
         <item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\" media-type=\"application/xhtml+xml\"/>\
         {css_item}{items}</manifest><spine>{css_ref}{spine}</spine></package>"
        ),
    );
    put(
        "OEBPS/nav.xhtml",
        &format!(
            "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" \
             xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Contents</title></head>\
             <body><nav epub:type=\"toc\"><ol><li><a href=\"{entry}\">One</a></li></ol></nav>\
             </body></html>"
        ),
    );
    for (i, body) in bodies.iter().enumerate() {
        put(
            &format!("OEBPS/c{i}.xhtml"),
            &format!(
                "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head>\
                 <title>One</title></head><body>{body}</body></html>"
            ),
        );
    }
    let path = dir.join(name);
    std::fs::write(&path, z.finish().unwrap().into_inner()).unwrap();
    path
}

/// A book whose only chapter holds MathML, which the built-in converter can't do yet.
fn math_book(dir: &std::path::Path) -> PathBuf {
    book_of(
        dir,
        "sums.epub",
        "<h1>One</h1><p>Sums.</p><math xmlns=\"http://www.w3.org/1998/Math/MathML\" \
         alttext=\"two plus two\"><mi>x</mi></math>",
    )
}

/// A book whose only chapter holds an SVG picture, which the built-in converter can't do yet
/// and doesn't write as text.
fn svg_book(dir: &std::path::Path) -> PathBuf {
    book_of(
        dir,
        "shapes.epub",
        "<h1>One</h1><p>Shapes.</p><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" \
         height=\"9\"><rect width=\"9\" height=\"9\"/></svg>",
    )
}

#[test]
fn the_built_in_converter_prepares_a_kfx_without_previewer() {
    let out = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    // `previewer` goes to the built-in converter too when Previewer isn't found.
    for c in [KindleConverter::Native, KindleConverter::Previewer] {
        let mut stages = Vec::new();
        let opts = converter_opts(out.path(), c, no_previewer());
        let prepared = prepare(&epub, &opts, &mut |s| stages.push(s)).expect("prepared");
        assert_eq!(prepared.kind, BookKind::Kfx, "{c:?}");
        assert_eq!(prepared.book.file_name().unwrap(), "converted.kfx");
        assert!(std::fs::read(&prepared.book).unwrap().starts_with(b"CONT"));
        assert_eq!(prepared.report.kpf.as_ref(), Some(&prepared.book));
        assert_eq!(stages, ["inspect", "normalize", "convert"]);
        assert!(prepared.report.stage_ms.contains_key("convert"));
        assert_eq!(prepared.report.error, None);
    }
}

/// A book the built-in converter made because Previewer isn't installed, under `previewer`:
/// one warning on its report says so (the phase 4 review's I-2). Not under `native` or `auto`,
/// which make it with the built-in converter anyway, and not on a book it refused.
#[test]
fn a_book_made_without_previewer_under_previewer_says_so_once() {
    use deckle_core::pipeline::MADE_BY_BUILT_IN;
    assert_eq!(
        MADE_BY_BUILT_IN,
        "convert: made by the built-in converter (beta); Kindle Previewer is not installed"
    );
    let dir = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    for (c, times) in [
        (KindleConverter::Previewer, 1),
        (KindleConverter::Native, 0),
        (KindleConverter::Auto, 0),
    ] {
        let opts = converter_opts(dir.path(), c, no_previewer());
        let r = run(&epub, &opts);
        assert_eq!(r.error, None, "{c:?}");
        let said = r.warnings.iter().filter(|w| *w == MADE_BY_BUILT_IN).count();
        assert_eq!(said, times, "{c:?}: {:?}", r.warnings);
    }
    let opts = converter_opts(dir.path(), KindleConverter::Previewer, no_previewer());
    let refused = prepare(&svg_book(dir.path()), &opts, &mut |_| {}).unwrap_err();
    assert!(refused.error.is_some());
    assert!(
        !refused.warnings.iter().any(|w| w == MADE_BY_BUILT_IN),
        "{:?}",
        refused.warnings
    );
}

#[test]
fn the_built_in_converters_warnings_reach_the_report_prefixed() {
    let dir = tempfile::tempdir().unwrap();
    // A contents entry to an anchor the chapter doesn't have: the converter warns and goes on.
    let epub = book_with_contents(
        dir.path(),
        "anchor.epub",
        "c0.xhtml#nowhere",
        &["<h1>One</h1><p>Text.</p>"],
    );
    let opts = converter_opts(dir.path(), KindleConverter::Native, no_previewer());
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    let said: Vec<_> = prepared
        .report
        .warnings
        .iter()
        .filter(|w| w.starts_with("convert: "))
        .collect();
    assert!(
        said.iter().any(|w| w.contains("#nowhere")),
        "{:?}",
        prepared.report.warnings
    );
    assert!(
        said.iter().all(|w| !w.starts_with("convert:  ")),
        "{said:?}"
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn under_auto_a_book_the_built_in_converter_refuses_goes_to_previewer() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Auto, fake("ok.sh"));
    let mut stages = Vec::new();
    let prepared =
        prepare(&math_book(dir.path()), &opts, &mut |s| stages.push(s)).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kpf);
    assert_eq!(prepared.book.extension().unwrap(), "kpf");
    assert!(
        prepared.report.warnings.contains(
            &"convert: the built-in converter can't do math yet; trying Kindle Previewer"
                .to_owned()
        ),
        "{:?}",
        prepared.report.warnings
    );
    // One convert stage, whichever converter made the book.
    assert_eq!(stages, ["inspect", "normalize", "convert"]);
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn under_auto_a_book_that_shows_nothing_goes_to_previewer_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Auto, fake("ok.sh"));
    let epub = book_of(dir.path(), "empty.epub", "");
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kpf);
    assert!(
        prepared.report.warnings.contains(
            &"convert: the built-in converter couldn't convert this book (the book shows \
              nothing); trying Kindle Previewer"
                .to_owned()
        ),
        "{:?}",
        prepared.report.warnings
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn under_native_a_refused_book_fails_even_with_previewer() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Native, fake("ok.sh"));
    let report = prepare(&math_book(dir.path()), &opts, &mut |_| {}).unwrap_err();
    assert_eq!(
        report.error.as_deref(),
        Some("convert: OEBPS/c0.xhtml: math cannot be converted")
    );
}

#[test]
fn without_previewer_a_refused_book_fails_under_every_setting() {
    let dir = tempfile::tempdir().unwrap();
    let epub = svg_book(dir.path());
    for c in [
        KindleConverter::Auto,
        KindleConverter::Native,
        KindleConverter::Previewer,
    ] {
        let opts = converter_opts(dir.path(), c, no_previewer());
        let report = prepare(&epub, &opts, &mut |_| {}).unwrap_err();
        assert_eq!(
            report.error.as_deref(),
            Some("convert: OEBPS/c0.xhtml: SVG pictures cannot be converted"),
            "{c:?}"
        );
    }
}

/// Without Previewer, under `auto` (the default) and `previewer`, math is written as its text (the
/// `alttext`) and one warning says so.
#[test]
fn a_math_book_without_previewer_is_made_with_its_math_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let epub = math_book(dir.path());
    for c in [KindleConverter::Auto, KindleConverter::Previewer] {
        let opts = converter_opts(dir.path(), c, no_previewer());
        let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
        assert_eq!(prepared.kind, BookKind::Kfx, "{c:?}");
        let kfx = std::fs::read(&prepared.book).unwrap();
        assert!(
            kfx.windows(12).any(|w| w == b"two plus two"),
            "{c:?}: the KFX lacks the alt text"
        );
        let said: Vec<_> = prepared
            .report
            .warnings
            .iter()
            .filter(|w| w.starts_with("convert: math written as its text in 1 place"))
            .collect();
        assert_eq!(said.len(), 1, "{c:?}: {:?}", prepared.report.warnings);
        assert!(said[0].ends_with("the built-in converter can't draw math yet"));
        let mut seen = std::collections::HashSet::new();
        for w in &prepared.report.warnings {
            assert!(seen.insert(w), "{c:?}: {w:?} twice");
        }
    }
}

/// A `data:` picture is written as its alt text the same way.
#[test]
fn a_data_picture_book_without_previewer_is_made_with_its_alt_text() {
    let dir = tempfile::tempdir().unwrap();
    let epub = book_of(
        dir.path(),
        "map.epub",
        "<h1>One</h1><p>Look.</p><p><img alt=\"a map\" \
         src=\"data:image/png;base64,iVBORw0KGgo=\"/></p>",
    );
    let opts = converter_opts(dir.path(), KindleConverter::Auto, no_previewer());
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kfx);
    let kfx = std::fs::read(&prepared.book).unwrap();
    assert!(
        kfx.windows(5).any(|w| w == b"a map"),
        "no alt text in the KFX"
    );
    assert!(
        prepared
            .report
            .warnings
            .iter()
            .any(|w| w.contains("pictures with data: addresses written as their alt text")),
        "{:?}",
        prepared.report.warnings
    );
}

/// `native` is the owner's choice of the built-in converter alone: it keeps refusing math.
#[test]
fn under_native_a_math_book_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Native, no_previewer());
    let report = prepare(&math_book(dir.path()), &opts, &mut |_| {}).unwrap_err();
    assert_eq!(
        report.error.as_deref(),
        Some("convert: OEBPS/c0.xhtml: math cannot be converted")
    );
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn under_auto_with_previewer_a_math_book_still_goes_to_previewer() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Auto, fake("ok.sh"));
    let prepared = prepare(&math_book(dir.path()), &opts, &mut |_| {}).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kpf);
    assert!(
        !prepared
            .report
            .warnings
            .iter()
            .any(|w| w.contains("written as its text")),
        "{:?}",
        prepared.report.warnings
    );
}

#[test]
fn a_fixed_layout_book_without_previewer_keeps_todays_error() {
    let out = tempfile::tempdir().unwrap();
    let epub = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/comic/fixed-layout-rtl.epub");
    for c in [
        KindleConverter::Previewer,
        KindleConverter::Native,
        KindleConverter::Auto,
    ] {
        let report = run(&epub, &converter_opts(out.path(), c, no_previewer()));
        assert_eq!(report.error.as_deref(), Some(NOT_INSTALLED), "{c:?}");
        // Stopped before the metadata lookup and normalize.
        assert_eq!(
            report.stage_ms.keys().copied().collect::<Vec<_>>(),
            ["inspect"]
        );
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    }
}

/// Finished and delivered from the built-in converter's KFX with no Previewer anywhere: its
/// text (a paragraph holding an inline picture too), its cover, pages, the ASIN and type
/// asked for, and Word Wise on its words.
#[test]
fn a_built_in_book_runs_to_a_folder_with_its_text_cover_pages_and_identifiers() {
    use deckle_core::thumbnail::{THUMBNAIL_HEIGHT, cover_jpeg_from_kfx, render};
    use deckle_core::wordwise::WordWiseOptions;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("ww.sqlite");
    let conn = deckle_wordwise::lexicon::create(&db, "test").unwrap();
    conn.execute_batch(
        "INSERT INTO senses VALUES (1, 'word', 'noun', 'term', 'term', NULL, 4);
         INSERT INTO senses VALUES (2, 'quick', 'adjective', 'fast', 'fast', NULL, 4);
         INSERT INTO senses VALUES (3, 'screen', 'noun', 'display', 'display', NULL, 4);
         INSERT INTO forms VALUES ('words', 1);
         INSERT INTO forms VALUES ('quick', 2);
         INSERT INTO forms VALUES ('screen', 3);",
    )
    .unwrap();
    drop(conn);
    // (fixture, a word of its text, a Word Wise word in it, Deckle's cover when it has none,
    // has a cover)
    for (name, word, gloss, generated, has_cover) in [
        // Inline pictures among words; no cover of its own, so Deckle's.
        ("floats_697.epub", "ALPHAWORD", "words", true, true),
        // Its own cover and page list.
        ("page_list.epub", "PAGEWORD1", "quick", false, true),
        // Plain: no picture, no cover.
        ("links.epub", "TARGET 1", "screen", false, false),
    ] {
        let epub = deckle_kfx::fixtures::kfxgen(&format!("sources/{name}"));
        let out = dir.path().join(name);
        let mut opts = converter_opts(&out, KindleConverter::Native, no_previewer());
        opts.pages = Some(None);
        opts.cde_override = Some(CdeType::Ebok);
        opts.asin = Some("B0NATIVE01".into());
        opts.generated_cover = generated.then_some(None);
        opts.xray = XRayMode::Auto;
        opts.word_wise = Some(WordWiseOptions {
            level: 5,
            database: Some(db.clone()),
            cache_dir: dir.path().join("cache"),
        });
        let mut stages = Vec::new();
        let r = deckle_core::pipeline::run_with_progress(&epub, &opts, &mut |s| stages.push(s));
        assert_eq!(r.error, None, "{name}: {r:?}");
        assert!(
            stages.contains(&"convert") && stages.contains(&"repackage"),
            "{name}: {stages:?}"
        );
        assert!(stages.contains(&"enrich"), "{name}: {stages:?}");
        assert!(
            !r.warnings
                .iter()
                .any(|w| w.starts_with("X-Ray and Word Wise skipped")),
            "{name}: {:?}",
            r.warnings
        );
        let delivered = r.delivered.clone().expect("delivered");
        assert_eq!(delivered.extension().unwrap(), "kfx", "{name}");
        let bytes = std::fs::read(&delivered).unwrap();
        let k = deckle_core::inspect::inspect_kfx(&bytes).unwrap();
        assert_eq!(k.asin.as_deref(), Some("B0NATIVE01"), "{name}");
        assert_eq!(k.cde_type.as_deref(), Some("EBOK"), "{name}");
        assert_eq!(r.asin.as_deref(), Some("B0NATIVE01"), "{name}");
        assert_eq!(r.cde_type.as_deref(), Some("EBOK"), "{name}");
        let (runs, end) = deckle_kfx::text::content_runs(&bytes).unwrap();
        assert!(!runs.is_empty(), "{name}");
        assert_eq!(r.end_position, Some(end), "{name}");
        assert!(
            runs.iter().any(|run| run.text.contains(word)),
            "{name}: {word} not in {runs:?}"
        );
        assert!(r.pages.is_some_and(|p| p > 0), "{name}: {:?}", r.pages);
        let cover = cover_jpeg_from_kfx(&bytes);
        assert_eq!(cover.is_some(), has_cover, "{name}");
        assert_eq!(cover, k.cover, "{name}");
        if let Some(cover) = cover {
            assert!(
                render(&cover, THUMBNAIL_HEIGHT).is_ok_and(|t| !t.is_empty()),
                "{name}"
            );
        }
        let ww = r.word_wise.as_ref().expect("word wise summary");
        assert!(ww.hints >= 1, "{name}: {ww:?}");
        let kll = delivered
            .with_extension("sdr")
            .join("LanguageLayer.en.B0NATIVE01.kll");
        let starts: Vec<i64> = rusqlite::Connection::open(&kll)
            .unwrap()
            .prepare("SELECT start FROM glosses")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(starts.len(), ww.hints, "{name}");
        let at: Vec<String> = starts
            .iter()
            .map(|&s| text_at(&runs, s, 6).unwrap_or_default().to_lowercase())
            .collect();
        // Each hint is on a word of the dictionary, and the one this book has is among them.
        let forms = ["words", "quick", "screen"];
        assert!(
            at.iter().all(|t| forms.iter().any(|f| t.starts_with(f))),
            "{name}: {at:?}"
        );
        assert!(at.iter().any(|t| t.starts_with(gloss)), "{name}: {at:?}");
    }
}

/// The text a KFX position `start` begins, `len` characters of it, in `runs`.
fn text_at(runs: &[deckle_kfx::text::Run], start: i64, len: usize) -> Option<String> {
    let run = runs
        .iter()
        .find(|r| r.pid <= start && start < r.pid + r.text.chars().count() as i64)?;
    Some(
        run.text
            .chars()
            .skip((start - run.pid) as usize)
            .take(len)
            .collect(),
    )
}

/// A built-in book to a Kindle: X-Ray and Word Wise point at its words, the thumbnail is
/// written, and the Kindle's listing (what `kindle upgrade` and `library reprocess` sort by)
/// reads it back.
#[test]
fn a_built_in_book_ships_xray_word_wise_and_a_thumbnail_a_listing_reads_back() {
    use deckle_core::wordwise::WordWiseOptions;
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ww.sqlite");
    let conn = deckle_wordwise::lexicon::create(&db, "test").unwrap();
    conn.execute_batch(
        "INSERT INTO senses VALUES (1, 'universally', 'adverb', 'everywhere', 'everywhere', NULL, 4);
         INSERT INTO forms VALUES ('universally', 1);",
    )
    .unwrap();
    drop(conn);
    let root = tmp.path().join("Kindle");
    std::fs::create_dir_all(root.join("documents")).unwrap();
    std::fs::create_dir_all(root.join("system/thumbnails")).unwrap();
    std::fs::write(
        root.join("system/version.txt"),
        "Kindle 5.16.2.1.1 (4184940002)\n",
    )
    .unwrap();
    let target =
        Target::MassStorage(deckle_core::deliver::detect_in(std::slice::from_ref(&root)).remove(0));
    let mut opts = converter_opts(&root, KindleConverter::Native, no_previewer());
    opts.target = target.clone();
    opts.cde_override = Some(CdeType::Ebok);
    opts.generated_cover = Some(None);
    opts.pages = Some(None);
    opts.xray = XRayMode::Auto;
    opts.word_wise = Some(WordWiseOptions {
        level: 5,
        database: Some(db),
        cache_dir: tmp.path().join("cache"),
    });
    // Chapter one of Pride and Prejudice: three recurring names, "universally" in it.
    let r = run(&deckle_kfx::fixtures::path("deckle-mini.epub"), &opts);
    assert_eq!(r.error, None, "{r:?}");
    let asin = r.asin.clone().unwrap();
    let delivered = r.delivered.clone().unwrap();
    let (runs, end) = deckle_kfx::text::content_runs(&std::fs::read(&delivered).unwrap()).unwrap();
    assert_eq!(r.end_position, Some(end));

    let x = r.xray.as_ref().expect("xray summary");
    assert_eq!((x.people, x.source.as_str()), (3, "basic"));
    let sdr = delivered.with_extension("sdr");
    let asc = rusqlite::Connection::open(sdr.join(format!("XRAY.entities.{asin}.asc"))).unwrap();
    let erl: i64 = asc
        .query_row("SELECT erl FROM book_metadata", [], |r| r.get(0))
        .unwrap();
    assert_eq!(erl, end);
    let occurrences: Vec<(String, i64, i64)> = asc
        .prepare(
            "SELECT e.label, o.start, o.length FROM occurrence o JOIN entity e ON e.id = o.entity",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(!occurrences.is_empty());
    for (label, start, len) in &occurrences {
        let text = text_at(&runs, *start, *len as usize).unwrap_or_default();
        assert!(
            !text.is_empty() && label.contains(&text),
            "{label} at {start}: {text:?}"
        );
    }

    let ww = r.word_wise.as_ref().expect("word wise summary");
    assert!(ww.hints >= 1, "{ww:?}");
    let kll = rusqlite::Connection::open(sdr.join(format!("LanguageLayer.en.{asin}.kll"))).unwrap();
    // A gloss has its word's start (its end is left out, as WordDumb does).
    let glosses: Vec<i64> = kll
        .prepare("SELECT start FROM glosses")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(glosses.len(), ww.hints);
    for start in glosses {
        let text = text_at(&runs, start, "universally".len()).unwrap_or_default();
        assert_eq!(text.to_lowercase(), "universally", "at {start}");
    }

    let thumbs: Vec<String> = std::fs::read_dir(root.join("system/thumbnails"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(thumbs, [format!("thumbnail_{asin}_EBOK_portrait.jpg")]);

    let (inv, _) = deckle_core::inventory::list_detailed(
        &mut deckle_core::deliver::Conn::new(&target),
        None,
        "",
    )
    .unwrap();
    let file = delivered.file_name().unwrap().to_string_lossy();
    let book = inv.books.iter().find(|b| b.file == file).expect("listed");
    assert_eq!(book.title.as_deref(), Some(r.info.title.as_str()));
    assert_eq!(book.cde.as_deref(), Some("EBOK"));
    assert_eq!(book.asin.as_deref(), Some(asin.as_str()));
    assert!(book.from_deckle);
    assert!(book.cover.is_some());
    assert_eq!(book.end, Some(end));
}

/// The built-in converter's book queued, then finished at push for the Kindle that takes it:
/// `book.kfx` in the entry, and what arrives carries Deckle's ASIN and container id, not the
/// converter's.
#[test]
fn a_built_in_book_queues_as_book_kfx_and_is_finished_at_push() {
    use deckle_core::queue::{Finishing, Queue};
    let dir = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    let opts = converter_opts(dir.path(), KindleConverter::Native, no_previewer());
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    let converted = std::fs::read(&prepared.book).unwrap();
    let converters = deckle_kfx::container::read_kfx(&converted)
        .unwrap()
        .container_id;
    let q = Queue::new(dir.path().join("outbox"));
    let entry = q.add_prepared(&prepared, "Links.kfx", None).unwrap();
    drop(prepared);
    let mut files: Vec<String> = std::fs::read_dir(&entry)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["book.kfx", "fallback.kfx", "prepared.json"]);
    assert_eq!(std::fs::read(entry.join("book.kfx")).unwrap(), converted);
    let fallback = std::fs::read(entry.join("fallback.kfx")).unwrap();
    let f = deckle_core::inspect::inspect_kfx(&fallback).unwrap();
    assert_eq!(f.cde_type.as_deref(), Some("PDOC"));
    assert!(
        f.asin
            .as_deref()
            .is_some_and(deckle_core::inventory::is_generated_asin),
        "{:?}",
        f.asin
    );

    let kindle = dir.path().join("kindle");
    let r = q
        .flush_with(
            &mut deckle_core::deliver::Conn::new(&Target::Folder(kindle.clone())),
            None,
            &[],
            &Finishing::default(),
            &mut |_, _, _| {},
        )
        .unwrap();
    assert_eq!(r.delivered, [kindle.join("Links.kfx")]);
    assert!(
        !r.warnings.iter().any(|w| w.contains("not finished")),
        "{:?}",
        r.warnings
    );
    let book = std::fs::read(kindle.join("Links.kfx")).unwrap();
    assert_ne!(book, converted);
    let k = deckle_core::inspect::inspect_kfx(&book).unwrap();
    assert!(
        k.asin
            .as_deref()
            .is_some_and(deckle_core::inventory::is_generated_asin),
        "{:?}",
        k.asin
    );
    assert_ne!(
        k.asin,
        deckle_core::inspect::inspect_kfx(&converted)
            .ok()
            .and_then(|c| c.asin)
    );
    let id = deckle_kfx::container::read_kfx(&book).unwrap().container_id;
    assert_ne!(id, converters);
    assert!(q.pending().is_empty());
}

/// A Previewer path that is a file but won't run (no execute bit): `locate`'s "could not be
/// started", not "not installed".
#[cfg(unix)]
fn unlaunchable_previewer(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("not-a-program");
    std::fs::write(&path, "#!/bin/sh\n").unwrap();
    path
}

#[test]
#[cfg(unix)]
fn a_previewer_that_wont_start_keeps_todays_error_under_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let pv = unlaunchable_previewer(dir.path());
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    let report = run(
        &epub,
        &converter_opts(&out, KindleConverter::Previewer, pv.clone()),
    );
    let want = format!(
        "previewer: {}",
        deckle_core::previewer::locate(Some(&pv)).unwrap_err()
    );
    assert!(want.contains("could not be started"), "{want}");
    assert_eq!(report.error, Some(want));
    assert_eq!(
        report.stage_ms.keys().copied().collect::<Vec<_>>(),
        ["inspect"]
    );
}

#[test]
#[cfg(unix)]
fn under_auto_a_previewer_that_wont_start_is_no_fallback_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let pv = unlaunchable_previewer(dir.path());
    let opts = converter_opts(dir.path(), KindleConverter::Auto, pv.clone());
    // A book the built-in converter makes: Previewer isn't needed.
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kfx);
    // A book it refuses: the refusal is the error, and one warning says why Previewer wasn't used.
    let report = prepare(&math_book(dir.path()), &opts, &mut |_| {}).unwrap_err();
    assert_eq!(
        report.error.as_deref(),
        Some("convert: OEBPS/c0.xhtml: math cannot be converted")
    );
    let why = format!(
        "convert: couldn't fall back to Kindle Previewer: {}",
        deckle_core::previewer::locate(Some(&pv)).unwrap_err()
    );
    assert_eq!(
        report.warnings.iter().filter(|w| **w == why).count(),
        1,
        "{:?}",
        report.warnings
    );
}

#[test]
fn the_built_in_book_is_not_where_finish_keeps_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let epub = deckle_kfx::fixtures::kfxgen("sources/links.epub");
    let mut opts = converter_opts(dir.path(), KindleConverter::Native, no_previewer());
    opts.keep_work_dir = true;
    let prepared = prepare(&epub, &opts, &mut |_| {}).expect("prepared");
    let work = prepared.report.work_dir.clone().expect("kept");
    assert_eq!(prepared.book, work.join("converted.kfx"));
    let before = std::fs::read(&prepared.book).unwrap();
    deckle_core::pipeline::fallback_kfx(&prepared).expect("a fallback");
    let r = deckle_core::pipeline::finish(
        &prepared,
        &mut deckle_core::deliver::Conn::new(&opts.target),
        &opts,
        &mut |_| {},
    );
    assert_eq!(r.error, None, "{r:?}");
    // Finish kept its own book beside the converter's, which is as it was.
    let kept = work.join("book.kfx");
    assert_eq!(r.kfx.as_ref(), Some(&kept));
    let finished = std::fs::read(&kept).unwrap();
    assert!(finished.starts_with(b"CONT"));
    assert_ne!(finished, before);
    assert_eq!(std::fs::read(&prepared.book).unwrap(), before);
    let _ = std::fs::remove_dir_all(work);
}

/// A book the built-in converter warns about (a stylesheet in the spine) and then refuses
/// (math in its second chapter).
fn warns_then_refused(dir: &std::path::Path) -> PathBuf {
    let math = "<p>x</p><math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math>";
    book_parts(dir, "warns.epub", "c0.xhtml", &["<p>One.</p>", math], true)
}

#[test]
fn under_native_the_converters_warnings_stay_on_a_refused_book() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Native, no_previewer());
    let report = prepare(&warns_then_refused(dir.path()), &opts, &mut |_| {}).unwrap_err();
    assert_eq!(
        report.error.as_deref(),
        Some("convert: OEBPS/c1.xhtml: math cannot be converted")
    );
    let said: Vec<_> = report
        .warnings
        .iter()
        .filter(|w| w.starts_with("convert: "))
        .collect();
    assert_eq!(said.len(), 1, "{:?}", report.warnings);
    assert!(said[0].contains("s.css"), "{said:?}");
}

#[test]
#[cfg(unix)] // the fake Previewer is a shell script
fn under_auto_the_converters_warnings_come_before_the_fallback_and_previewers() {
    let dir = tempfile::tempdir().unwrap();
    let opts = converter_opts(dir.path(), KindleConverter::Auto, fake("notice.sh"));
    let prepared = prepare(&warns_then_refused(dir.path()), &opts, &mut |_| {}).expect("prepared");
    let w = &prepared.report.warnings;
    let at = |f: &dyn Fn(&String) -> bool| w.iter().position(f).unwrap_or_else(|| panic!("{w:?}"));
    let nested = at(&|x| x.starts_with("convert: ") && x.contains("s.css"));
    let fell_back =
        at(&|x| x == "convert: the built-in converter can't do math yet; trying Kindle Previewer");
    let previewer = at(&|x| x.starts_with("previewer: "));
    assert!(nested < fell_back && fell_back < previewer, "{w:?}");
}

// What `normalize` writes is what the built-in converter understands (native KFX phase 4,
// Task 9). Each book goes through `prepare` under `Native` and is finished to a folder, as the
// app does; the normalized EPUB is read from the kept work folder.

use deckle_kfx::container::KfxDoc;
use deckle_kfx::ion::{Sym, Value};

/// What the built-in route made of a book: the normalized EPUB's entries, the book the
/// converter wrote (before finishing), the finished book and the report.
struct NativeRun {
    normalized: std::collections::BTreeMap<String, Vec<u8>>,
    converted: Vec<u8>,
    kfx: Vec<u8>,
    report: RunReport,
}

/// `epub` through `prepare` (fetching with `fetch`) under `Native` with no Previewer, then
/// finished to a folder; `tweak` changes the options first.
fn native_run(
    epub: &std::path::Path,
    tweak: impl FnOnce(&mut RunOptions),
    fetch: &mut deckle_core::matcher::Fetcher,
) -> NativeRun {
    let out = tempfile::tempdir().unwrap();
    let mut opts = converter_opts(out.path(), KindleConverter::Native, no_previewer());
    opts.keep_work_dir = true;
    tweak(&mut opts);
    let prepared =
        deckle_core::pipeline::prepare_with(epub, &opts, &mut |_| {}, fetch).expect("prepared");
    assert_eq!(prepared.kind, BookKind::Kfx);
    let converted = std::fs::read(&prepared.book).unwrap();
    let report = deckle_core::pipeline::finish(
        &prepared,
        &mut deckle_core::deliver::Conn::new(&opts.target),
        &opts,
        &mut |_| {},
    );
    assert_eq!(report.error, None, "{report:?}");
    let work = report.work_dir.clone().expect("kept work dir");
    let normalized = zip_entries(&work.join("normalized.epub"));
    let kfx = std::fs::read(report.delivered.as_ref().expect("delivered")).unwrap();
    let _ = std::fs::remove_dir_all(work);
    NativeRun {
        normalized,
        converted,
        kfx,
        report,
    }
}

/// A fetch that must not happen.
fn no_fetch(url: &str) -> Result<String, String> {
    panic!("fetched {url}")
}

fn zip_entries(path: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().unwrap().into_owned(), data)
        })
        .collect()
}

/// An EPUB 3 at `dir/name`: an identifier, `metadata`, `manifest` and `spine`, and `files`
/// under `OEBPS/`.
fn epub_of(
    dir: &std::path::Path,
    name: &str,
    metadata: &str,
    manifest: &str,
    spine: &str,
    files: &[(&str, &[u8])],
) -> PathBuf {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let opf = format!(
        "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" \
         unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"id\">urn:uuid:normalize-pairing</dc:identifier>{metadata}\
         </metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"
    );
    let container = "<?xml version=\"1.0\"?><container version=\"1.0\" \
         xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile \
         full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\
         </rootfiles></container>";
    let mut put = |name: &str, data: &[u8]| {
        z.start_file(name, stored).unwrap();
        z.write_all(data).unwrap();
    };
    put("mimetype", b"application/epub+zip");
    put("META-INF/container.xml", container.as_bytes());
    put("OEBPS/content.opf", opf.as_bytes());
    for (name, data) in files {
        put(&format!("OEBPS/{name}"), data);
    }
    let path = dir.join(name);
    std::fs::write(&path, z.finish().unwrap().into_inner()).unwrap();
    path
}

/// An XHTML page titled `title` holding `body`.
fn page(title: &str, body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head>\
         <title>{title}</title></head><body>{body}</body></html>"
    )
    .into_bytes()
}

/// A nav document with one contents entry to `c0.xhtml`.
const NAV: &[u8] = b"<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" \
    xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Contents</title></head><body>\
    <nav epub:type=\"toc\"><ol><li><a href=\"c0.xhtml\">One</a></li></ol></nav></body></html>";
const NAV_ITEM: &str =
    "<item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\" media-type=\"application/xhtml+xml\"/>";
const C0_ITEM: &str = "<item id=\"c0\" href=\"c0.xhtml\" media-type=\"application/xhtml+xml\"/>";
const META: &str = "<dc:title>Pairing</dc:title><dc:creator>Test Author</dc:creator>\
                    <dc:language>en</dc:language>";

/// A `width` × `height` PNG of two flat colours: small on disk at any size.
fn two_colour_png(width: u32, height: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            image::Rgb([200, 40, 40])
        } else {
            image::Rgb([40, 40, 200])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// Every value in `v`, `v` first, depth first.
fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(v);
    match v {
        Value::List(items) | Value::SExp(items) => items.iter().for_each(|i| walk(i, out)),
        Value::Struct(s) => s.iter().for_each(|(_, i)| walk(i, out)),
        Value::Annotated { value, .. } => walk(value, out),
        _ => {}
    }
}

/// How many structs anywhere in the book have `key` set to the symbol `value`.
fn marked(doc: &KfxDoc, key: &str, value: &str) -> usize {
    let mut all = Vec::new();
    doc.fragments.iter().for_each(|f| walk(&f.value, &mut all));
    all.iter()
        .filter_map(|v| v.as_struct())
        .filter(|s| s.get(key).and_then(Value::as_sym).map(Sym::as_str) == Some(value))
        .count()
}

/// The book's pictures (`$164` resources): width, height and bytes.
fn pictures(doc: &KfxDoc) -> Vec<(i64, i64, Vec<u8>)> {
    doc.fragments
        .all(&Sym::new("$164"))
        .filter_map(|f| {
            let s = f.value.as_struct()?;
            let location = s.get("$165")?.as_str()?;
            let bytes = doc
                .fragments
                .get(&Sym::new("$417"), Some(&Sym::new(location)))?
                .value
                .as_blob()?
                .to_vec();
            Some((s.get("$422")?.as_int()?, s.get("$423")?.as_int()?, bytes))
        })
        .collect()
}

/// The labels of the book's contents (`$389`'s `$212` container), depth first.
fn contents_labels(doc: &KfxDoc) -> Vec<String> {
    fn entries(list: &Value, out: &mut Vec<String>) {
        for e in list.as_list().into_iter().flatten() {
            let Some(e) = e.unannotated().as_struct() else {
                continue;
            };
            if let Some(label) = e
                .get("$241")
                .and_then(Value::as_struct)
                .and_then(|l| l.get("$244"))
                .and_then(Value::as_str)
            {
                out.push(label.to_owned());
            }
            if let Some(kids) = e.get("$247") {
                entries(kids, out);
            }
        }
    }
    let mut out = Vec::new();
    let nav = doc.fragments.get_single(&Sym::new("$389")).expect("$389");
    for book_nav in nav.value.as_list().into_iter().flatten() {
        let containers = book_nav.as_struct().and_then(|s| s.get("$392"));
        for c in containers.and_then(Value::as_list).into_iter().flatten() {
            let Some(c) = c.unannotated().as_struct() else {
                continue;
            };
            if c.get("$235").and_then(Value::as_sym).map(Sym::as_str) == Some("$212") {
                entries(c.get("$247").unwrap_or(&Value::Null), &mut out);
            }
        }
    }
    out
}

/// A PNG cover: `normalize` re-encodes it as a JPEG and renames it, and that JPEG is the
/// finished book's cover.
#[test]
fn a_png_cover_normalize_makes_a_jpeg_is_the_built_in_books_cover() {
    let dir = tempfile::tempdir().unwrap();
    let png = two_colour_png(600, 900);
    let epub = epub_of(
        dir.path(),
        "cover.epub",
        &format!("{META}<meta name=\"cover\" content=\"cover\"/>"),
        &format!(
            "{NAV_ITEM}{C0_ITEM}<item id=\"cover\" href=\"cover.png\" media-type=\"image/png\" \
             properties=\"cover-image\"/>"
        ),
        "<itemref idref=\"c0\"/>",
        &[
            ("nav.xhtml", NAV),
            ("c0.xhtml", &page("One", "<h1>One</h1><p>Text.</p>")),
            ("cover.png", &png),
        ],
    );
    let r = native_run(&epub, |_| {}, &mut no_fetch);
    assert!(r.report.normalize.cover_converted_to_jpeg);
    assert!(!r.normalized.contains_key("OEBPS/cover.png"));
    let jpeg = r.normalized.get("OEBPS/cover.jpg").expect("cover.jpg");
    assert_eq!(jpeg[..3], [0xFF, 0xD8, 0xFF], "a JPEG");
    assert_eq!(jpeg[2..4], [0xFF, 0xE0], "JFIF");
    let cover = deckle_core::inspect::inspect_kfx(&r.kfx)
        .unwrap()
        .cover
        .expect("a cover");
    assert_eq!(
        &cover, jpeg,
        "the finished book's cover is normalize's JPEG"
    );
    assert_eq!(
        deckle_core::thumbnail::cover_jpeg_from_kfx(&r.kfx).as_ref(),
        Some(jpeg)
    );
}

/// A 4,000-pixel-wide picture: `normalize` fits it into 1,920 pixels, the size the built-in
/// converter fits a picture into, so the converter keeps it as it is.
#[test]
fn a_wide_picture_normalize_downscales_is_kept_as_it_is_by_the_built_in_converter() {
    let dir = tempfile::tempdir().unwrap();
    let png = two_colour_png(4000, 1000);
    let epub = epub_of(
        dir.path(),
        "wide.epub",
        META,
        &format!(
            "{NAV_ITEM}{C0_ITEM}<item id=\"wide\" href=\"wide.png\" media-type=\"image/png\"/>"
        ),
        "<itemref idref=\"c0\"/>",
        &[
            ("nav.xhtml", NAV),
            (
                "c0.xhtml",
                &page(
                    "One",
                    "<h1>One</h1><p>Text.</p><p><img src=\"wide.png\" alt=\"A wide picture\"/></p>",
                ),
            ),
            ("wide.png", &png),
        ],
    );
    let r = native_run(&epub, |_| {}, &mut no_fetch);
    assert_eq!(r.report.normalize.images_downscaled, 1);
    let normalized = &r.normalized["OEBPS/wide.png"];
    let img = image::load_from_memory(normalized).unwrap();
    assert_eq!((img.width(), img.height()), (1920, 480));
    let doc = deckle_kfx::container::read_kfx(&r.kfx).unwrap();
    let pics = pictures(&doc);
    assert_eq!(
        pics.len(),
        1,
        "{:?}",
        pics.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>()
    );
    let (w, h, bytes) = &pics[0];
    assert_eq!((*w, *h), (1920, 480));
    assert_eq!(bytes, normalized, "not re-encoded a second time");
}

/// A book with neither a nav nor an NCX: the contents `normalize` makes (a chapter's first
/// heading, else its title) are the built-in book's contents.
#[test]
fn a_book_without_contents_gets_normalizes_contents_in_the_built_in_book() {
    let dir = tempfile::tempdir().unwrap();
    let epub = epub_of(
        dir.path(),
        "no-contents.epub",
        META,
        "<item id=\"c0\" href=\"c0.xhtml\" media-type=\"application/xhtml+xml\"/>\
         <item id=\"c1\" href=\"c1.xhtml\" media-type=\"application/xhtml+xml\"/>",
        "<itemref idref=\"c0\"/><itemref idref=\"c1\"/>",
        &[
            (
                "c0.xhtml",
                &page("Ignored", "<h2>First Steps</h2><p>Text one.</p>"),
            ),
            ("c1.xhtml", &page("Second Part", "<p>Text two.</p>")),
        ],
    );
    let r = native_run(&epub, |_| {}, &mut no_fetch);
    assert!(r.report.normalize.toc_synthesized);
    assert!(r.normalized.contains_key("OEBPS/deckle-nav.xhtml"));
    let doc = deckle_kfx::container::read_kfx(&r.kfx).unwrap();
    assert_eq!(contents_labels(&doc), ["First Steps", "Second Part"]);
}

/// A footnote of the two-way-link shape `normalize` converts: the `noteref` link and
/// `footnote` aside it writes are a pop-up note in the built-in book (the link marked `$616:
/// $617`, the note's entry `$615: $281`). With pop-up notes off, nothing is marked.
#[test]
fn notes_normalize_writes_are_pop_up_notes_in_the_built_in_book() {
    let dir = tempfile::tempdir().unwrap();
    let epub = epub_of(
        dir.path(),
        "notes.epub",
        META,
        &format!("{NAV_ITEM}{C0_ITEM}"),
        "<itemref idref=\"c0\"/>",
        &[
            ("nav.xhtml", NAV),
            (
                "c0.xhtml",
                &page(
                    "One",
                    "<h1>One</h1><p>A claim<sup><a href=\"#n1\" id=\"r1\">1</a></sup> in the \
                     text.</p><p>More text.</p><p class=\"x\"><a id=\"n1\" href=\"#r1\">1</a> \
                     The note.</p>",
                ),
            ),
        ],
    );
    let r = native_run(&epub, |o| o.popup_notes = true, &mut no_fetch);
    let notes = r.report.normalize.notes.as_ref().expect("notes pass ran");
    assert_eq!(notes.heuristic, 1, "{notes:?}");
    let c0 = String::from_utf8(r.normalized["OEBPS/c0.xhtml"].clone()).unwrap();
    assert!(c0.contains("epub:type=\"noteref\""), "{c0}");
    assert!(c0.contains("epub:type=\"footnote\""), "{c0}");
    let doc = deckle_kfx::container::read_kfx(&r.kfx).unwrap();
    assert_eq!(marked(&doc, "$616", "$617"), 1, "the note's link");
    assert_eq!(marked(&doc, "$615", "$281"), 1, "the note");

    let off = native_run(&epub, |_| {}, &mut no_fetch);
    let doc = deckle_kfx::container::read_kfx(&off.kfx).unwrap();
    assert_eq!(marked(&doc, "$616", "$617"), 0);
    assert_eq!(marked(&doc, "$615", "$281"), 0);
}

/// The book's own title and author reach the built-in book, and so do the ones the metadata
/// fill adds to a book that has none. The converter writes both (`author` as the display
/// name); finishing then stamps the author in sort form, whichever converter made the book.
#[test]
fn the_title_and_author_reach_the_built_in_book_own_or_filled() {
    let dir = tempfile::tempdir().unwrap();
    let body = page("One", "<h1>One</h1><p>Text.</p>");
    let files: &[(&str, &[u8])] = &[("nav.xhtml", NAV), ("c0.xhtml", &body)];
    let manifest = format!("{NAV_ITEM}{C0_ITEM}");
    let own = epub_of(
        dir.path(),
        "own.epub",
        META,
        &manifest,
        "<itemref idref=\"c0\"/>",
        files,
    );
    let r = native_run(&own, |_| {}, &mut no_fetch);
    let c = deckle_core::inspect::inspect_kfx(&r.converted).unwrap();
    assert_eq!(c.info.title, "Pairing");
    assert_eq!(names(&c.info), ["Test Author"]);
    let k = deckle_core::inspect::inspect_kfx(&r.kfx).unwrap();
    assert_eq!(k.info.title, "Pairing");
    assert_eq!(names(&k.info), ["Author, Test"]);

    let bare = epub_of(
        dir.path(),
        "bare.epub",
        "<dc:identifier>urn:isbn:9780306406157</dc:identifier><dc:language>en</dc:language>",
        &manifest,
        "<itemref idref=\"c0\"/>",
        files,
    );
    let r = native_run(
        &bare,
        |o| o.metadata_fill = true,
        &mut |url: &str| match url {
            "https://openlibrary.org/isbn/9780306406157.json" => {
                Ok(r#"{"title":"Filled Title","authors":[{"key":"/authors/OL1A"}]}"#.into())
            }
            "https://openlibrary.org/authors/OL1A.json" => Ok(r#"{"name":"Filled Author"}"#.into()),
            _ => Err(format!("unexpected {url}")),
        },
    );
    let opf = String::from_utf8(r.normalized["OEBPS/content.opf"].clone()).unwrap();
    assert!(opf.contains(">Filled Title</dc:title>"), "{opf}");
    let c = deckle_core::inspect::inspect_kfx(&r.converted).unwrap();
    assert_eq!(c.info.title, "Filled Title");
    assert_eq!(names(&c.info), ["Filled Author"]);
    let k = deckle_core::inspect::inspect_kfx(&r.kfx).unwrap();
    assert_eq!(k.info.title, "Filled Title");
    assert_eq!(names(&k.info), ["Author, Filled"]);
}

fn names(info: &deckle_core::inspect::BookInfo) -> Vec<&str> {
    info.creators.iter().map(|c| c.name.as_str()).collect()
}

/// A font the book embeds goes through `normalize` untouched and is embedded in the built-in
/// book, byte for byte.
#[test]
fn an_embedded_font_survives_normalize_and_is_embedded_in_the_built_in_book() {
    let epub = deckle_kfx::fixtures::kfxgen("sources/fonts.epub");
    let font = zip_entries(&epub)
        .remove("OEBPS/LiberationSerif-Regular.ttf")
        .unwrap();
    let r = native_run(&epub, |_| {}, &mut no_fetch);
    assert_eq!(
        r.normalized.get("OEBPS/LiberationSerif-Regular.ttf"),
        Some(&font)
    );
    let doc = deckle_kfx::container::read_kfx(&r.kfx).unwrap();
    let face = Sym::new("$418");
    let faces: Vec<&[u8]> = doc
        .fragments
        .all(&face)
        .filter_map(|f| f.value.as_blob())
        .collect();
    assert_eq!(faces, [font.as_slice()]);
}

/// A language tag `normalize` repairs (`de_AT` to `de-AT`): the repaired tag is in the OPF
/// and on the chapter's root, the converter writes its primary language (`de`: like calibre it
/// keeps only that, from `de_AT` as from `de-AT`, so it doesn't need the repair), and the
/// finished book carries the whole tag, which finishing stamps from the book's details.
#[test]
fn the_language_normalize_repairs_is_the_built_in_books_language() {
    let dir = tempfile::tempdir().unwrap();
    let epub = epub_of(
        dir.path(),
        "language.epub",
        "<dc:title>Pairing</dc:title><dc:creator>Test Author</dc:creator>\
         <dc:language>de_AT</dc:language>",
        &format!("{NAV_ITEM}{C0_ITEM}"),
        "<itemref idref=\"c0\"/>",
        &[
            ("nav.xhtml", NAV),
            ("c0.xhtml", &page("Eins", "<h1>Eins</h1><p>Text.</p>")),
        ],
    );
    let r = native_run(&epub, |_| {}, &mut no_fetch);
    assert!(r.report.normalize.language_tags_fixed >= 1);
    let c = deckle_core::inspect::inspect_kfx(&r.converted).unwrap();
    assert_eq!(c.info.language, "de", "the converter's language");
    let opf = String::from_utf8(r.normalized["OEBPS/content.opf"].clone()).unwrap();
    assert!(opf.contains(">de-AT</dc:language>"), "{opf}");
    let c0 = String::from_utf8(r.normalized["OEBPS/c0.xhtml"].clone()).unwrap();
    let doc = roxmltree::Document::parse(&c0).unwrap();
    let root = doc.root_element();
    assert_eq!(root.attribute("lang"), Some("de-AT"), "{c0}");
    assert_eq!(
        root.attribute(("http://www.w3.org/XML/1998/namespace", "lang")),
        Some("de-AT"),
        "{c0}"
    );
    let k = deckle_core::inspect::inspect_kfx(&r.kfx).unwrap();
    assert_eq!(k.info.language, "de-AT");
}

/// The app's send thread and the server's daemon thread take the CLI's 16 MiB (#116): a debug
/// build reads a page nested 256 levels deep, the reader's limit, with about 4 MiB, and on the
/// default 2 MiB it aborted in the inspect stage, before the converter's own thread.
#[test]
fn a_page_nested_256_deep_converts_on_the_apps_16_mib_thread() {
    let dir = tempfile::tempdir().unwrap();
    let body = format!(
        "<p>{}deep{}</p>",
        "<span>".repeat(253),
        "</span>".repeat(253)
    );
    let epub = book_of(dir.path(), "deep.epub", &body);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let kind = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let opts = converter_opts(&out, KindleConverter::Native, no_previewer());
            deckle_core::pipeline::prepare_with(&epub, &opts, &mut |_| {}, &mut no_fetch)
                .expect("prepared")
                .kind
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(kind, BookKind::Kfx);
}
