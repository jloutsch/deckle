// SPDX-License-Identifier: GPL-3.0-or-later
//! The whole pipeline for one book: (import) → inspect → normalize → convert → repackage →
//! deliver.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::compat::{self, SendUse};
use crate::cover_rule::{AsinChoice, Decision, DeviceClass, MatchResult, Override, decide};
use crate::deliver::{Conn, DeliverError, DeliverOptions, Target, deliver_named_reporting};
use crate::devices::TransportKind;
use crate::inspect::{BookInfo, inspect};
use crate::matcher::{Fetcher, MatchOutcome, match_book};
use crate::metadata_fill::{FillOutcome, Metadata};
use crate::normalize::{GeneratedCover, NormalizeOptions, NormalizeReport, normalize};
use crate::previewer;
use crate::wordwise::{WordWiseOptions, WordWiseOutput, WordWiseSummary};
use crate::xray::{LlmConfig, XRayOptions, XRaySummary};
pub use deckle_cover::Template as CoverTemplate;
use deckle_kfx::convert::{CdeType, ConvertOptions, ConvertOutput, kfx_to_kfx, kpf_to_kfx};
use deckle_kfx::metadata::{fix_language, generate_asin};

/// Which cover a book goes out with (the Books tab's cover picker, Books and Kindle §8).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CoverPick {
    /// The book's own; a generated one only when it has none and `generated_cover` is on.
    #[default]
    Auto,
    /// Deckle's typographic cover, in place of the book's own: `None` the template by the
    /// book's hash.
    Generated(Option<CoverTemplate>),
    /// An image file (an Open Library cover, say), in place of the book's own.
    Image(PathBuf),
}

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub preset: Option<crate::preset::Preset>,
    /// Legacy default; the cover rule decides unless `cde_override` is set.
    pub cde_type: CdeType,
    /// Owner override for this run (per book or per device).
    pub cde_override: Option<CdeType>,
    /// Look up an Amazon edition (Open Library) when the device needs a real ASIN.
    pub amazon_match: bool,
    /// A typographic cover for a book that has none (issue #27): `None` off, `Some(None)` the
    /// template by the book's hash, `Some(Some(t))` template `t`.
    pub generated_cover: Option<Option<CoverTemplate>>,
    /// Fill title, author, series, description and subjects the EPUB leaves empty from Open
    /// Library (opt-in network, issue #28).
    pub metadata_fill: bool,
    /// Curly quotes, dashes, ellipses and empty-paragraph cleanup in normalize (issue #30).
    pub typography: bool,
    /// Footnotes and endnotes to Kindle pop-up notes in normalize (issue #31).
    pub popup_notes: bool,
    /// The cover picked for this book.
    pub cover: CoverPick,
    /// Spike 2 passed on this device: real ASINs keep our sidecars.
    pub verified_real_asin: bool,
    /// An ASIN the owner typed (design §3); replaces Match. `None`: Match, else generated.
    pub asin: Option<String>,
    /// `None`: no page list; `Some(None)`: auto; `Some(Some(n))`: n pages.
    pub pages: Option<Option<u32>>,
    pub target: Target,
    pub previewer: Option<PathBuf>,
    pub keep_work_dir: bool,
    /// X-Ray sidecar on EBOK books (design §4.5).
    pub xray: XRayMode,
    /// LLM descriptions for X-Ray when set (design §7).
    pub llm: Option<LlmConfig>,
    /// Wikipedia summaries for X-Ray terms (opt-in network).
    pub wikipedia: bool,
    /// Chapter recaps and the book summary (issue #29), as asked; `None` = off. Needs `llm`.
    pub recaps: Option<crate::recaps::Extras>,
    /// Word Wise sidecar on EBOK books; `None` = off.
    pub word_wise: Option<WordWiseOptions>,
    /// Older copies of this book under other names in `documents/` (the library's send
    /// records); removed after delivery, on the same connection (Kindle-updates design §4).
    pub replaces: Vec<String>,
    /// Where each copy `replaces` removes is kept first, file and `.sdr` (an upgrade, Books and
    /// Kindle design §6). A copy that can't be kept stays on the Kindle.
    pub originals: Option<PathBuf>,
    /// What makes a Kindle book of an EPUB: see [`route`].
    pub kindle_converter: KindleConverter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum XRayMode {
    #[default]
    Off,
    /// Build one whenever the book ships as EBOK.
    Auto,
}

/// The Kindle converter setting (native KFX design, "Integration (phase 4)"). A fixed-layout
/// book always goes to Kindle Previewer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KindleConverter {
    /// Kindle Previewer when it is found, else the built-in converter.
    Previewer,
    /// The built-in converter, never Previewer, for a reflowable book.
    Native,
    /// The built-in converter, and Previewer, when found, for a book it can't convert. The
    /// default when nothing is set.
    #[default]
    Auto,
}

/// The warning on a book the built-in converter made because Kindle Previewer isn't installed,
/// under the `previewer` setting (once per book; not under `native` or `auto`).
pub const MADE_BY_BUILT_IN: &str =
    "convert: made by the built-in converter (beta); Kindle Previewer is not installed";

/// What converts one book, as [`route`] picks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Native,
    Previewer,
}

/// What converts a book under the setting `c`: Previewer for a fixed-layout book, and today's
/// "not installed" error when it isn't found; for a reflowable book, Previewer only when the
/// setting asks for it and it is found, else the built-in converter.
pub fn route(
    c: KindleConverter,
    fixed_layout: bool,
    previewer_found: bool,
) -> Result<Route, String> {
    match (fixed_layout, previewer_found) {
        (true, true) => Ok(Route::Previewer),
        (true, false) => Err(previewer::ConvertError::PreviewerMissing {
            download_url: previewer::PREVIEWER_DOWNLOAD_URL,
        }
        .to_string()),
        (false, true) if c == KindleConverter::Previewer => Ok(Route::Previewer),
        (false, _) => Ok(Route::Native),
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RunReport {
    pub input: PathBuf,
    pub info: BookInfo,
    pub normalize: NormalizeReport,
    pub kpf: Option<PathBuf>,
    pub kfx: Option<PathBuf>,
    pub delivered: Option<PathBuf>,
    pub pages: Option<u32>,
    pub asin: Option<String>,
    /// The KFX's end position (`erl`), recorded so a later reading position can be a percent.
    pub end_position: Option<i64>,
    pub cde_type: Option<String>,
    pub decision: Option<Decision>,
    pub matched: Option<String>,
    /// What the Open Library metadata fill did, when it was on.
    pub metadata_fill: Option<FillOutcome>,
    /// What went into the X-Ray sidecar, when one shipped.
    pub xray: Option<XRaySummary>,
    /// What went into the Word Wise sidecar, when one shipped.
    pub word_wise: Option<WordWiseSummary>,
    /// What the chapter recaps did, when they ran.
    pub recaps: Option<crate::recaps::RecapSummary>,
    pub work_dir: Option<PathBuf>,
    /// The target Kindle's firmware, when known (`system/version.txt`, or read over MTP).
    pub firmware: Option<String>,
    pub warnings: Vec<String>,
    /// Older copies of the book removed after delivery (Kindle-updates design §4).
    pub replaced: Vec<String>,
    /// `"<stage>: <message>"` of the stage that failed.
    pub error: Option<String>,
    pub stage_ms: BTreeMap<&'static str, u64>,
}

impl RunReport {
    pub fn push_size_warning(&mut self, len: usize) {
        if let Some(w) = ConvertOutput::size_warning(len) {
            self.warnings.push(w);
        }
    }
}

/// Author names for the KFX: `file-as` when present, else the display name (stamped in sort form).
pub fn kfx_authors(info: &BookInfo) -> Vec<String> {
    info.creators
        .iter()
        .map(|c| {
            c.file_as
                .clone()
                .filter(|f| !f.trim().is_empty())
                .unwrap_or_else(|| c.name.clone())
        })
        .collect()
}

/// Seed for the generated ASIN: the first identifier, else title + first author.
pub fn asin_seed(info: &BookInfo) -> Vec<u8> {
    match info.identifiers.first() {
        Some(id) => id.as_bytes().to_vec(),
        None => format!(
            "{}|{}",
            info.title,
            info.creators.first().map(|c| c.name.as_str()).unwrap_or("")
        )
        .into_bytes(),
    }
}

/// What a prepared book asks for when it's finished: it travels with the KPF into the outbox
/// (`prepared.json`, device-aware build §4.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wishes {
    /// The book's own CDE override; `None` lets the cover rule (and the device's override) decide.
    pub cde_override: Option<CdeType>,
    /// `None`: no page list; `Some(None)`: auto; `Some(Some(n))`: n pages. In JSON: absent,
    /// `null`, `n`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub pages: Option<Option<u32>>,
    pub xray: XRayMode,
    /// The Word Wise level wanted; `None` = off.
    pub word_wise: Option<u8>,
}

/// A field that is present (even as `null`) is `Some`.
fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

impl Wishes {
    /// The travelling part of `opts`.
    pub fn of(opts: &RunOptions) -> Self {
        Wishes {
            cde_override: opts.cde_override,
            pages: opts.pages,
            xray: opts.xray,
            word_wise: opts.word_wise.as_ref().map(|w| w.level),
        }
    }
}

/// What a [`Prepared`] book file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookKind {
    /// Previewer's KPF (or the MOBI it makes of a fixed-layout book, or a fixed-layout AZW3 as
    /// it came).
    Kpf,
    /// The built-in converter's KFX, not yet finished for a Kindle.
    Kfx,
}

/// A book converted up to the KPF or the built-in converter's KFX: everything before the
/// device matters (inspect, normalize, convert). [`finish`] does the rest for a given Kindle.
#[derive(Debug)]
pub struct Prepared {
    /// The report so far: input, book info, normalize, KPF, work dir, warnings, timings.
    pub report: RunReport,
    /// The converted book: in the work dir, or `book.kpf` (Previewer's) or `book.kfx` (the
    /// built-in converter's) in a queued entry.
    pub book: PathBuf,
    pub kind: BookKind,
    pub wishes: Wishes,
    /// The device file name; `None` uses `<Author sort> - <Title>.kfx`.
    pub name: Option<String>,
    /// Removes the work dir with the book unless it was kept.
    _work: Option<tempfile::TempDir>,
}

impl Prepared {
    /// A book prepared earlier (a queued entry): its KPF, info and wishes. A built-in
    /// converter's book sets `kind` to [`BookKind::Kfx`] after.
    pub fn from_parts(
        input: PathBuf,
        info: BookInfo,
        kpf: PathBuf,
        wishes: Wishes,
        name: Option<String>,
    ) -> Self {
        Prepared {
            report: RunReport {
                input,
                kpf: Some(kpf.clone()),
                info,
                ..Default::default()
            },
            book: kpf,
            kind: BookKind::Kpf,
            wishes,
            name,
            _work: None,
        }
    }
}

/// Runs `$expr` as stage `$name`, timing it; on error records `"<stage>: <message>"` and
/// returns `$bail`.
macro_rules! stage {
    ($report:ident, $on_stage:ident, $name:literal, $expr:expr, $bail:expr) => {{
        $on_stage($name);
        let t = Instant::now();
        let r = $expr;
        $report
            .stage_ms
            .insert($name, t.elapsed().as_millis() as u64);
        match r {
            Ok(v) => v,
            Err(e) => {
                $report.error = Some(format!("{}: {}", $name, e));
                return $bail;
            }
        }
    }};
}

/// Runs every stage; never panics, failures land in `report.error`.
pub fn run(epub: &Path, opts: &RunOptions) -> RunReport {
    run_with_progress(epub, opts, &mut |_| {})
}

/// Like [`run`], calling `on_stage` with the stage name just before each stage starts.
pub fn run_with_progress(
    epub: &Path,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
) -> RunReport {
    match prepare(epub, opts, on_stage) {
        // One device connection for the probe and the delivery: an MTP Kindle resets on close.
        Ok(prepared) => finish(&prepared, &mut Conn::new(&opts.target), opts, on_stage),
        Err(report) => *report,
    }
}

/// The device-independent stages: (import) → inspect → (fill) → normalize → convert (Previewer
/// → KPF, or the built-in converter → KFX, as [`route`] picks). `Err` carries the report with
/// the failing stage in `error`.
pub fn prepare(
    epub: &Path,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
) -> Result<Prepared, Box<RunReport>> {
    prepare_with(epub, opts, on_stage, &mut crate::matcher::http_fetch)
}

/// [`prepare`] with the fetcher for the metadata fill (tests pass one that stays offline).
pub fn prepare_with(
    epub: &Path,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
    fetch: &mut Fetcher,
) -> Result<Prepared, Box<RunReport>> {
    if let Some(prepared) = prepare_kindle_fixed_layout(epub, opts, on_stage) {
        return prepared;
    }
    let mut report = RunReport {
        input: epub.to_path_buf(),
        ..Default::default()
    };
    let work = match tempfile::Builder::new().prefix("deckle-").tempdir() {
        Ok(d) => d,
        Err(e) => {
            report.error = Some(format!("workdir: {e}"));
            return Err(Box::new(report));
        }
    };
    let (work_path, work) = if opts.keep_work_dir {
        (work.keep(), None)
    } else {
        (work.path().to_path_buf(), Some(work))
    };
    report.work_dir = opts.keep_work_dir.then(|| work_path.clone());

    // A Word document, PDF or text file becomes an EPUB first; every later stage is the same
    // (DOCX spec §3, PDF spec §6, TXT spec §3). The import's warnings (a PDF's quality note
    // first) become the run's.
    let source = if crate::import::needs_import(epub) {
        let imported = stage!(
            report,
            on_stage,
            "import",
            crate::import::import(epub, &work_path, "imported.epub").expect("an importable source"),
            Err(Box::new(report))
        );
        report.warnings.extend(imported.warnings);
        imported.epub
    } else {
        epub.to_path_buf()
    };
    let mut info = stage!(
        report,
        on_stage,
        "inspect",
        inspect(&source),
        Err(Box::new(report))
    );
    // Previewer is looked for once the book is known to be fixed layout or not (before the
    // network lookup and normalize). Only "not installed" counts as not found: a Previewer that
    // is there but won't start is an error whenever the book would have gone to it.
    let located = previewer::locate(opts.previewer.as_deref());
    let missing = matches!(
        located,
        Err(previewer::ConvertError::PreviewerMissing { .. })
    );
    let route = match route(opts.kindle_converter, info.fixed_layout, !missing) {
        Ok(r) => r,
        Err(e) => {
            report.error = Some(format!("previewer: {e}"));
            return Err(Box::new(report));
        }
    };
    if route == Route::Previewer
        && let Err(e) = &located
    {
        report.error = Some(format!("previewer: {e}"));
        return Err(Box::new(report));
    }
    // Fill-empty only: the book's own metadata always wins; a failed lookup is a warning.
    let fill = if opts.metadata_fill {
        on_stage("fill");
        let t = Instant::now();
        let (outcome, wrote) = crate::metadata_fill::fill(&mut info, fetch);
        report
            .stage_ms
            .insert("fill", t.elapsed().as_millis() as u64);
        if let FillOutcome::Error { message } = &outcome {
            report
                .warnings
                .push(format!("metadata lookup failed: {message}"));
        }
        report.metadata_fill = Some(outcome);
        wrote
    } else {
        Metadata::default()
    };
    report.info = info.clone();
    report.warnings.extend(info.warnings.iter().cloned());
    // A fixed-layout page is laid out on purpose: no text changes, no text enrichments
    // (fixed-layout spec §2, §8).
    if info.fixed_layout {
        report.warnings.extend(fixed_layout_skips(opts));
    }

    let (generated_cover, replace_cover) = cover_for(
        &info,
        &opts.cover,
        opts.generated_cover,
        &mut report.warnings,
    );
    let normalized = work_path.join("normalized.epub");
    let normalize_opts = NormalizeOptions {
        preset: opts.preset,
        fill,
        typography: opts.typography && !info.fixed_layout,
        generated_cover,
        replace_cover,
        popup_notes: opts.popup_notes && !info.fixed_layout,
        ..Default::default()
    };
    let nreport = stage!(
        report,
        on_stage,
        "normalize",
        normalize(&source, &normalized, &normalize_opts),
        Err(Box::new(report))
    );
    report.warnings.extend(nreport.warnings.iter().cloned());
    report.normalize = nreport;
    if !info.fixed_layout {
        add_recaps(&normalized, opts, &mut report, on_stage);
    }

    let (book, kind) = stage!(
        report,
        on_stage,
        "convert",
        convert(
            &normalized,
            &work_path,
            route,
            &located,
            opts.kindle_converter,
            info.fixed_layout,
            &mut report.warnings
        ),
        Err(Box::new(report))
    );
    // The built-in converter stood in for a missing Previewer under `previewer`: the book's
    // row says so.
    if missing && kind == BookKind::Kfx && opts.kindle_converter == KindleConverter::Previewer {
        report.warnings.push(MADE_BY_BUILT_IN.to_owned());
    }
    report.kpf = Some(book.clone());
    Ok(Prepared {
        report,
        book,
        kind,
        wishes: Wishes::of(opts),
        name: None,
        _work: work,
    })
}

/// The convert stage: the built-in converter's `converted.kfx` in `work` (not `book.kfx`, the
/// name [`finish`] keeps the finished book under), or Previewer's KPF in `work/previewer`, as
/// `route` says. Under `auto`, a book the built-in converter refuses goes to the Previewer
/// `located`, when there is one. With no Previewer and a setting other than `native`, a book it
/// refuses for something [`deckle_kfxgen::AS_TEXT`] names (math, say) is converted again with
/// that written as its text. Each converter's warnings land in `warnings`, its name first.
fn convert(
    normalized: &Path,
    work: &Path,
    route: Route,
    located: &Result<previewer::Previewer, previewer::ConvertError>,
    converter: KindleConverter,
    fixed_layout: bool,
    warnings: &mut Vec<String>,
) -> Result<(PathBuf, BookKind), String> {
    let auto = converter == KindleConverter::Auto;
    if route == Route::Native {
        let kfx = work.join("converted.kfx");
        let failure = match built_in(
            normalized,
            &kfx,
            &deckle_kfxgen::convert::ConvertOptions::default(),
        ) {
            Ok(said) => {
                warnings.extend(converter_notes(&said));
                return Ok((kfx, BookKind::Kfx));
            }
            Err(f) => f,
        };
        // The second run is a whole conversion of the same book, so its notes replace the first's.
        if matches!(
            located,
            Err(previewer::ConvertError::PreviewerMissing { .. })
        ) && converter != KindleConverter::Native
            && can_be_text(&failure.refusal)
        {
            let as_text = deckle_kfxgen::convert::ConvertOptions {
                unsupported_as_text: true,
                ..Default::default()
            };
            return match built_in(normalized, &kfx, &as_text) {
                Ok(said) => {
                    warnings.extend(converter_notes(&said));
                    Ok((kfx, BookKind::Kfx))
                }
                Err(again) => {
                    warnings.extend(converter_notes(&again.warnings));
                    Err(again.refusal.to_string())
                }
            };
        }
        warnings.extend(converter_notes(&failure.warnings));
        match located {
            Ok(_) if auto => warnings.push(trying_previewer(&failure.refusal)),
            Err(e) if auto && !matches!(e, previewer::ConvertError::PreviewerMissing { .. }) => {
                warnings.push(format!(
                    "convert: couldn't fall back to Kindle Previewer: {e}"
                ));
                return Err(failure.refusal.to_string());
            }
            _ => return Err(failure.refusal.to_string()),
        }
    }
    // `prepare_with` stops before this stage when `route` is `Previewer` and it wasn't located.
    let previewer = located.as_ref().map_err(ToString::to_string)?;
    let kpf = previewer::convert_as(previewer, normalized, &work.join("previewer"), fixed_layout)
        .map_err(|e| e.to_string())?;
    warnings.extend(
        kpf.log_issues
            .iter()
            .filter(|i| i.should_surface())
            .map(|i| format!("previewer: {}", i.message)),
    );
    Ok((kpf.kpf, BookKind::Kpf))
}

/// The built-in converter's KFX of `normalized`, written to `out`: its warnings, or why it made
/// none. One runs at a time in this process ([`one_at_a_time`]), and its bytes are written and
/// dropped before the next starts: a conversion can use about 1 GiB of working memory.
fn built_in(
    normalized: &Path,
    out: &Path,
    opts: &deckle_kfxgen::convert::ConvertOptions,
) -> Result<Vec<String>, deckle_kfxgen::Failure> {
    one_at_a_time(|| {
        let deckle_kfxgen::Native { bytes, warnings } =
            deckle_kfxgen::epub_to_kfx(normalized, opts)?;
        match std::fs::write(out, bytes) {
            Ok(()) => Ok(warnings),
            Err(e) => Err(deckle_kfxgen::Failure {
                refusal: deckle_kfxgen::Refusal::Invalid(format!("couldn't write the KFX: {e}")),
                warnings,
            }),
        }
    })
}

/// Runs `f` while no other built-in conversion runs in this process: the app, `watch` and a
/// server can each start several books at once, and each conversion can use about 1 GiB.
/// Process-wide on purpose: two processes may each run one.
fn one_at_a_time<T>(f: impl FnOnce() -> T) -> T {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    #[cfg(test)]
    TURNS_TAKEN.with(|n| n.set(n.get() + 1));
    f()
}

// How many times this thread took `one_at_a_time`'s turn (tests).
#[cfg(test)]
thread_local! {
    static TURNS_TAKEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The most of the built-in converter's warnings a run keeps; the rest are counted.
const CONVERTER_NOTES: usize = 20;

/// The built-in converter's warnings `said`, as run warnings: the first [`CONVERTER_NOTES`],
/// then one line counting the rest, with what the converter's own last line counted.
fn converter_notes(said: &[String]) -> Vec<String> {
    // The converter keeps `MAX_WARNINGS` lines at most, the last one "  and N more warnings".
    let (said, uncounted) = match said.split_last() {
        Some((last, kept)) if said.len() == deckle_limits::MAX_WARNINGS => {
            match last
                .trim_start()
                .strip_prefix("and ")
                .and_then(|rest| rest.split(' ').next())
                .and_then(|n| n.parse::<usize>().ok())
            {
                Some(n) => (kept, n),
                None => (said, 0),
            }
        }
        _ => (said, 0),
    };
    let mut notes: Vec<String> = said
        .iter()
        .take(CONVERTER_NOTES)
        .map(|w| said_by_converter(w))
        .collect();
    let more = said.len().saturating_sub(CONVERTER_NOTES) + uncounted;
    if more > 0 {
        let s = if more == 1 { "" } else { "s" };
        notes.push(format!(
            "convert: and {more} more note{s} from the built-in converter"
        ));
    }
    notes
}

/// A warning the built-in converter gave, as a run warning.
fn said_by_converter(w: &str) -> String {
    format!("convert: {}", w.trim_start())
}

/// Whether `refusal` is for content the built-in converter can write as its text when asked
/// ([`deckle_kfxgen::AS_TEXT`]).
fn can_be_text(refusal: &deckle_kfxgen::Refusal) -> bool {
    matches!(refusal, deckle_kfxgen::Refusal::Unsupported { feature, .. }
        if deckle_kfxgen::AS_TEXT.contains(&feature.as_str()))
}

/// The warning, at the point of falling back, that Previewer is tried for a book the built-in
/// converter refused, and why.
fn trying_previewer(refusal: &deckle_kfxgen::Refusal) -> String {
    let reason = match refusal {
        deckle_kfxgen::Refusal::Unsupported { feature, .. } => format!("can't do {feature} yet"),
        other => format!("couldn't convert this book ({other})"),
    };
    format!("convert: the built-in converter {reason}; trying Kindle Previewer")
}

/// A run's `error` is the built-in converter refusing content it can't do yet (math, say), which
/// Kindle Previewer converts. Not its other refusals: an empty book, a limit, a timeout, or a book
/// it couldn't read or write. The words come from the refusal itself, as [`convert`] reports it.
pub fn previewer_could_convert(error: &str) -> bool {
    let unsupported = deckle_kfxgen::Refusal::Unsupported {
        feature: String::new(),
        file: String::new(),
    }
    .to_string();
    error.starts_with("convert: ") && error.ends_with(&unsupported)
}

/// Chapter recaps and the book summary written into the normalized EPUB when asked for (AI
/// extras design §4, §13). Never fails the run: every problem is a warning, and the book ships
/// without them.
fn add_recaps(
    normalized: &Path,
    opts: &RunOptions,
    report: &mut RunReport,
    on_stage: &mut dyn FnMut(&'static str),
) {
    let Some(extras) = &opts.recaps else {
        return;
    };
    let Some(llm) = &opts.llm else {
        report.warnings.push(extras.needs_llm());
        return;
    };
    on_stage("recaps");
    let t = Instant::now();
    let recap_opts = extras.options(llm.clone());
    let done = std::fs::read(normalized)
        .map_err(|e| e.to_string())
        .and_then(|before| {
            let (after, summary) = crate::recaps::add(&before, &recap_opts)?;
            if after != before {
                std::fs::write(normalized, after).map_err(|e| e.to_string())?;
            }
            Ok(summary)
        });
    match done {
        Ok(Some(summary)) => {
            report.warnings.extend(summary.warnings.iter().cloned());
            report.recaps = Some(summary);
        }
        Ok(None) => {}
        Err(e) => report
            .warnings
            .push(format!("{} skipped: {e}", capitalized(&extras.names()))),
    }
    report
        .stage_ms
        .insert("recaps", t.elapsed().as_millis() as u64);
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The one warning naming every text extra `opts` asks for that a fixed-layout book skips.
fn fixed_layout_skips(opts: &RunOptions) -> Option<String> {
    let asked: Vec<String> = [
        (opts.typography, "typography"),
        (opts.popup_notes, "pop-up notes"),
        (opts.xray == XRayMode::Auto, "X-Ray"),
        (opts.word_wise.is_some(), "Word Wise"),
        (opts.pages.is_some(), "page numbers"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, what)| what.to_owned())
    .chain(opts.recaps.as_ref().map(crate::recaps::Extras::names))
    .collect();
    (!asked.is_empty()).then(|| format!("fixed-layout book: {} skipped", asked.join(", ")))
}

/// A fixed-layout Kindle book (an AZW3, or a MOBI with a KF8 part) is already what Previewer
/// would make: it's prepared as it is, with no import, normalize or Previewer, and finished like
/// any fixed-layout book (fixed-layout spec §3, §9 phase 4). `None` for anything else.
fn prepare_kindle_fixed_layout(
    path: &Path,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
) -> Option<Result<Prepared, Box<RunReport>>> {
    if !deckle_mobi::is_mobi_file(path) {
        return None;
    }
    let meta = std::fs::read(path)
        .ok()
        .and_then(|b| deckle_mobi::read_meta(&b).ok())
        .filter(|m| m.fixed_layout)?;
    on_stage("inspect");
    let mut report = RunReport {
        input: path.to_path_buf(),
        ..Default::default()
    };
    let refused = if meta.drm {
        Some("this book is DRM-protected, and Deckle never removes DRM; use a DRM-free copy")
    } else if !meta.kf8 {
        Some("a fixed-layout MOBI with no KF8 part, which current Kindles don't show as made")
    } else {
        None
    };
    if let Some(why) = refused {
        report.error = Some(format!("inspect: {why}"));
        return Some(Err(Box::new(report)));
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    report.info = crate::inspect::from_kindle(&meta, &stem);
    report
        .warnings
        .push("a fixed-layout Kindle book: sent as it is, without Kindle Previewer".into());
    report.warnings.extend(fixed_layout_skips(opts));
    report.kpf = Some(path.to_path_buf());
    Some(Ok(Prepared {
        report,
        book: path.to_path_buf(),
        kind: BookKind::Kpf,
        wishes: Wishes::of(opts),
        name: None,
        _work: None,
    }))
}

/// The cover normalize adds, and whether it replaces the book's own: what `pick` asks for,
/// else a generated one for a coverless book when `auto` is on. A cover that can't be made is a
/// warning, and the book keeps its own.
pub(crate) fn cover_for(
    info: &crate::inspect::BookInfo,
    pick: &CoverPick,
    auto: Option<Option<CoverTemplate>>,
    warnings: &mut Vec<String>,
) -> (Option<GeneratedCover>, bool) {
    let made = match pick {
        CoverPick::Auto => match (&info.cover_href, auto) {
            (None, Some(style)) => generated_cover(info, style),
            _ => return (None, false),
        },
        CoverPick::Generated(style) => generated_cover(info, *style),
        CoverPick::Image(path) => picked_cover(path).map(|c| (c, Vec::new())),
    };
    match made {
        Ok((cover, w)) => {
            warnings.extend(w);
            (Some(cover), *pick != CoverPick::Auto)
        }
        Err(e) => {
            warnings.push(format!("cover not generated: {e}"));
            (None, false)
        }
    }
}

/// An image file as a JPEG cover.
fn picked_cover(path: &Path) -> Result<GeneratedCover, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let img = crate::image_cap::load(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(GeneratedCover {
        style: "picked".into(),
        jpeg: crate::normalize::encode_jpeg(&img, 90)?,
    })
}

/// The cover for a book that has none, from its (filled) metadata: `style`, or the template
/// its identifier hashes to.
fn generated_cover(
    info: &crate::inspect::BookInfo,
    style: Option<CoverTemplate>,
) -> Result<(GeneratedCover, Vec<String>), String> {
    let text = deckle_cover::CoverText {
        title: info.title.clone(),
        authors: info.creators.iter().map(|c| c.name.clone()).collect(),
        series: info
            .series
            .as_ref()
            .map(|s| deckle_cover::series_line(&s.name, s.index)),
    };
    let key = info.identifiers.first().unwrap_or(&info.title);
    let style = style.unwrap_or_else(|| CoverTemplate::choose(key, &text));
    let cover = deckle_cover::render(&text, style)?;
    Ok((
        GeneratedCover {
            style: style.name().to_owned(),
            jpeg: cover.jpeg,
        },
        cover.warnings,
    ))
}

/// The device-dependent stages for the Kindle on `conn`: cover rule → repackage → enrich →
/// deliver. `opts.target` is not used: the connection's target is. Never panics.
pub fn finish(
    prepared: &Prepared,
    conn: &mut Conn<'_>,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
) -> RunReport {
    finish_with(
        prepared,
        conn,
        opts,
        on_stage,
        &mut crate::wordwise::http_get_bytes,
    )
}

/// Removes Deckle's older copies of this book under other names, now that the new one is
/// written (Kindle-updates design §4): the files `named` (the library's records) and, on mass
/// storage and folders, other books with the same generated ASIN, title and authors (one with
/// only the ASIN in common stays, with a warning). Store books are never touched.
fn replace_older_copies(
    conn: &mut Conn<'_>,
    report: &mut RunReport,
    asin: &str,
    named: &[String],
    originals: Option<&Path>,
    delivered: &Path,
) {
    let new_name = delivered
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut old: Vec<String> = named.iter().filter(|n| **n != new_name).cloned().collect();
    if crate::inventory::is_generated_asin(asin) && !matches!(conn.target, Target::Mtp(_)) {
        let cache = crate::wordwise::default_cache_dir().join("inventory");
        if let Ok(inv) = crate::inventory::list_on(conn, Some(&cache)) {
            // A generated ASIN has four characters of hash, so another book can share it
            // (issue #42): the title and authors must match the new copy's too.
            let new_key = inv
                .books
                .iter()
                .find(|b| b.file == new_name)
                .and_then(same_book_key);
            for b in inv.books {
                if b.asin.as_deref() != Some(asin) || b.file == new_name || old.contains(&b.file) {
                    continue;
                }
                if new_key.is_some() && same_book_key(&b) == new_key {
                    old.push(b.file);
                } else {
                    report.warnings.push(format!(
                        "{} stays on the Kindle: it has this book's ASIN but another title or \
                         author. If it's an older copy of this book, remove it by hand.",
                        b.file
                    ));
                }
            }
        }
    }
    for file in old {
        if let Some(dir) = originals {
            match crate::inventory::copy_out(conn, &file, dir) {
                Ok(()) => {}
                // Already gone: nothing to keep or remove.
                Err(DeliverError::Refused(_)) => continue,
                Err(e) => {
                    report.warnings.push(format!(
                        "{file} stays on the Kindle: its copy couldn't be kept: {e}"
                    ));
                    continue;
                }
            }
        }
        match crate::inventory::remove_on(conn, &file) {
            Ok(_) => report.replaced.push(file),
            // Already gone (removed by hand since that send).
            Err(DeliverError::Refused(_)) => {}
            Err(e) => report
                .warnings
                .push(format!("the older copy {file} is still on the Kindle: {e}")),
        }
    }
}

/// What tells two books on the Kindle with the same generated ASIN apart: the title and the
/// authors, by their words: case, punctuation and order don't count, so an author stored as
/// `Testwright, Jane` by one send and `Jane Testwright` by another is the same. `None` without
/// a title.
fn same_book_key(book: &crate::inventory::DeviceBook) -> Option<(String, Vec<String>)> {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let title = words(book.title.as_deref()?).join(" ");
    if title.is_empty() {
        return None;
    }
    let mut authors: Vec<String> = book
        .authors
        .iter()
        .map(|a| {
            let mut w = words(a);
            w.sort();
            w.join(" ")
        })
        .collect();
    authors.sort();
    Some((title, authors))
}

/// [`finish`] with the fetcher for the Word Wise database (a push passes one that refuses).
pub fn finish_with(
    prepared: &Prepared,
    conn: &mut Conn<'_>,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
    fetch: &mut crate::wordwise::FetchBytes<'_>,
) -> RunReport {
    let mut report = prepared.report.clone();
    let info = prepared.report.info.clone();
    let book = &prepared.book;
    let work_keep = report.work_dir.is_some();
    let work_path = report.work_dir.clone().unwrap_or_default();

    // Cover rule (design §5): decide PDOC/EBOK, the ASIN, and whether we write the thumbnail.
    let device_class = match conn.target {
        Target::Folder(_) => DeviceClass::Folder,
        Target::MassStorage(d) => DeviceClass::MassStorage {
            thumbnails_writable: d.thumbnails_writable,
        },
        Target::Mtp(_) => DeviceClass::Mtp,
    };
    let user = match opts.cde_override {
        Some(CdeType::Ebok) => Override::PreferFeatures,
        Some(CdeType::Pdoc) => Override::PreferCover,
        None => Override::None,
    };
    let needs_match = opts.amazon_match
        && matches!(
            device_class,
            DeviceClass::Mtp
                | DeviceClass::MassStorage {
                    thumbnails_writable: false
                }
        );
    let manual = match opts.asin.as_deref().map(crate::cover_rule::manual_asin) {
        Some(Err(e)) => {
            report.error = Some(e);
            return report;
        }
        Some(Ok(a)) => Some(a),
        None => None,
    };
    // A typed ASIN replaces Match (design §3).
    let matched = if let Some(asin) = manual {
        MatchResult::Candidate {
            asin,
            verified: opts.verified_real_asin,
        }
    } else if needs_match {
        on_stage("match");
        let t = Instant::now();
        let outcome = match_book(&info, &mut crate::matcher::http_fetch);
        report
            .stage_ms
            .insert("match", t.elapsed().as_millis() as u64);
        match outcome {
            MatchOutcome::Candidate { asin, .. } => {
                report.matched = Some(asin.clone());
                MatchResult::Candidate {
                    asin,
                    verified: opts.verified_real_asin,
                }
            }
            MatchOutcome::NotFound => MatchResult::None,
            MatchOutcome::Error(e) => {
                report.warnings.push(format!("edition lookup failed: {e}"));
                MatchResult::None
            }
        }
    } else {
        MatchResult::None
    };
    let decision = decide(&device_class, &matched, user);
    let asin = match &decision.asin {
        AsinChoice::Real(a) => a.clone(),
        AsinChoice::Generated => generate_asin(&asin_seed(&info)),
    };
    let cde_type = decision.cde;
    report.decision = Some(decision.clone());
    // Only Previewer makes a MOBI: a built-in book that reads as one is damaged, and fails below.
    if prepared.kind == BookKind::Kpf && is_mobi(book) {
        return finish_fixed_layout(prepared, conn, opts, on_stage, report, &decision, &asin);
    }
    // WordDumb does the same: the Kindle hides Word Wise hints unless the language is `en`.
    let english_word_wise = cde_type == CdeType::Ebok
        && opts.word_wise.is_some()
        && fix_language(info.language.split(['-', '_']).next().unwrap_or("")) == "en";
    let convert_opts = ConvertOptions {
        cde_type,
        asin: Some(asin.clone()),
        title: None,
        authors: if info.creators.is_empty() {
            None
        } else {
            Some(kfx_authors(&info))
        },
        language: Some(if english_word_wise {
            "en".to_owned()
        } else {
            info.language.clone()
        }),
        exact_language: english_word_wise,
        approximate_pages: opts.pages,
        container_id: None,
        creator: None,
    };
    let out = stage!(
        report,
        on_stage,
        "repackage",
        match prepared.kind {
            BookKind::Kpf => kpf_to_kfx(book, &convert_opts).map_err(|e| e.to_string()),
            BookKind::Kfx => finish_built_in(book, &convert_opts),
        },
        report
    );
    report.pages = out.pages;
    report.end_position = deckle_kfx::text::content_runs(&out.bytes)
        .ok()
        .map(|(_, e)| e);
    report.asin = Some(asin.clone());
    report.cde_type = Some(cde_type.as_str().to_owned());
    report.warnings.extend(
        out.warnings
            .iter()
            .filter(|w| !w.starts_with("KFX is "))
            .cloned(),
    );
    report.push_size_warning(out.bytes.len());
    let kfx_path = work_path.join("book.kfx");
    if work_keep && let Err(e) = std::fs::write(&kfx_path, &out.bytes) {
        report
            .warnings
            .push(format!("could not keep {}: {e}", kfx_path.display()));
    }
    report.kfx = work_keep.then_some(kfx_path);

    let mut deliver_opts = DeliverOptions::default();
    if decision.write_thumbnail {
        match crate::thumbnail::cover_jpeg_from_kfx(&out.bytes)
            .map(|c| crate::thumbnail::render(&c, crate::thumbnail::THUMBNAIL_HEIGHT))
        {
            Some(Ok(jpeg)) => {
                deliver_opts.thumbnail =
                    Some((crate::thumbnail::thumbnail_name(&asin, cde_type), jpeg))
            }
            Some(Err(e)) => report.warnings.push(format!("thumbnail not written: {e}")),
            None => report
                .warnings
                .push("thumbnail not written: the book has no cover".into()),
        }
    }
    let want_xray = cde_type == CdeType::Ebok && opts.xray == XRayMode::Auto;
    let word_wise = opts
        .word_wise
        .as_ref()
        .filter(|_| cde_type == CdeType::Ebok);
    if want_xray || word_wise.is_some() {
        on_stage("enrich");
        let t = Instant::now();
        match deckle_kfx::text::content_runs(&out.bytes) {
            Ok((runs, erl)) => {
                if want_xray {
                    let xray_opts = XRayOptions {
                        llm: opts.llm.clone(),
                        wikipedia: opts.wikipedia,
                    };
                    let built = crate::xray::build(
                        &asin,
                        &info.title,
                        &info
                            .creators
                            .iter()
                            .map(|c| c.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" & "),
                        &info.language,
                        &runs,
                        erl,
                        &xray_opts,
                    )
                    .map_err(|e| e.to_string());
                    if work_keep && let Ok(Some(x)) = &built {
                        keep_file(&mut report, &work_path, &x.file_name, &x.bytes);
                    }
                    attach_xray(&mut report, &mut deliver_opts, built);
                }
                if let Some(ww) = word_wise {
                    let built =
                        crate::wordwise::enrich(&runs, &asin, &out.asset_id, ww, conn, fetch);
                    if work_keep && let Ok(Some(w)) = &built {
                        keep_file(&mut report, &work_path, &w.file_name, &w.bytes);
                    }
                    attach_word_wise(&mut report, &mut deliver_opts, built, ww.level);
                }
            }
            Err(e) => report.warnings.push(format!(
                "X-Ray and Word Wise skipped: cannot read the KFX text: {e}"
            )),
        }
        report
            .stage_ms
            .insert("enrich", t.elapsed().as_millis() as u64);
    }
    let delivered = stage!(
        report,
        on_stage,
        "deliver",
        deliver_named_reporting(
            &out.bytes,
            &prepared
                .name
                .clone()
                .unwrap_or_else(|| crate::deliver::device_filename(&info)),
            conn,
            &deliver_opts,
        ),
        report
    );
    // The book is on the Kindle: a sidecar or thumbnail that didn't go is a warning.
    report.warnings.extend(delivered.warnings);
    let delivered = delivered.path;
    replace_older_copies(
        conn,
        &mut report,
        &asin,
        &opts.replaces,
        opts.originals.as_deref(),
        &delivered,
    );
    report.delivered = Some(delivered);
    // Known issues for this Kindle (design §6): warnings only, the book is already on it.
    let used = SendUse {
        ebok_without_cover_source: cde_type == CdeType::Ebok
            && decision.asin == AsinChoice::Generated
            && deliver_opts.thumbnail.is_none(),
        xray: report.xray.is_some(),
        word_wise: report.word_wise.is_some(),
    };
    let (compat_warnings, firmware) = device_compat(conn, &used);
    for w in compat_warnings {
        if !report.warnings.contains(&w) {
            report.warnings.push(w);
        }
    }
    report.firmware = firmware;
    report
}

/// Finishes the built-in converter's KFX at `path`. Its bytes live only for the call (which
/// needs about twice as much again while it works): the finished book is what stays.
fn finish_built_in(path: &Path, opts: &ConvertOptions) -> Result<ConvertOutput, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    kfx_to_kfx(&bytes, opts).map_err(|e| e.to_string())
}

/// Previewer's output is a MOBI, what it makes for a fixed-layout book (fixed-layout spec §4).
/// Read from the file, not its name: a queued entry keeps it as `book.kpf`.
fn is_mobi(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 68];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok_and(|()| deckle_mobi::is_mobi(&head))
}

/// A comic Deckle made from a CBZ or page folder (its `deckle-comic` identifier), as opposed to
/// a publisher's fixed-layout book.
fn is_deckle_comic(info: &BookInfo) -> bool {
    info.identifiers
        .iter()
        .any(|i| i.starts_with("urn:deckle:comic:"))
}

/// The device file name for a fixed-layout book: the KFX name, as `.azw3`.
pub fn azw3_name(info: &BookInfo) -> String {
    let kfx = crate::deliver::device_filename(info);
    format!("{}.azw3", kfx.strip_suffix(".kfx").unwrap_or(&kfx))
}

/// [`finish_with`] for a fixed-layout book: Previewer's joint MOBI cut to its KF8 half, stamped
/// with the cover rule's CDE type and ASIN, delivered as `.azw3` (fixed-layout spec §8). No
/// X-Ray, Word Wise or page list: they read KFX text, and a comic page has none.
fn finish_fixed_layout(
    prepared: &Prepared,
    conn: &mut Conn<'_>,
    opts: &RunOptions,
    on_stage: &mut dyn FnMut(&'static str),
    mut report: RunReport,
    decision: &Decision,
    asin: &str,
) -> RunReport {
    debug_assert_eq!(prepared.kind, BookKind::Kpf, "only Previewer makes a MOBI");
    let info = &prepared.report.info;
    let cde_type = decision.cde;
    let azw3 = stage!(
        report,
        on_stage,
        "repackage",
        std::fs::read(&prepared.book)
            .map_err(|e| e.to_string())
            .and_then(|joint| {
                deckle_mobi::azw3::kf8_only(
                    &joint,
                    &deckle_mobi::azw3::Stamp {
                        cde: cde_type.as_str(),
                        asin,
                    },
                )
                .map_err(|e| e.to_string())
            }),
        report
    );
    // Deckle's own comic is fitted to this Kindle's screen; a publisher's goes as it was made
    // (fixed-layout spec §7.1).
    let azw3 = match crate::screens::for_target(conn.target).filter(|_| is_deckle_comic(info)) {
        Some(screen) => {
            on_stage("fit");
            let t = Instant::now();
            let mut failed = 0;
            let fitted = deckle_mobi::azw3::map_images(&azw3, |img| {
                deckle_comic::pages::fit(img, screen).unwrap_or_else(|_| {
                    failed += 1;
                    None
                })
            });
            report
                .stage_ms
                .insert("fit", t.elapsed().as_millis() as u64);
            if failed > 0 {
                report.warnings.push(format!(
                    "{failed} page image(s) couldn't be fitted to the screen and went as they were"
                ));
            }
            match fitted {
                Ok(fitted) => fitted,
                Err(e) => {
                    report
                        .warnings
                        .push(format!("pages not fitted to the screen: {e}"));
                    azw3
                }
            }
        }
        None => azw3,
    };
    report.asin = Some(asin.to_owned());
    report.cde_type = Some(cde_type.as_str().to_owned());
    if let Some(work) = report.work_dir.clone() {
        keep_file(&mut report, &work, "book.azw3", &azw3);
    }

    let mut deliver_opts = DeliverOptions::default();
    if decision.write_thumbnail {
        match deckle_mobi::read_meta(&azw3)
            .ok()
            .and_then(|m| m.cover)
            .map(|c| crate::thumbnail::render(&c, crate::thumbnail::THUMBNAIL_HEIGHT))
        {
            Some(Ok(jpeg)) => {
                deliver_opts.thumbnail =
                    Some((crate::thumbnail::thumbnail_name(asin, cde_type), jpeg))
            }
            Some(Err(e)) => report.warnings.push(format!("thumbnail not written: {e}")),
            None => report
                .warnings
                .push("thumbnail not written: the book has no cover".into()),
        }
    }
    let name = prepared
        .name
        .as_deref()
        .map(|n| format!("{}.azw3", n.strip_suffix(".kfx").unwrap_or(n)))
        .unwrap_or_else(|| azw3_name(info));
    let delivered = stage!(
        report,
        on_stage,
        "deliver",
        deliver_named_reporting(&azw3, &name, conn, &deliver_opts),
        report
    );
    report.warnings.extend(delivered.warnings);
    let delivered = delivered.path;
    replace_older_copies(
        conn,
        &mut report,
        asin,
        &opts.replaces,
        opts.originals.as_deref(),
        &delivered,
    );
    report.delivered = Some(delivered);
    let used = SendUse {
        ebok_without_cover_source: cde_type == CdeType::Ebok
            && decision.asin == AsinChoice::Generated
            && deliver_opts.thumbnail.is_none(),
        xray: false,
        word_wise: false,
    };
    let (compat_warnings, firmware) = device_compat(conn, &used);
    for w in compat_warnings {
        if !report.warnings.contains(&w) {
            report.warnings.push(w);
        }
    }
    report.firmware = firmware;
    report
}

/// The build any Kindle can take: PDOC with its cover, no X-Ray or Word Wise, as a folder
/// export makes it. A queued book ships this when finishing it for the device fails
/// (device-aware build §4.2).
pub fn fallback_kfx(prepared: &Prepared) -> Result<Vec<u8>, String> {
    let dir = tempfile::tempdir().map_err(|e| format!("workdir: {e}"))?;
    let target = Target::Folder(dir.path().to_path_buf());
    let opts = RunOptions {
        kindle_converter: Default::default(),
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: CdeType::Pdoc,
        cde_override: Some(CdeType::Pdoc),
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        asin: None,
        pages: prepared.wishes.pages,
        target: target.clone(),
        previewer: None,
        keep_work_dir: false,
        xray: XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    };
    let r = finish(prepared, &mut Conn::new(&target), &opts, &mut |_| {});
    match (r.error, r.delivered) {
        (None, Some(kfx)) => std::fs::read(&kfx).map_err(|e| e.to_string()),
        (e, _) => Err(e.unwrap_or_else(|| "not built".into())),
    }
}

/// The compatibility rows (`compat::RULES`) a finished send to `conn`'s Kindle triggers, and the
/// Kindle's firmware: `system/version.txt` on mass storage, PTP DeviceInfo on the already-open
/// MTP session. A folder has no device and gets nothing.
pub fn device_compat(conn: &mut Conn<'_>, used: &SendUse) -> (Vec<String>, Option<String>) {
    let (model, transport, firmware) = match conn.target {
        Target::Folder(_) => return (Vec::new(), None),
        Target::MassStorage(d) => (
            d.model_hint.clone(),
            TransportKind::MassStorage,
            d.firmware.clone(),
        ),
        Target::Mtp(m) => {
            let model = m.product.clone().unwrap_or_else(|| "Kindle (MTP)".into());
            let firmware = match conn.mtp() {
                Some(Ok(dev)) => dev
                    .device_info()
                    .ok()
                    .map(|i| i.device_version.trim().to_owned())
                    .filter(|v| !v.is_empty()),
                _ => None,
            };
            (model, TransportKind::Mtp, firmware)
        }
    };
    let warnings =
        compat::send_warnings(compat::RULES, &model, transport, firmware.as_deref(), used);
    (warnings, firmware)
}

/// Puts a built sidecar on the delivery, or turns an X-Ray failure into a warning: the book
/// still ships (design §4.5: no X-Ray is an accepted outcome, a lost book is not).
pub fn attach_xray(
    report: &mut RunReport,
    deliver_opts: &mut DeliverOptions,
    built: Result<Option<crate::xray::XRayOutput>, String>,
) {
    match built {
        Ok(Some(x)) => {
            report.warnings.extend(x.warnings);
            report.xray = Some(x.summary);
            deliver_opts.sidecars.push((x.file_name, x.bytes));
        }
        Ok(None) => report
            .warnings
            .push("X-Ray: no recurring names found in this book; no sidecar written".into()),
        Err(e) => report.warnings.push(format!("X-Ray skipped: {e}")),
    }
}

fn keep_file(report: &mut RunReport, work: &Path, name: &str, bytes: &[u8]) {
    if let Err(e) = std::fs::write(work.join(name), bytes) {
        report.warnings.push(format!("could not keep {name}: {e}"));
    }
}

/// Puts a built Word Wise sidecar (and Deckle's dictionary, when the device needs it) on the
/// delivery, or turns a failure into a warning: the book still ships.
pub fn attach_word_wise(
    report: &mut RunReport,
    deliver_opts: &mut DeliverOptions,
    built: Result<Option<WordWiseOutput>, String>,
    level: u8,
) {
    match built {
        Ok(Some(w)) => {
            report.warnings.extend(w.warnings);
            if w.summary.dictionary == "deckle" {
                report.warnings.push(
                    "Word Wise uses Deckle's dictionary on this Kindle: set Word Wise → Language \
                     to 中文 (Chinese) once; the hints are in English"
                        .into(),
                );
            }
            report.word_wise = Some(w.summary);
            deliver_opts.sidecars.push((w.file_name, w.bytes));
            if let Some(f) = w.dictionary_file {
                deliver_opts.system_files.push(f);
            }
        }
        Ok(None) => report.warnings.push(format!(
            "Word Wise: no hint-worthy words at level {level}; no sidecar written"
        )),
        Err(e) => report.warnings.push(format!("Word Wise skipped: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use deckle_transport::ptp::{Container, ContainerKind, DeviceInfo, op, rsp};
    use deckle_transport::session::{Mtp, Transport, TransportError};
    use deckle_transport::usb::MtpInfo;

    use super::*;

    #[test]
    fn built_in_conversions_run_one_at_a_time() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static INSIDE: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        let threads: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    one_at_a_time(|| {
                        let now = INSIDE.fetch_add(1, Ordering::SeqCst) + 1;
                        MOST.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        INSIDE.fetch_sub(1, Ordering::SeqCst);
                    })
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(MOST.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_built_in_converter_waits_its_turn() {
        let epub =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kfxgen/sources/links.epub");
        let dir = tempfile::tempdir().unwrap();
        let before = TURNS_TAKEN.with(std::cell::Cell::get);
        let opts = deckle_kfxgen::convert::ConvertOptions::default();
        built_in(&epub, &dir.path().join("converted.kfx"), &opts).unwrap();
        assert_eq!(TURNS_TAKEN.with(std::cell::Cell::get), before + 1);
    }

    /// A book refused for SVG, or for a `data:` picture in an SVG, is not written as text, so a
    /// second conversion would only refuse it again: it takes one turn, and the first refusal is
    /// what comes back.
    #[test]
    fn a_book_refused_for_svg_is_not_converted_twice() {
        let shapes = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9"/></svg>"#;
        let data = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><image href="data:image/png;base64,AAAA"/></svg>"#;
        for (svg, refusal) in [
            (shapes, "SVG pictures cannot be converted"),
            (
                data,
                "pictures embedded as data: URIs in SVG or CSS cannot be converted",
            ),
        ] {
            refused_once(svg, refusal);
        }
    }

    /// Converts a one-chapter book holding `svg` under `auto` and `previewer` with no Previewer:
    /// refused with `refusal`, in one turn.
    fn refused_once(svg: &str, refusal: &str) {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("shapes.epub");
        let page = format!(
            r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body><h1>One</h1><p>Shapes.</p>{svg}</body></html>"#
        );
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, text) in [
            ("mimetype", "application/epub+zip"),
            (
                "META-INF/container.xml",
                r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:svg-test</dc:identifier><dc:title>Shapes</dc:title><dc:language>en</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/><item id="c0" href="c0.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c0"/></spine></package>"#,
            ),
            (
                "OEBPS/nav.xhtml",
                r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol><li><a href="c0.xhtml">One</a></li></ol></nav></body></html>"#,
            ),
            ("OEBPS/c0.xhtml", page.as_str()),
        ] {
            z.start_file(name, stored).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        std::fs::write(&epub, z.finish().unwrap().into_inner()).unwrap();
        let missing = Err(previewer::ConvertError::PreviewerMissing {
            download_url: previewer::PREVIEWER_DOWNLOAD_URL,
        });
        for setting in [KindleConverter::Auto, KindleConverter::Previewer] {
            let before = TURNS_TAKEN.with(std::cell::Cell::get);
            let mut warnings = Vec::new();
            let refused = convert(
                &epub,
                dir.path(),
                Route::Native,
                &missing,
                setting,
                false,
                &mut warnings,
            )
            .unwrap_err();
            assert!(refused.ends_with(refusal), "{refused}");
            assert_eq!(
                TURNS_TAKEN.with(std::cell::Cell::get),
                before + 1,
                "{setting:?}"
            );
        }
    }

    #[test]
    fn the_converters_notes_are_cut_at_twenty_with_an_exact_count() {
        let said = |n: usize| (0..n).map(|i| format!("  note {i}")).collect::<Vec<_>>();
        let twenty = converter_notes(&said(20));
        assert_eq!(twenty.len(), 20);
        assert_eq!(twenty[0], "convert: note 0");
        assert_eq!(twenty[19], "convert: note 19");
        let more = |n: usize| format!("convert: and {n} more notes from the built-in converter");
        let one_more = converter_notes(&said(21));
        assert_eq!(one_more.len(), 21);
        assert_eq!(one_more[19], "convert: note 19");
        assert_eq!(
            one_more[20],
            "convert: and 1 more note from the built-in converter"
        );
        let full = converter_notes(&said(1_000));
        assert_eq!(full.len(), 21);
        assert_eq!(full[20], more(980));
        // The converter's own last line counts what it didn't keep.
        let mut counted = said(deckle_limits::MAX_WARNINGS - 1);
        counted.push("  and 5 more warnings".into());
        assert_eq!(converter_notes(&counted)[20], more(999 - 20 + 5));
        assert!(converter_notes(&[]).is_empty());
    }

    #[test]
    fn each_refusal_names_its_reason_when_previewer_is_tried() {
        use deckle_kfxgen::Refusal;
        let cases = [
            (
                Refusal::Unsupported {
                    feature: "math".into(),
                    file: "c0.xhtml".into(),
                },
                "can't do math yet",
            ),
            (
                Refusal::TooLarge {
                    what: "c0.xhtml: too deep".into(),
                },
                "couldn't convert this book (c0.xhtml: too deep)",
            ),
            (
                Refusal::TimedOut,
                "couldn't convert this book (this book took longer than 300 seconds to convert)",
            ),
            (
                Refusal::NoContent,
                "couldn't convert this book (the book shows nothing)",
            ),
            (
                Refusal::Invalid("it broke".into()),
                "couldn't convert this book (it broke)",
            ),
        ];
        for (refusal, reason) in cases {
            assert_eq!(
                trying_previewer(&refusal),
                format!("convert: the built-in converter {reason}; trying Kindle Previewer")
            );
        }
    }

    #[test]
    fn previewer_could_convert_only_content_the_built_in_converter_cant_do_yet() {
        use deckle_kfxgen::Refusal;
        let error = |r: Refusal| format!("convert: {r}");
        for unsupported in [
            Refusal::Unsupported {
                feature: "math".into(),
                file: "OEBPS/c0.xhtml".into(),
            },
            Refusal::Unsupported {
                feature: "a vertical writing mode".into(),
                file: String::new(),
            },
        ] {
            assert!(previewer_could_convert(&error(unsupported)));
        }
        for other in [
            Refusal::NoContent,
            Refusal::TooLarge {
                what: "OEBPS/c0.xhtml: more than 200,000 elements".into(),
            },
            Refusal::TimedOut,
            Refusal::Invalid("couldn't write the KFX".into()),
            Refusal::Invalid("this book could not be converted by the built-in converter".into()),
        ] {
            assert!(!previewer_could_convert(&error(other)));
        }
        // Another stage's error, even in the same words.
        assert!(!previewer_could_convert(
            "previewer: math cannot be converted"
        ));
    }

    /// Answers GetDeviceInfo with a Scribe on firmware 5.18.1.0.1 and everything else with OK.
    struct Scribe(Vec<Vec<u8>>);

    impl Transport for Scribe {
        fn write(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
            let (c, _) = Container::decode(bytes).unwrap();
            let reply = |kind, code| Container {
                kind,
                code,
                tx_id: c.tx_id,
                params: Vec::new(),
            };
            if c.code == op::GET_DEVICE_INFO {
                let info = DeviceInfo {
                    manufacturer: "Amazon".into(),
                    model: "Kindle Scribe".into(),
                    device_version: "5.18.1.0.1".into(),
                    serial_number: "G0X1".into(),
                    operations: Vec::new(),
                };
                self.0
                    .push(reply(ContainerKind::Data, c.code).encode(&info.encode()));
            }
            self.0
                .push(reply(ContainerKind::Response, rsp::OK).encode(&[]));
            Ok(())
        }
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, TransportError> {
            if self.0.is_empty() {
                return Err(TransportError::Timeout);
            }
            let r = self.0.remove(0);
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
    }

    fn open_scribe(_: &MtpInfo) -> Result<Mtp, TransportError> {
        Ok(Mtp::new(Box::new(Scribe(Vec::new()))))
    }

    fn scribe() -> Target {
        Target::Mtp(MtpInfo {
            vendor_id: deckle_transport::usb::AMAZON_VENDOR_ID,
            product_id: 1,
            serial: Some("G0X1".into()),
            product: Some("Kindle Scribe".into()),
            bus: 1,
            address: 2,
        })
    }

    #[test]
    fn an_ebok_send_without_a_cover_source_to_an_mtp_kindle_is_warned_and_firmware_read() {
        let target = scribe();
        let mut conn = Conn::with_opener(&target, open_scribe);
        let used = SendUse {
            ebok_without_cover_source: true,
            xray: true,
            word_wise: true,
        };
        let (warnings, firmware) = device_compat(&mut conn, &used);
        assert_eq!(firmware.as_deref(), Some("5.18.1.0.1"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("no cover"), "{warnings:?}");
    }

    #[test]
    fn a_pdoc_send_to_an_mtp_kindle_gets_no_compat_warning() {
        let target = scribe();
        let mut conn = Conn::with_opener(&target, open_scribe);
        let (warnings, firmware) = device_compat(&mut conn, &SendUse::default());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(firmware.as_deref(), Some("5.18.1.0.1"));
    }

    #[test]
    fn mass_storage_uses_the_version_txt_firmware_and_a_folder_has_none() {
        let target = Target::MassStorage(crate::deliver::Device {
            root: "/Volumes/Kindle".into(),
            model_hint: "Kindle 5.16.2.1.1 (4184940002)".into(),
            thumbnails_writable: false,
            firmware: Some("5.16.2.1.1".into()),
            serial: None,
        });
        let used = SendUse {
            ebok_without_cover_source: true,
            ..Default::default()
        };
        let (warnings, firmware) = device_compat(&mut Conn::new(&target), &used);
        assert!(warnings.is_empty(), "no rows for mass storage yet");
        assert_eq!(firmware.as_deref(), Some("5.16.2.1.1"));
        let folder = Target::Folder("/tmp".into());
        assert_eq!(
            device_compat(&mut Conn::new(&folder), &used),
            (Vec::new(), None)
        );
    }
}
