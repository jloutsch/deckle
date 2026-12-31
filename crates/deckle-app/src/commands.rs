// SPDX-License-Identifier: GPL-3.0-or-later
//! The core commands behind the GUI. Pure logic lives in plain functions so it can be
//! unit-tested without a running app.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use deckle_core::cover_rule::{Decision, DeviceClass, MatchResult, Override, decide, manual_asin};
use deckle_core::deliver::{Target, detect_mass_storage};
use deckle_core::devices::{
    DeviceProfile, DeviceRegistry, TransportKind, seen_mass_storage, seen_mtp,
};
use deckle_core::inspect::inspect;
use deckle_core::pipeline::{KindleConverter, RunOptions, RunReport, XRayMode, run_with_progress};
use deckle_core::previewer;
use deckle_core::wordwise::{WordWiseOptions, WordWiseSummary};
use deckle_core::xray::{LlmConfig, XRaySummary};
use deckle_digest::secret::{self, Keyring, KeyringError};
use deckle_kfx::convert::CdeType;
use serde::{Deserialize, Serialize};

use crate::events::Events;

/// Everything the book list needs to render one row.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BookRow {
    pub id: String,
    pub path: String,
    pub title: String,
    pub authors: String,
    /// The same authors one by one, for the edit dialog (#24).
    #[serde(default)]
    pub author_list: Vec<String>,
    pub series: Option<String>,
    /// `data:image/...;base64,...` of the EPUB's cover, when it has one.
    pub cover: Option<String>,
    /// `full` | `cover` | `error` (design §5), or `ready`: a finished KFX sent as is.
    pub mode: String,
    pub reason: String,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    /// For a comic (CBZ, CBR, page folder): whether it reads right to left before any choice in
    /// settings, from what the library remembers or its `ComicInfo.xml`. None: not a comic.
    #[serde(default)]
    pub comic_rtl: Option<bool>,
    /// A comic or other fixed-layout book, which only Kindle Previewer converts.
    #[serde(default)]
    pub fixed_layout: bool,
}

/// A comic's reading order, as the owner sets it for one book (#280; fixed-layout spec §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingDirection {
    Ltr,
    Rtl,
}

impl From<ReadingDirection> for deckle_comic::Direction {
    fn from(d: ReadingDirection) -> Self {
        match d {
            ReadingDirection::Ltr => deckle_comic::Direction::LeftToRight,
            ReadingDirection::Rtl => deckle_comic::Direction::RightToLeft,
        }
    }
}

/// The reading order the owner set for the comic at `path`: its entry in settings, else what
/// the library remembers for the copy it keeps. None for anything but a comic, or a comic left
/// to its own `ComicInfo.xml`.
pub fn comic_direction(settings: &Settings, path: &Path) -> Option<deckle_comic::Direction> {
    if !deckle_comic::is_comic(path) {
        return None;
    }
    settings
        .book_directions
        .get(path.to_string_lossy().as_ref())
        .map(|&d| d.into())
        .or_else(|| deckle_library::kept_direction(path))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub book_presets: std::collections::BTreeMap<String, deckle_core::preset::Preset>,
    /// A comic's reading order, set per book by its path (#280); a comic not here reads as its
    /// `ComicInfo.xml` (or the library's remembered choice) says.
    pub book_directions: std::collections::BTreeMap<String, ReadingDirection>,
    pub previewer_path: Option<String>,
    /// What makes a Kindle book: `previewer` (Kindle Previewer when found, else the built-in
    /// converter), `native` or `auto`, as the command line's `--converter`. A word this Deckle
    /// doesn't know reads, and is saved, as `auto`: read it through
    /// [`Settings::kindle_converter`]. A new install has `auto`; a settings file without the
    /// key is from a release before the setting, when Kindle Previewer made the books, so it
    /// reads `previewer` and the one-time question asks the owner.
    #[serde(default = "converter_before_the_setting")]
    pub kindle_converter: String,
    /// `auto` (cover rule) | `pdoc` | `ebok`
    pub cde: String,
    pub pages_auto: bool,
    /// `off` | `anthropic` | `openai` (M3)
    pub llm_provider: String,
    pub llm_model: String,
    pub llm_endpoint: String,
    /// Optional; empty falls back to ANTHROPIC_API_KEY / OPENAI_API_KEY in the environment.
    pub llm_api_key: String,
    /// The key the cookbook's illustrations send to their image endpoint (cookbook §7.2); empty
    /// uses OPENAI_API_KEY. Never used by X-Ray.
    pub illustrations_api_key: String,
    pub xray: bool,
    /// Word Wise sidecar on EBOK books (M4); the first use downloads Deckle's database.
    pub word_wise: bool,
    /// 1 (rarest words only) … 5 (every hint; the Kindle's slider filters further).
    pub word_wise_level: u8,
    pub wikipedia: bool,
    /// An AI-written recap at the end of each chapter (issue #29); needs the LLM settings.
    pub chapter_recaps: bool,
    /// A summary page after the last chapter, made from the recaps (issue #29); needs the LLM.
    pub book_summary: bool,
    /// A Previously page in a later book of a series, from the earlier books' recaps (issue #29).
    pub series_recap: bool,
    pub amazon_match: bool,
    /// A typographic cover for a book that has none (issue #27).
    pub generated_cover: bool,
    /// Fill empty title, author, series, description and subjects from Open Library (network).
    pub metadata_fill: bool,
    /// Curly quotes, dashes, ellipses and empty-paragraph cleanup (issue #30).
    pub typography: bool,
    /// Footnotes and endnotes to Kindle pop-up notes (issue #31).
    pub popup_notes: bool,
    /// The welcome has been seen (or skipped) once; Settings → About shows it again.
    pub welcome_seen: bool,
    /// Whether the one-time question about the built-in converter has been answered. A new
    /// install has nothing to answer; a settings file from before the question reads `false`.
    #[serde(default)]
    pub converter_offer_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            book_presets: Default::default(),
            book_directions: Default::default(),
            previewer_path: None,
            kindle_converter: DEFAULT_CONVERTER.into(),
            cde: "auto".into(),
            pages_auto: true,
            llm_provider: "off".into(),
            llm_model: String::new(),
            llm_endpoint: String::new(),
            llm_api_key: String::new(),
            illustrations_api_key: String::new(),
            xray: true,
            word_wise: true,
            word_wise_level: 5,
            wikipedia: false,
            chapter_recaps: false,
            book_summary: false,
            series_recap: false,
            amazon_match: false,
            generated_cover: true,
            metadata_fill: false,
            typography: false,
            popup_notes: false,
            welcome_seen: false,
            converter_offer_seen: true,
        }
    }
}

const DEFAULT_CONVERTER: &str = "auto";

/// The converter of a settings file from before `kindle_converter` existed: Kindle Previewer.
fn converter_before_the_setting() -> String {
    "previewer".into()
}

/// The converter a settings word names, in the words `KindleConverter` reads and writes.
fn converter_named(word: &str) -> Option<KindleConverter> {
    serde_json::from_value(serde_json::Value::String(word.to_owned())).ok()
}

impl Settings {
    /// The Kindle converter setting; a word this Deckle doesn't know is the default.
    pub fn kindle_converter(&self) -> KindleConverter {
        converter_named(&self.kindle_converter).unwrap_or_default()
    }

    /// An unknown converter word becomes the default, so it is shown and saved as what it does.
    fn known_converter(mut self) -> Self {
        if converter_named(&self.kindle_converter).is_none() {
            self.kindle_converter = DEFAULT_CONVERTER.into();
        }
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RunTarget {
    Device {
        root: String,
    },
    Mtp {
        bus: u8,
        address: u8,
    },
    Folder {
        path: String,
    },
    /// The reMarkable's outbox, pushed when the tablet answers (fixed-layout spec §12.4).
    Remarkable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunRequest {
    pub id: String,
    pub path: String,
    /// Per-book override of the settings' cde (`pdoc` | `ebok`).
    pub cde: Option<String>,
    /// The book's Amazon ASIN, typed by the owner (design §3).
    #[serde(default)]
    pub asin: Option<String>,
    /// The Kindle's copy this send upgrades (Books and Kindle design §6): replaced and kept.
    #[serde(default)]
    pub upgrade_of: Option<UpgradeOf>,
    /// The cover picked for it (Books and Kindle design §8); none: the book's own.
    #[serde(default)]
    pub cover: Option<CoverChoice>,
    /// Its title, authors and series changed for this send: written into a copy of the book
    /// (the original is never changed), so the Kindle's copy and the library's carry them.
    #[serde(default)]
    pub details: Option<BookEdit>,
}

/// A book's title, authors and series as the owner changed them (details editing).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookEdit {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<deckle_library::SeriesRef>,
    /// The dialog didn't know the book's series and it wasn't typed: the book keeps its own,
    /// whatever `series` says (#24).
    pub keep_series: bool,
}

impl BookEdit {
    /// [`Self::details`] for the EPUB at `epub`, whose own series stays when `keep_series`.
    pub fn details_for(&self, epub: &Path) -> Result<deckle_library::details::Details, String> {
        let mut d = self.details();
        if self.keep_series {
            d.series = deckle_library::details::read_book(epub)?.series;
        }
        Ok(d)
    }

    /// As library details: only these three change, everything else stays the book's own.
    pub fn details(&self) -> deckle_library::details::Details {
        deckle_library::details::Details {
            title: self.title.trim().to_owned(),
            authors: self
                .authors
                .iter()
                .map(|a| a.trim().to_owned())
                .filter(|a| !a.is_empty())
                .collect(),
            series: self.series.clone().filter(|s| !s.name.trim().is_empty()),
            ..Default::default()
        }
    }
}

/// `source` (an EPUB, or anything Deckle imports into one) as an EPUB with `edit` written in,
/// in a folder of its own that lives as long as the returned guard.
pub fn edited_source(
    source: &Path,
    edit: &BookEdit,
) -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let stem = source
        .file_stem()
        .map_or_else(|| "book".into(), |n| n.to_string_lossy().into_owned());
    let epub = match deckle_core::import::import(source, dir.path(), &format!("{stem}.epub")) {
        Some(Ok(imported)) => imported.epub,
        Some(Err(e)) => return Err(e),
        None => source.to_path_buf(),
    };
    let out = dir.path().join("edited");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let edited = deckle_library::details::edited_copy(&epub, &edit.details_for(&epub)?, &out)?;
    Ok((dir, edited))
}

/// A cover picked on the Books tab.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CoverChoice {
    Own,
    Generated,
    Image { path: String },
}

impl CoverChoice {
    pub fn pick(&self) -> deckle_core::pipeline::CoverPick {
        use deckle_core::pipeline::CoverPick;
        match self {
            CoverChoice::Own => CoverPick::Auto,
            CoverChoice::Generated => CoverPick::Generated(None),
            CoverChoice::Image { path } => CoverPick::Image(PathBuf::from(path)),
        }
    }
}

/// A book on a Kindle that a send replaces with Deckle's build of its original.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpgradeOf {
    /// The Kindle's profile key; the send replaces nothing on another Kindle.
    pub device: String,
    /// Under `documents/`.
    pub file: String,
    pub title: String,
    #[serde(default)]
    pub origin: Option<deckle_library::sources::Origin>,
}

/// Emitted as `book-progress` once per stage and once at the end of each book.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub id: String,
    /// `running` | `done` | `failed`
    pub status: String,
    pub stage: Option<String>,
    pub delivered: Option<String>,
    pub pages: Option<u32>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    /// What shipped and why (design §4 step 7), on the final event.
    #[serde(default)]
    pub cde: Option<String>,
    #[serde(default)]
    pub asin: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub matched: Option<String>,
    #[serde(default)]
    pub xray: Option<XRaySummary>,
    /// Older copies of the book removed from the Kindle (Kindle-updates design §4).
    #[serde(default)]
    pub replaced: Vec<String>,
    #[serde(default)]
    pub word_wise: Option<WordWiseSummary>,
}

/// One override chain for both the badge planner and the run: book, then device, then the
/// global setting unless it is `auto`.
pub fn effective_override<'a>(
    book: Option<&'a str>,
    device: Option<&'a str>,
    settings: &'a Settings,
) -> Option<&'a str> {
    book.or(device).or(if settings.cde == "auto" {
        None
    } else {
        Some(settings.cde.as_str())
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct PreviewerStatus {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub download_url: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeviceRow {
    /// Profile key (`ms:…` / `mtp:…`), also the value the GUI selects by.
    pub key: String,
    pub kind: TransportKind,
    pub root: Option<String>,
    pub bus: u8,
    pub address: u8,
    pub model_hint: String,
    pub thumbnails_writable: bool,
    pub cde_override: Option<String>,
    pub verified_real_asin: bool,
    /// Last known firmware (MTP: recorded by the first send).
    pub firmware: Option<String>,
    /// Known issues for this model, transport and firmware (`compat::RULES`).
    pub compat: Vec<String>,
    /// The id the Daily and the outbox know this Kindle by (`sync::device_id`).
    pub sync_id: String,
    /// The name the owner gave it (`[sync.devices."<id>"] name`), if any.
    pub name: Option<String>,
    /// How the paper goes to it: the Kindle book, or a PDF its pen writes on
    /// (`[sync.devices."<id>"] paper`).
    pub paper: deckle_digest::config::PaperFormat,
}

fn compat_messages(p: &DeviceProfile) -> Vec<String> {
    deckle_core::compat::check_profile(p)
        .into_iter()
        .map(|w| w.message)
        .collect()
}

/// All connected Kindles, recorded in the device registry.
pub fn device_rows(registry_file: &Path) -> Vec<DeviceRow> {
    // A damaged devices.json lists the Kindles without the owner's choices, said; its save is
    // refused, so nothing is written over it.
    let mut reg = DeviceRegistry::load(registry_file).unwrap_or_else(|e| {
        eprintln!("devices: {e}");
        DeviceRegistry::default()
    });
    let names = deckle_digest::Config::load(&deckle_digest::config::default_path())
        .map(|c| c.sync)
        .unwrap_or_default();
    let mut rows = Vec::new();
    for d in detect_mass_storage() {
        let p = reg.remember(&seen_mass_storage(&d));
        let compat = compat_messages(&p);
        let sync_id = deckle_core::sync::device_id(&Target::MassStorage(d.clone()));
        rows.push(DeviceRow {
            name: names.device_name(&sync_id),
            paper: names.for_device(&sync_id).paper,
            sync_id,
            compat,
            firmware: p.firmware,
            key: p.key,
            kind: TransportKind::MassStorage,
            root: Some(d.root.to_string_lossy().into_owned()),
            bus: 0,
            address: 0,
            model_hint: p.model_hint,
            thumbnails_writable: p.thumbnails_writable,
            cde_override: p.cde_override,
            verified_real_asin: p.verified_real_asin,
        });
    }
    for m in deckle_transport::usb::detect() {
        let p = reg.remember(&seen_mtp(&m));
        let compat = compat_messages(&p);
        let sync_id = deckle_core::sync::device_id(&Target::Mtp(m.clone()));
        rows.push(DeviceRow {
            name: names.device_name(&sync_id),
            paper: names.for_device(&sync_id).paper,
            sync_id,
            compat,
            firmware: p.firmware,
            key: p.key,
            kind: TransportKind::Mtp,
            root: None,
            bus: m.bus,
            address: m.address,
            model_hint: p.model_hint,
            thumbnails_writable: false,
            cde_override: p.cde_override,
            verified_real_asin: p.verified_real_asin,
        });
    }
    let _ = reg.save(registry_file);
    rows
}

/// What the cover rule will do for a book on a target (for the row badge).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanRow {
    pub id: String,
    pub cde: String,
    pub write_thumbnail: bool,
    pub reason: String,
}

/// `ids`: (book id, per-book cde override, typed ASIN).
pub fn plan_rows(
    ids: &[(String, Option<String>, Option<String>)],
    class: &DeviceClass,
    device_override: Option<&str>,
    verified: bool,
    settings: &Settings,
) -> Vec<PlanRow> {
    ids.iter()
        .map(|(id, book_override, asin)| {
            let user = match effective_override(book_override.as_deref(), device_override, settings)
            {
                Some("ebok") => Override::PreferFeatures,
                Some("pdoc") => Override::PreferCover,
                _ => Override::None,
            };
            // Open Library matching happens at run time; the badge assumes no match yet, but a
            // typed ASIN is known now.
            let matched = match asin.as_deref().map(manual_asin) {
                Some(Ok(asin)) => MatchResult::Candidate { asin, verified },
                _ => MatchResult::None,
            };
            let d: Decision = decide(class, &matched, user);
            PlanRow {
                id: id.clone(),
                cde: d.cde.as_str().to_lowercase(),
                write_thumbnail: d.write_thumbnail,
                reason: d.reason,
            }
        })
        .collect()
}

pub use crate::state::AppState;

/// `deckle-desktop [--export-to DIR] [BOOK...]`: books to open and an optional auto-export dir.
pub fn parse_cli_args(args: &[String]) -> (Vec<String>, Option<String>) {
    let mut books = Vec::new();
    let mut target = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--export-to" && i + 1 < args.len() {
            target = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        if args[i] == "--send" {
            // "device:" = the first connected Kindle, resolved by the GUI once devices are listed
            target = Some("device:".into());
            i += 1;
            continue;
        }
        if !args[i].starts_with('-') {
            books.push(args[i].clone());
        }
        i += 1;
    }
    (books, target)
}

fn has_extension(p: &Path, ext: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// A finished Kindle book: sent as is, never converted again.
pub fn is_kfx(p: &Path) -> bool {
    has_extension(p, "kfx")
}

/// A Word, OpenDocument or RTF file, a DRM-free Kindle book, text, FB2, PDF, Markdown file or
/// comic: imported to an EPUB first, as `deckle run` does.
fn is_imported(p: &Path) -> bool {
    deckle_comic::is_comic(p)
        || deckle_docx::is_word(p)
        || deckle_txt::is_text(p)
        || deckle_fb2::is_fb2(p)
        || deckle_odt::is_odt(p)
        || deckle_rtf::is_rtf(p)
        || deckle_mobi::is_mobi_file(p)
        || deckle_pdf::is_pdf(p)
        || deckle_markdown::is_markdown(p)
}

/// What a folder walk takes: EPUB, KFX, Word, OpenDocument and RTF files, Kindle books, FB2,
/// PDFs and comics (CBZ, CBR). A `.txt` in a folder is far
/// more often a note or a README than a book, so text files are taken only when named directly.
fn is_book(p: &Path) -> bool {
    has_extension(p, "epub")
        || is_kfx(p)
        || deckle_docx::is_word(p)
        || deckle_fb2::is_fb2(p)
        || deckle_odt::is_odt(p)
        || deckle_rtf::is_rtf(p)
        || deckle_mobi::is_mobi_file(p)
        || deckle_pdf::is_pdf(p)
        || deckle_comic::is_comic_archive(p)
}

/// Files and folders for the send queue. A folder with top-level Markdown is one notes book, and
/// a folder of page images one comic (fixed-layout spec §3); other folders are walked for books.
/// Text and Markdown files are also accepted directly.
pub fn expand_book_paths(paths: &[String]) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            if e.is_dir() {
                walk(&e, out);
            } else if is_book(&e) {
                out.push(e);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        let p = PathBuf::from(p);
        if deckle_markdown::is_markdown(&p) || deckle_comic::is_image_folder(&p) {
            out.push(p);
        } else if p.is_dir() {
            walk(&p, &mut out);
        } else if is_book(&p) || deckle_txt::is_text(&p) {
            out.push(p);
        }
    }
    out
}

fn cover_data_url(epub: &Path, href: &str) -> Option<String> {
    let mut reader = deckle_core::epub::EpubReader::open(epub).ok()?;
    let name = reader.resolve(href);
    let bytes = reader.read_bytes(&name).ok()?;
    let mime = match name
        .rsplit('.')
        .next()
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// The mode badge for a book today: everything ships as a cover-first PDOC until the M3 features
/// exist (design §5 keeps covers non-negotiable).
/// A comic or picture book keeps its pages as they are (fixed-layout spec §5).
const FIXED_LAYOUT_REASON: &str = "Fixed layout: the pages go as they are, as an AZW3 on a Kindle. No X-Ray, Word Wise or page numbers.";
const COVER_MODE_REASON: &str = "Enhanced Typesetting, cover and page numbers. X-Ray and Word Wise need the book to ship as EBOK.";

pub fn book_row(path: &Path) -> BookRow {
    if is_kfx(path) {
        return kfx_row(path);
    }
    let id = format!("{:x}", md5ish(path.to_string_lossy().as_bytes()));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    // A Word document or text file shows the metadata of the EPUB it imports as; the pipeline
    // imports it again when it runs. Its cover is the generated one, made at run time.
    // A scanned PDF's pages are rendered only then.
    let inspected = if is_imported(path) {
        deckle_library::row_info(path)
    } else {
        inspect(path).map_err(|e| e.to_string())
    };
    match inspected {
        Ok(info) => {
            let author_list: Vec<String> = info.creators.iter().map(|c| c.name.clone()).collect();
            let authors = author_list.join(", ");
            let series = info.series.as_ref().map(|s| match s.index {
                Some(i) if i.fract() == 0.0 => format!("{} #{}", s.name, i as i64),
                Some(i) => format!("{} #{i}", s.name),
                None => s.name.clone(),
            });
            let cover = info
                .cover_href
                .as_deref()
                .filter(|_| !is_imported(path))
                .and_then(|h| cover_data_url(path, h));
            BookRow {
                id,
                path: path.to_string_lossy().into_owned(),
                title: info.title,
                authors,
                author_list,
                series,
                cover,
                mode: "cover".into(),
                reason: if info.fixed_layout {
                    FIXED_LAYOUT_REASON.into()
                } else {
                    COVER_MODE_REASON.into()
                },
                warnings: info.warnings,
                error: None,
                comic_rtl: deckle_comic::is_comic(path).then(|| {
                    deckle_library::kept_direction(path).map_or(info.right_to_left, |d| {
                        d == deckle_comic::Direction::RightToLeft
                    })
                }),
                fixed_layout: info.fixed_layout,
            }
        }
        Err(e) => BookRow {
            id,
            path: path.to_string_lossy().into_owned(),
            title: stem,
            authors: String::new(),
            author_list: Vec::new(),
            series: None,
            cover: None,
            mode: "error".into(),
            reason: e.to_string(),
            warnings: Vec::new(),
            error: Some(e.to_string()),
            comic_rtl: None,
            fixed_layout: false,
        },
    }
}

/// Web articles (addresses, `.webloc`/`.url` link files, saved pages) built into EPUBs in
/// `dir`, one row each (web-article design §3). A failed import is an error row saying why.
pub fn article_rows(targets: &[String], net: &dyn deckle_digest::Net, dir: &Path) -> Vec<BookRow> {
    targets
        .iter()
        .map(|t| match deckle_cli::import_article(t, net, dir) {
            Ok(book) => book_row(&book.path),
            Err(e) => {
                let title = Path::new(t)
                    .file_stem()
                    .filter(|_| !t.starts_with("http"))
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| t.clone());
                BookRow {
                    id: format!("{:x}", md5ish(t.as_bytes())),
                    path: t.clone(),
                    title,
                    authors: String::new(),
                    author_list: Vec::new(),
                    series: None,
                    cover: None,
                    mode: "error".into(),
                    reason: e.clone(),
                    warnings: Vec::new(),
                    error: Some(e),
                    comic_rtl: None,
                    fixed_layout: false,
                }
            }
        })
        .collect()
}

/// A finished KFX: listed from its own metadata and cover, sent unchanged under its file name.
pub fn kfx_row(path: &Path) -> BookRow {
    let id = format!("{:x}", md5ish(path.to_string_lossy().as_bytes()));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let read = std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|b| deckle_core::inspect::inspect_kfx(&b));
    match read {
        Ok(k) => {
            let cde = k.cde_type.clone().unwrap_or_else(|| "KFX".into());
            BookRow {
                id,
                path: path.to_string_lossy().into_owned(),
                title: if k.info.title.is_empty() {
                    stem
                } else {
                    k.info.title.clone()
                },
                authors: k
                    .info
                    .creators
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                author_list: k.info.creators.iter().map(|c| c.name.clone()).collect(),
                series: None,
                cover: k.cover.as_ref().map(|jpeg| {
                    format!(
                        "data:image/jpeg;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(jpeg)
                    )
                }),
                mode: "ready".into(),
                reason: format!(
                    "Already a Kindle book ({cde}): sent as is, without conversion. Its mode, X-Ray and Word Wise are what it was built with."
                ),
                warnings: Vec::new(),
                error: None,
                comic_rtl: None,
                fixed_layout: false,
            }
        }
        Err(e) => BookRow {
            id,
            path: path.to_string_lossy().into_owned(),
            title: stem,
            authors: String::new(),
            author_list: Vec::new(),
            series: None,
            cover: None,
            mode: "error".into(),
            reason: format!("not a readable KFX: {e}"),
            warnings: Vec::new(),
            error: Some(format!("not a readable KFX: {e}")),
            comic_rtl: None,
            fixed_layout: false,
        },
    }
}

/// Sends a finished KFX unchanged under its own file name; the final progress event.
fn send_kfx(b: &RunRequest, target: &Target) -> ProgressEvent {
    let path = Path::new(&b.path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "book.kfx".into());
    let result = std::fs::read(path)
        .map_err(|e| format!("reading {}: {e}", path.display()))
        .and_then(|bytes| {
            let cde = deckle_core::inspect::inspect_kfx(&bytes)
                .ok()
                .and_then(|k| k.cde_type);
            deckle_core::deliver::deliver_named_on(
                &bytes,
                &name,
                &mut deckle_core::deliver::Conn::new(target),
                &Default::default(),
            )
            .map(|d| (d, cde))
            .map_err(|e| format!("deliver: {e}"))
        });
    let (status, delivered, cde, error) = match result {
        Ok((d, cde)) => ("done", Some(d.to_string_lossy().into_owned()), cde, None),
        Err(e) => ("failed", None, None, Some(e)),
    };
    ProgressEvent {
        id: b.id.clone(),
        status: status.into(),
        stage: None,
        delivered,
        pages: None,
        warnings: Vec::new(),
        error,
        cde,
        asin: None,
        reason: Some("Sent as is (already a Kindle book).".into()),
        matched: None,
        xray: None,
        word_wise: None,
        replaced: Vec::new(),
    }
}

/// Small stable hash for row ids (not security relevant).
fn md5ish(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The settings; the defaults when there is no file yet. A file that is there but does not parse
/// or cannot be read is an error naming it (#26): it holds the API keys and the per-book presets.
pub fn load_settings_from(file: &Path) -> Result<Settings, String> {
    Ok(deckle_core::state_file::read_secret::<Settings>(file)?
        .unwrap_or_default()
        .known_converter())
}

/// Saves the settings, private to the owner (0600). Refused while the file on disk is damaged or
/// unreadable, so nothing is written over it.
pub fn save_settings_to(file: &Path, s: &Settings) -> Result<(), String> {
    load_settings_from(file)?;
    let bytes =
        serde_json::to_vec_pretty(&s.clone().known_converter()).map_err(|e| e.to_string())?;
    deckle_core::state_file::save(file, &bytes, true).map_err(|e| e.to_string())
}

/// Changes the illustrations key and nothing else in the settings file. A file that is there but
/// can't be read is left alone (the error says so) rather than rewritten from defaults.
pub fn set_illustrations_key_at(file: &Path, key: &str) -> Result<(), String> {
    let mut s = load_settings_from(file).map_err(|e| format!("The key was not saved. {e}"))?;
    s.illustrations_api_key = key.trim().to_owned();
    save_settings_to(file, &s)
}

/// The settings with the API keys from `keys` (#28). A key an older version left in the file
/// moves into the keychain and out of the file; with no keychain (Docker) the file keeps it.
/// A file that is there but doesn't read is an error, as in [`load_settings_from`].
pub fn load_settings_with(file: &Path, keys: &dyn Keyring) -> Result<Settings, String> {
    let mut s = load_settings_from(file)?;
    let mut moved = false;
    for (field, account) in [
        (&mut s.llm_api_key, secret::LLM_KEY),
        (&mut s.illustrations_api_key, secret::ILLUSTRATIONS_KEY),
    ] {
        if !field.is_empty() {
            moved |= keys.set(secret::API_SERVICE, account, field).is_ok();
        } else if let Ok(Some(k)) = keys.get(secret::API_SERVICE, account) {
            *field = k.to_string();
        }
    }
    if moved {
        let _ = save_settings_with(file, &s, keys);
    }
    Ok(s)
}

/// Saves `s`, its API keys in `keys` (an empty one removes the entry) and blank in the file;
/// with no keychain (Docker) they are written to the file, as before (#28). Refused, keychain
/// untouched, while the file on disk is damaged.
pub fn save_settings_with(file: &Path, s: &Settings, keys: &dyn Keyring) -> Result<(), String> {
    load_settings_from(file)?;
    let mut on_disk = s.clone();
    for (field, account) in [
        (&mut on_disk.llm_api_key, secret::LLM_KEY),
        (
            &mut on_disk.illustrations_api_key,
            secret::ILLUSTRATIONS_KEY,
        ),
    ] {
        let stored = if field.trim().is_empty() {
            keys.delete(secret::API_SERVICE, account).map(|_| ())
        } else {
            keys.set(secret::API_SERVICE, account, field.trim())
        };
        match stored {
            Ok(()) => field.clear(),
            Err(KeyringError::Unavailable(_)) => {}
            Err(KeyringError::Failed(e)) => {
                return Err(format!("The keychain didn't take the API key: {e}"));
            }
        }
    }
    save_settings_to(file, &on_disk)
}

/// Chapter recaps, the book summary and the series recap as a run asks for them; `None` when
/// all are off.
pub fn extras(settings: &Settings) -> Option<deckle_core::recaps::Extras> {
    (settings.chapter_recaps || settings.book_summary || settings.series_recap).then(|| {
        deckle_core::recaps::Extras {
            cache_dir: deckle_core::wordwise::default_cache_dir(),
            chapters: settings.chapter_recaps,
            summary: settings.book_summary,
            series: settings.series_recap,
        }
    })
}

/// The LLM settings as a pipeline config; `off` (or anything unknown) disables it.
pub fn llm_config(settings: &Settings) -> Option<LlmConfig> {
    use deckle_xray::llm::Provider;
    let provider = match settings.llm_provider.as_str() {
        "anthropic" => Provider::Anthropic,
        "openai" => Provider::OpenAi,
        "ollama" => Provider::Ollama,
        _ => return None,
    };
    Some(LlmConfig {
        provider,
        model: settings.llm_model.trim().to_owned(),
        endpoint: settings.llm_endpoint.trim().to_owned(),
        api_key: settings.llm_api_key.trim().to_owned(),
    })
}

fn cde_from(s: &str) -> CdeType {
    if s.eq_ignore_ascii_case("ebok") {
        CdeType::Ebok
    } else {
        CdeType::Pdoc
    }
}

/// Runs the books one after another, reporting through `emit`.
#[cfg(all(test, unix))]
pub fn run_books_inner(
    books: &[RunRequest],
    target: &RunTarget,
    settings: &Settings,
    emit: &mut dyn FnMut(ProgressEvent),
) {
    run_books_with(books, target, settings, None, false, emit);
}

/// `device_override` / `verified` come from the target's device profile. Returns the firmware
/// a send read off the Kindle, for its profile.
/// The connected Kindle (or folder) a GUI target names.
pub fn resolve_run_target(target: &RunTarget) -> Result<Target, String> {
    match target {
        RunTarget::Folder { path } => Ok(Target::Folder(PathBuf::from(path))),
        RunTarget::Mtp { bus, address } => deckle_transport::usb::detect()
            .into_iter()
            .find(|m| m.bus == *bus && m.address == *address)
            .map(Target::Mtp)
            .ok_or_else(|| "the MTP Kindle is no longer connected".into()),
        RunTarget::Device { root } => detect_mass_storage()
            .into_iter()
            .find(|d| d.root.to_string_lossy() == *root)
            .map(Target::MassStorage)
            .ok_or_else(|| format!("Kindle at {root} is no longer connected")),
        RunTarget::Remarkable => Err("a reMarkable has its own send".into()),
    }
}

/// Send to reMarkable (fixed-layout spec §12.4): each book made as the tablet takes it
/// (`remarkable::book`: a comic as an image PDF for `[remarkable] screen`, else an EPUB), into
/// the outbox at `queue`, then one push to the tablet at `address` (or the USB link) when it
/// answers. One final event per book, after the push: delivered, or waiting in the outbox.
pub fn send_books_to_remarkable(
    books: &[RunRequest],
    settings: &Settings,
    rm: &deckle_digest::config::RemarkableConfig,
    queue: &deckle_core::queue::Queue,
    address: Option<&str>,
    emit: &mut dyn FnMut(ProgressEvent),
) {
    let (w, h) = rm.screen.pixels();
    let screen = deckle_comic::pages::Screen {
        width: w,
        height: h,
        color: rm.photos() == deckle_digest::config::Photos::Color,
    };
    let page = rm.screen.page();
    let llm = llm_config(settings);
    let opts = deckle_core::reader::BookOptions {
        whos_who: settings.xray.then(|| deckle_core::xray::XRayOptions {
            llm: llm.clone(),
            wikipedia: settings.wikipedia,
        }),
        recaps: extras(settings).zip(llm).map(|(e, llm)| e.options(llm)),
    };
    let work = match tempfile::tempdir() {
        Ok(w) => w,
        Err(e) => {
            for b in books {
                emit(failed(&b.id, e.to_string()));
            }
            return;
        }
    };
    // Each book's queued name, or why it wasn't.
    let mut queued: Vec<(String, Result<String, String>)> = Vec::with_capacity(books.len());
    for (i, b) in books.iter().enumerate() {
        emit(ProgressEvent {
            id: b.id.clone(),
            status: "running".into(),
            stage: Some("deliver".into()),
            delivered: None,
            pages: None,
            warnings: Vec::new(),
            error: None,
            cde: None,
            asin: None,
            reason: None,
            matched: None,
            xray: None,
            word_wise: None,
            replaced: Vec::new(),
        });
        let source = Path::new(&b.path);
        let made = (|| {
            // A comic in the order the owner set, as a Kindle send does (#280).
            let comic = comic_direction(settings, source)
                .map(|d| with_direction(source, d))
                .transpose()?;
            let run_path = comic.as_ref().map_or(source, |(_, epub)| epub.as_path());
            let book = deckle_core::remarkable::book(run_path, &opts, screen, page)?;
            let stem = source
                .file_stem()
                .map(|s| deckle_core::deliver::sanitize(&s.to_string_lossy()))
                .unwrap_or_else(|| "book".into());
            let name = format!("{stem}{}", book.ext);
            let file = work.path().join(format!("{i}{}", book.ext));
            std::fs::write(&file, &book.bytes).map_err(|e| e.to_string())?;
            queue
                .add(&file, &name, None)
                .map_err(|e| format!("outbox: {e}"))?;
            Ok::<_, String>(name)
        })();
        queued.push((b.id.clone(), made));
    }
    let push = queued
        .iter()
        .any(|(_, r)| r.is_ok())
        .then(|| deckle_core::remarkable::detect_with(address))
        .flatten()
        .map(|r| deckle_core::sync::run_remarkable(queue, &r));
    for (id, made) in queued {
        let name = match made {
            Ok(name) => name,
            Err(e) => {
                emit(failed(&id, e));
                continue;
            }
        };
        let went = push
            .as_ref()
            .is_some_and(|p| p.uploaded.contains(&name) || p.already.contains(&name));
        let error = push
            .as_ref()
            .and_then(|p| {
                p.errors
                    .iter()
                    .find(|e| e.starts_with(&format!("{name}: ")))
            })
            .cloned();
        let delivered = if went {
            format!("reMarkable: {name}")
        } else {
            format!("{name}, waiting in the reMarkable's outbox")
        };
        emit(ProgressEvent {
            id,
            status: "done".into(),
            stage: None,
            delivered: Some(delivered),
            pages: None,
            warnings: error.into_iter().collect(),
            error: None,
            cde: None,
            asin: None,
            reason: None,
            matched: None,
            xray: None,
            word_wise: None,
            replaced: Vec::new(),
        });
    }
}

/// The comic at `source` made into its EPUB, read in `direction`, in a folder that goes when the
/// first item is dropped. Named as the library names a page folder's EPUB.
fn with_direction(
    source: &Path,
    direction: deckle_comic::Direction,
) -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let name = if deckle_comic::is_image_folder(source) {
        source.file_name()
    } else {
        source.file_stem()
    }
    .map_or_else(|| "comic".into(), |n| n.to_string_lossy().into_owned());
    let epub = dir.path().join(format!("{name}.epub"));
    deckle_comic::convert_with(source, &epub, Some(direction)).map_err(|e| e.to_string())?;
    Ok((dir, epub))
}

/// A book's final event when it failed before its run started.
fn failed(id: &str, error: String) -> ProgressEvent {
    ProgressEvent {
        id: id.to_owned(),
        status: "failed".into(),
        stage: None,
        delivered: None,
        pages: None,
        warnings: Vec::new(),
        cde: None,
        asin: None,
        reason: None,
        matched: None,
        xray: None,
        word_wise: None,
        replaced: Vec::new(),
        error: Some(error),
    }
}

pub fn run_books_with(
    books: &[RunRequest],
    target: &RunTarget,
    settings: &Settings,
    device_override: Option<&str>,
    verified: bool,
    emit: &mut dyn FnMut(ProgressEvent),
) -> Option<String> {
    if let RunTarget::Remarkable = target {
        let rm = deckle_digest::Config::load(&deckle_digest::config::default_path())
            .unwrap_or_default()
            .remarkable;
        let queue = deckle_core::queue::Queue::new(deckle_core::queue::Queue::remarkable_dir());
        send_books_to_remarkable(books, settings, &rm, &queue, rm.address(), emit);
        return None;
    }
    let target = match resolve_run_target(target) {
        Ok(t) => t,
        Err(e) => {
            for b in books {
                emit(ProgressEvent {
                    id: b.id.clone(),
                    status: "failed".into(),
                    stage: None,
                    delivered: None,
                    pages: None,
                    warnings: Vec::new(),
                    cde: None,
                    asin: None,
                    reason: None,
                    matched: None,
                    xray: None,
                    word_wise: None,
                    replaced: Vec::new(),
                    error: Some(e.clone()),
                });
            }
            return None;
        }
    };
    let mut firmware = None;
    let library = deckle_library::config::default_path();
    let device = deckle_library::device_ref(&target).key;
    if books.iter().any(|b| b.upgrade_of.is_some()) {
        crate::kindle::highlights_first(&target, &library);
    }
    for b in books {
        if is_kfx(Path::new(&b.path)) {
            emit(ProgressEvent {
                id: b.id.clone(),
                status: "running".into(),
                stage: Some("deliver".into()),
                delivered: None,
                pages: None,
                warnings: Vec::new(),
                error: None,
                cde: None,
                asin: None,
                reason: None,
                matched: None,
                xray: None,
                word_wise: None,
                replaced: Vec::new(),
            });
            emit(send_kfx(b, &target));
            continue;
        }
        let override_str = effective_override(b.cde.as_deref(), device_override, settings);
        // An upgrade replaces the Kindle's own copy, kept first; only on the Kindle it's on.
        let upgrade = b
            .upgrade_of
            .as_ref()
            .filter(|u| deckle_core::devices::same_device(&u.device, &device));
        let at = deckle_core::devices::now_iso();
        let kept = upgrade
            .map(|u| deckle_library::upgrade::originals_dir(&library, &device, &u.file, &at));
        let mut replaces = deckle_library::previous_copies(&library, Path::new(&b.path), &target);
        if let Some(u) = upgrade
            && !replaces.contains(&u.file)
        {
            replaces.push(u.file.clone());
        }
        let mut opts = RunOptions {
            kindle_converter: settings.kindle_converter(),
            recaps: extras(settings),
            preset: None,
            cover: b.cover.as_ref().map(CoverChoice::pick).unwrap_or_default(),
            cde_type: cde_from(override_str.unwrap_or("pdoc")),
            cde_override: override_str.map(cde_from),
            amazon_match: settings.amazon_match,
            generated_cover: settings.generated_cover.then_some(None),
            metadata_fill: settings.metadata_fill,
            typography: settings.typography,
            popup_notes: settings.popup_notes,
            verified_real_asin: verified,
            asin: b.asin.clone(),
            pages: if settings.pages_auto {
                Some(None)
            } else {
                None
            },
            target: target.clone(),
            previewer: settings.previewer_path.as_ref().map(PathBuf::from),
            keep_work_dir: false,
            xray: if settings.xray {
                XRayMode::Auto
            } else {
                XRayMode::Off
            },
            llm: llm_config(settings),
            wikipedia: settings.wikipedia,
            word_wise: settings.word_wise.then(|| WordWiseOptions {
                level: settings.word_wise_level.clamp(1, 5),
                ..Default::default()
            }),
            // Kindle-updates design §4: the library's older copy under another name goes.
            replaces,
            originals: kept.clone(),
        };
        if let Some(preset) = settings.book_presets.get(&b.path) {
            preset.apply(&mut opts);
        }
        let id = b.id.clone();
        // A comic read in the order the owner set: made into its EPUB here, then sent as one,
        // as `deckle run --direction` does (#280).
        let source = Path::new(&b.path);
        let direction = comic_direction(settings, source);
        let comic = match direction.map(|d| with_direction(source, d)).transpose() {
            Ok(c) => c,
            Err(e) => {
                emit(failed(&b.id, e));
                continue;
            }
        };
        let run_path = comic.as_ref().map_or(source, |(_, epub)| epub.as_path());
        // Details changed in the app: a copy of the book carries them.
        let edited = match b
            .details
            .as_ref()
            .map(|d| edited_source(run_path, d))
            .transpose()
        {
            Ok(e) => e,
            Err(e) => {
                emit(failed(
                    &b.id,
                    format!("its new details couldn't be written: {e}"),
                ));
                continue;
            }
        };
        let run_path = edited.as_ref().map_or(run_path, |(_, epub)| epub.as_path());
        let report = run_with_progress(run_path, &opts, &mut |stage| {
            emit(ProgressEvent {
                id: id.clone(),
                status: "running".into(),
                stage: Some(stage.to_owned()),
                delivered: None,
                pages: None,
                warnings: Vec::new(),
                error: None,
                cde: None,
                asin: None,
                reason: None,
                matched: None,
                xray: None,
                word_wise: None,
                replaced: Vec::new(),
            })
        });
        if report.firmware.is_some() {
            firmware = report.firmware.clone();
        }
        let mut report = report;
        previewer_could_convert(
            &mut report,
            opts.kindle_converter,
            opts.previewer.as_deref(),
            PREVIEWER_RUNS_HERE,
        );
        explain_missing_previewer(&mut report, PREVIEWER_RUNS_HERE);
        // Every book sent goes into the library, when there is one (library design §3). A page
        // folder is kept as its EPUB, so as the one made in the owner's order; a CBZ or CBR is
        // kept as it is, with its order remembered beside it.
        let to_keep = match (&edited, &comic) {
            // the library keeps the book with the details it was sent with
            (Some((_, epub)), _) => epub.as_path(),
            (None, Some((_, epub))) if deckle_comic::is_image_folder(source) => epub.as_path(),
            _ => source,
        };
        match deckle_library::auto_add(&library, to_keep, &report, &target) {
            Ok(Some(mut book)) if deckle_comic::is_comic_archive(source) => {
                if let (Some(d), Some((lib, _))) =
                    (direction, deckle_library::Library::configured(&library))
                    && let Err(e) = lib.remember_direction(&mut book, d)
                {
                    report.warnings.push(format!(
                        "the library won't remember this comic's reading order: {e}"
                    ));
                }
            }
            Ok(_) => {}
            Err(e) => report.warnings.push(deckle_library::auto_add_warning(&e)),
        }
        if let (Some(u), Some(kept)) = (upgrade, &kept)
            && let Err(e) = deckle_library::upgrade::record(
                &library,
                &device,
                &u.file,
                &u.title,
                Path::new(&b.path),
                u.origin,
                kept,
                &report,
                &at,
            )
        {
            report.warnings.push(format!(
                "the upgrade wasn't recorded, so Put back can't undo it: {e}"
            ));
        }
        if b.upgrade_of.is_some() && upgrade.is_none() {
            report.warnings.push(
                "sent as a new book: the upgrade was for another Kindle, so nothing was replaced"
                    .into(),
            );
        }
        emit(ProgressEvent {
            id: b.id.clone(),
            status: if report.error.is_some() {
                "failed".into()
            } else {
                "done".into()
            },
            stage: None,
            delivered: report.delivered.map(|p| p.to_string_lossy().into_owned()),
            pages: report.pages,
            warnings: report.warnings,
            error: report.error,
            cde: report.cde_type,
            asin: report.asin,
            reason: report.decision.map(|d| d.reason),
            matched: report.matched,
            xray: report.xray,
            word_wise: report.word_wise,
            replaced: report.replaced,
        });
    }
    firmware
}

/// Kindle Previewer is made for macOS and Windows only, the only places Deckle looks for it
/// (`previewer::default_candidates`); the web app's container runs Linux.
const PREVIEWER_RUNS_HERE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// As the command line says it: a book with content the built-in converter can't do yet, which
/// went there because Kindle Previewer wasn't found, ends by saying Previewer could convert it.
/// Not under `native`, which never uses Previewer for a reflowable book, and not where Previewer
/// can't run (`runs_here`).
fn previewer_could_convert(
    report: &mut RunReport,
    converter: KindleConverter,
    previewer: Option<&Path>,
    runs_here: bool,
) {
    if converter == KindleConverter::Native || !runs_here {
        return;
    }
    if let Some(e) = &mut report.error
        && deckle_core::pipeline::previewer_could_convert(e)
        && matches!(
            previewer::locate(previewer),
            Err(previewer::ConvertError::PreviewerMissing { .. })
        )
    {
        e.push_str(". Kindle Previewer can convert this book if you install it.");
    }
}

/// A fixed-layout book's row with Previewer missing says why that book needs it, in place of
/// the bare "not installed"; where Previewer can't run it doesn't say to download it.
fn explain_missing_previewer(report: &mut RunReport, runs_here: bool) {
    let missing = previewer::ConvertError::PreviewerMissing {
        download_url: previewer::PREVIEWER_DOWNLOAD_URL,
    };
    if let Some(e) = &mut report.error
        && *e == format!("previewer: {missing}")
    {
        *e = needs_previewer_error(runs_here);
    }
}

fn needs_previewer_error(runs_here: bool) -> String {
    if runs_here {
        format!(
            "previewer: fixed-layout books need Kindle Previewer, which is not installed; \
             download it from {}",
            previewer::PREVIEWER_DOWNLOAD_URL
        )
    } else {
        "previewer: fixed-layout books need Kindle Previewer, which doesn't run on Linux".into()
    }
}

/// The bundled CLI at `exe`, told the owner's Kindle converter setting. Every CLI process the app
/// starts begins here. A settings file that can't be read gives the default.
pub fn cli_command(exe: &Path, settings_file: &Path) -> std::process::Command {
    let settings = load_settings_from(settings_file).unwrap_or_default();
    let mut c = deckle_core::quiet::command(exe);
    c.env("DECKLE_KINDLE_CONVERTER", &settings.kindle_converter);
    c
}

// ---- Commands ----------------------------------------------------------------------------

pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

pub fn take_preloaded_books(state: &AppState) -> Vec<String> {
    std::mem::take(&mut *state.preload.lock().unwrap())
}

pub fn take_preloaded_target(state: &AppState) -> Option<String> {
    state.preload_target.lock().unwrap().take()
}

pub fn start_tab(state: &AppState) -> &'static str {
    state.start_tab
}

/// Blocks: a Word document or text file is imported to read its metadata.
pub fn inspect_books(paths: Vec<String>) -> Vec<BookRow> {
    expand_book_paths(&paths)
        .iter()
        .map(|p| book_row(p))
        .collect()
}

/// The rows' files bound, in order, into one book in `dir` named after `title` (#22): its row,
/// carrying the bind's warnings (a PDF part's quality note, a left-out font).
pub fn bind_row(
    paths: &[String],
    title: &str,
    author: Option<String>,
    dir: &Path,
    net: &dyn deckle_digest::Net,
) -> Result<BookRow, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the book a title.".into());
    }
    let out = dir.join(format!("{}.epub", deckle_core::deliver::sanitize(title)));
    let inputs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let author = author
        .map(|a| a.trim().to_owned())
        .filter(|a| !a.is_empty());
    let report = deckle_cli::bind_files(&inputs, title.to_owned(), author, &out, net)?;
    let mut row = book_row(&out);
    row.warnings.extend(report.warnings);
    Ok(row)
}

/// Blocks: Word documents, text files and PDFs are imported first.
pub fn bind_books(
    paths: Vec<String>,
    title: String,
    author: Option<String>,
) -> Result<BookRow, String> {
    let dir = deckle_core::wordwise::default_cache_dir().join("bound");
    let net = deckle_digest::Http::typed(paths.iter().map(String::as_str));
    bind_row(&paths, &title, author, &dir, &net)
}

/// Fetches and builds web articles; see [`article_rows`].
pub fn import_articles(targets: Vec<String>) -> Vec<BookRow> {
    // Addresses typed into the app may be on this network; links inside them may not.
    let net = deckle_digest::Http::typed(targets.iter().map(String::as_str));
    article_rows(&targets, &net, &deckle_cli::articles_dir())
}

pub fn list_devices(state: &AppState) -> Vec<DeviceRow> {
    device_rows(&state.devices_file)
}

/// Names the Kindle `sync_id` in the Daily's config at `path` (Kindle profiles design §2); an
/// empty name clears it.
pub fn name_kindle_at(path: &Path, sync_id: &str, name: &str) -> Result<(), String> {
    name_kindle_with(path, sync_id, name, || {})
}

fn name_kindle_with(
    path: &Path,
    sync_id: &str,
    name: &str,
    before_save: impl FnOnce(),
) -> Result<(), String> {
    let _lock = crate::config_write()?;
    let mut cfg = match deckle_digest::Config::load(path) {
        Ok(c) => c,
        Err(_) if !path.exists() => deckle_digest::Config::default(),
        Err(e) => return Err(e.to_string()),
    };
    cfg.sync.set_device_name(sync_id, name)?;
    before_save();
    deckle_digest::config::save(path, &cfg)
}

pub fn name_kindle(sync_id: String, name: String) -> Result<(), String> {
    name_kindle_at(&deckle_digest::config::default_path(), &sync_id, &name)
}

/// Sets how the paper goes to the Kindle `sync_id` in the Daily's config at `path`: the Kindle
/// book, or a PDF laid out for a Kindle Scribe (from the next edition on).
pub fn set_kindle_paper_at(
    path: &Path,
    sync_id: &str,
    paper: deckle_digest::config::PaperFormat,
) -> Result<(), String> {
    let _lock = crate::config_write()?;
    let mut cfg = match deckle_digest::Config::load(path) {
        Ok(c) => c,
        Err(_) if !path.exists() => deckle_digest::Config::default(),
        Err(e) => return Err(e.to_string()),
    };
    cfg.sync.set_device_paper(sync_id, paper);
    deckle_digest::config::save(path, &cfg)
}

pub fn set_kindle_paper(
    sync_id: String,
    paper: deckle_digest::config::PaperFormat,
) -> Result<(), String> {
    set_kindle_paper_at(&deckle_digest::config::default_path(), &sync_id, paper)
}

pub fn set_device_options(
    state: &AppState,
    key: String,
    cde_override: Option<String>,
    verified_real_asin: bool,
) -> Result<(), String> {
    let mut reg = DeviceRegistry::load(&state.devices_file)?;
    reg.set_override(&key, cde_override.as_deref());
    reg.set_verified_real_asin(&key, verified_real_asin);
    reg.save(&state.devices_file)
}

pub fn plan_books(state: &AppState, books: Vec<RunRequest>, target: RunTarget) -> Vec<PlanRow> {
    let reg = DeviceRegistry::load(&state.devices_file).unwrap_or_default();
    let (class, profile) = match &target {
        // A reMarkable gets no KFX, so the cover rule has nothing to decide: as a folder.
        RunTarget::Folder { .. } | RunTarget::Remarkable => (DeviceClass::Folder, None),
        RunTarget::Mtp { bus, address } => {
            let p = deckle_transport::usb::detect()
                .into_iter()
                .find(|m| m.bus == *bus && m.address == *address)
                .and_then(|m| reg.get(&seen_mtp(&m).key).cloned());
            (DeviceClass::Mtp, p)
        }
        RunTarget::Device { root } => {
            let d = detect_mass_storage()
                .into_iter()
                .find(|d| d.root.to_string_lossy() == *root);
            let class = DeviceClass::MassStorage {
                thumbnails_writable: d.as_ref().is_some_and(|d| d.thumbnails_writable),
            };
            (
                class,
                d.and_then(|d| reg.get(&seen_mass_storage(&d).key).cloned()),
            )
        }
    };
    let ids: Vec<(String, Option<String>, Option<String>)> = books
        .iter()
        .map(|b| (b.id.clone(), b.cde.clone(), b.asin.clone()))
        .collect();
    // Only shown: a damaged file plans with the defaults, and the run itself refuses.
    let settings = get_settings(state).unwrap_or_default();
    plan_rows(
        &ids,
        &class,
        profile.as_ref().and_then(|p| p.cde_override.as_deref()),
        profile.as_ref().is_some_and(|p| p.verified_real_asin),
        &settings,
    )
}

pub fn previewer_status(state: &AppState) -> PreviewerStatus {
    previewer_status_at(&state.settings_file)
}

/// [`previewer_status`] from the settings file alone, for a caller off the main thread.
pub fn previewer_status_at(settings_file: &Path) -> PreviewerStatus {
    // Only shown: with a damaged file the Previewer is looked for in the usual places.
    let settings = load_settings_from(settings_file).unwrap_or_default();
    match previewer::locate(settings.previewer_path.as_deref().map(Path::new)) {
        Ok(p) => PreviewerStatus {
            found: true,
            path: Some(p.path.to_string_lossy().into_owned()),
            version: Some(p.version),
            download_url: previewer::PREVIEWER_DOWNLOAD_URL,
        },
        Err(_) => PreviewerStatus {
            found: false,
            path: None,
            version: None,
            download_url: previewer::PREVIEWER_DOWNLOAD_URL,
        },
    }
}

/// What the web app gets in place of a saved API key: the key never goes to the browser.
pub const MASKED_KEY: &str = "••••••••";

/// The settings as the Settings view shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShownSettings {
    #[serde(flatten)]
    pub settings: Settings,
    /// Set when the file is there but could not be read: the settings shown are the defaults,
    /// and every save is refused until the owner fixes or removes the file.
    pub damaged: Option<String>,
}

/// The settings as the app runs with them, API keys included; an error naming the file when it
/// is there but doesn't read (#26). Not for the window: that gets [`get_settings_masked`].
pub fn get_settings(state: &AppState) -> Result<Settings, String> {
    load_settings_with(&state.settings_file, &*state.keys)
}

/// [`get_settings`] as the Settings view shows it, keys in clear: the defaults and a note when
/// the file is damaged.
pub fn get_settings_shown(state: &AppState) -> ShownSettings {
    match get_settings(state) {
        Ok(settings) => ShownSettings {
            settings,
            damaged: None,
        },
        Err(e) => ShownSettings {
            settings: Settings::default(),
            damaged: Some(e),
        },
    }
}

pub fn set_settings(state: &AppState, settings: Settings) -> Result<(), String> {
    save_settings_with(&state.settings_file, &settings, &*state.keys)
}

/// [`get_settings_shown`] for the window, the desktop's and the web app's: a saved key reads as
/// [`MASKED_KEY`], so the page never holds it (#28).
pub fn get_settings_masked(state: &AppState) -> ShownSettings {
    let mask = |k: &mut String| {
        if !k.is_empty() {
            *k = MASKED_KEY.to_owned();
        }
    };
    let mut s = get_settings_shown(state);
    mask(&mut s.settings.llm_api_key);
    mask(&mut s.settings.illustrations_api_key);
    s
}

/// [`set_settings`] for the web app: a key that comes back as [`MASKED_KEY`] keeps the saved one,
/// and the Previewer's location is always the saved one. The server runs that program, so a
/// browser must not choose it; set it in `settings.json` on the server.
pub fn set_settings_masked(state: &AppState, mut settings: Settings) -> Result<(), String> {
    settings.previewer_path = load_settings_from(&state.settings_file)?.previewer_path;
    set_settings_keeping_keys(state, settings)
}

/// [`set_settings`] from the window: a key that comes back as [`MASKED_KEY`] keeps the saved
/// one. The desktop's save; the web app's goes through [`set_settings_masked`]. Refused while the
/// file is damaged, like every save.
pub fn set_settings_keeping_keys(state: &AppState, mut settings: Settings) -> Result<(), String> {
    let saved = get_settings(state)?;
    let keep = |k: &mut String, saved: &str| {
        if k == MASKED_KEY {
            *k = saved.to_owned();
        }
    };
    keep(&mut settings.llm_api_key, &saved.llm_api_key);
    keep(
        &mut settings.illustrations_api_key,
        &saved.illustrations_api_key,
    );
    set_settings(state, settings)
}

/// Sets only the cookbook's image key (Book settings), so the other settings can't be lost to a
/// stale copy in the page.
/// [`MASKED_KEY`], what the window shows for a saved key, keeps it; the key goes in the
/// keychain where there is one (#28), else in the settings file.
pub fn set_illustrations_key(state: &AppState, key: String) -> Result<(), String> {
    if key == MASKED_KEY {
        return Ok(());
    }
    let key = key.trim();
    // Read first: a damaged file stops the change before the keychain is touched.
    let on_file = load_settings_from(&state.settings_file)
        .map_err(|e| format!("The key was not saved. {e}"))?;
    let stored = if key.is_empty() {
        state
            .keys
            .delete(secret::API_SERVICE, secret::ILLUSTRATIONS_KEY)
            .map(|_| ())
    } else {
        state
            .keys
            .set(secret::API_SERVICE, secret::ILLUSTRATIONS_KEY, key)
    };
    match stored {
        // A key an older version left in the file goes with it.
        Ok(()) if !on_file.illustrations_api_key.is_empty() => {
            set_illustrations_key_at(&state.settings_file, "")
        }
        Ok(()) => Ok(()),
        Err(KeyringError::Unavailable(_)) => set_illustrations_key_at(&state.settings_file, key),
        Err(KeyringError::Failed(e)) => Err(format!("The keychain didn't take the API key: {e}")),
    }
}

/// Starts the run on its own thread and returns at once: each step is a `book-progress` event,
/// and `run-finished` comes last.
pub fn run_books(
    events: Arc<dyn Events>,
    state: &AppState,
    books: Vec<RunRequest>,
    target: RunTarget,
) -> Result<(), String> {
    let settings = get_settings(state)?;
    let reg = DeviceRegistry::load(&state.devices_file)?;
    let profile = match &target {
        RunTarget::Device { root } => detect_mass_storage()
            .into_iter()
            .find(|d| d.root.to_string_lossy() == *root)
            .and_then(|d| reg.get(&seen_mass_storage(&d).key).cloned()),
        RunTarget::Mtp { bus, address } => deckle_transport::usb::detect()
            .into_iter()
            .find(|m| m.bus == *bus && m.address == *address)
            .and_then(|m| reg.get(&seen_mtp(&m).key).cloned()),
        RunTarget::Folder { .. } | RunTarget::Remarkable => None,
    };
    let (device_override, verified) = (
        profile.as_ref().and_then(|p| p.cde_override.clone()),
        profile.as_ref().is_some_and(|p| p.verified_real_asin),
    );
    let key = profile.map(|p| p.key);
    let devices_file = state.devices_file.clone();
    // The CLI's stack (deckle-cli `main_with`): a debug build reads a page nested 256 levels
    // deep with about 4 MiB, past the default 2 MiB (#116).
    let books_thread = std::thread::Builder::new().stack_size(16 << 20);
    let spawned = books_thread.spawn(move || {
        let firmware = run_books_with(
            &books,
            &target,
            &settings,
            device_override.as_deref(),
            verified,
            &mut |e| {
                events.emit("book-progress", progress_json(&e));
            },
        );
        // An MTP Kindle's firmware is only read by a send; keep it for the device card.
        if let (Some(key), Some(fw)) = (key, firmware)
            && let Ok(mut reg) = DeviceRegistry::load(&devices_file)
        {
            reg.set_firmware(&key, &fw);
            let _ = reg.save(&devices_file);
        }
        // Tauri sent `()` as null.
        events.emit("run-finished", serde_json::Value::Null);
    });
    spawned
        .map(drop)
        .map_err(|e| format!("couldn't start the send: {e}"))
}

fn progress_json(e: &ProgressEvent) -> serde_json::Value {
    // A plain struct of strings and numbers: serialising it can't fail.
    serde_json::to_value(e).unwrap_or(serde_json::Value::Null)
}

/// Shows a file in Finder / Explorer / the file manager.
pub fn reveal(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open")
        .arg("-R")
        .arg(&path)
        .spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open")
        .arg(Path::new(&path).parent().unwrap_or(Path::new("/")))
        .spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use deckle_transport::usb::MtpInfo;

    #[test]
    fn an_edit_is_written_into_a_copy_and_the_original_stays() {
        let src = deckle_kfx::fixtures::path("deckle-mini.epub");
        let before = std::fs::read(&src).unwrap();
        let edit = BookEdit {
            title: " The Right Title ".into(),
            authors: vec!["Ann Author".into(), " ".into()],
            series: Some(deckle_library::SeriesRef {
                name: "Saga".into(),
                index: Some(2.0),
            }),
            keep_series: false,
        };
        let (_dir, edited) = edited_source(&src, &edit).unwrap();
        let got = deckle_library::details::read_book(&edited).unwrap();
        assert_eq!(got.title, "The Right Title");
        assert_eq!(got.authors, ["Ann Author"]);
        assert_eq!(got.series.unwrap().name, "Saga");
        assert_eq!(
            std::fs::read(&src).unwrap(),
            before,
            "the original is untouched"
        );
        // an empty title is refused before anything is sent
        let bad = BookEdit::default();
        assert!(edited_source(&src, &bad).is_err());
    }

    #[test]
    fn a_series_left_untouched_stays_the_books_own() {
        // #24: a dialog that doesn't know the book's series sends `keep_series`, not a removal
        let src = deckle_kfx::fixtures::path("deckle-mini.epub");
        let with_series = BookEdit {
            title: "T".into(),
            authors: vec!["Ann Author".into(), "Bob Writer".into()],
            series: Some(deckle_library::SeriesRef {
                name: "Saga".into(),
                index: Some(2.0),
            }),
            keep_series: false,
        };
        let (_d1, first) = edited_source(&src, &with_series).unwrap();
        let retitle = BookEdit {
            title: "New Title".into(),
            authors: vec!["Ann Author".into(), "Bob Writer".into()],
            series: None,
            keep_series: true,
        };
        let (_d2, second) = edited_source(&first, &retitle).unwrap();
        let got = deckle_library::details::read_book(&second).unwrap();
        assert_eq!(got.title, "New Title");
        assert_eq!(got.authors, ["Ann Author", "Bob Writer"]);
        let s = got.series.expect("the series is kept");
        assert_eq!((s.name.as_str(), s.index), ("Saga", Some(2.0)));
        // without the flag, no series still means none
        let clear = BookEdit {
            keep_series: false,
            ..retitle
        };
        let (_d3, third) = edited_source(&first, &clear).unwrap();
        assert!(
            deckle_library::details::read_book(&third)
                .unwrap()
                .series
                .is_none()
        );
    }

    #[test]
    fn unrelated_writer_cannot_restore_requests_after_disable() {
        use deckle_digest::{
            Config,
            config::{ExportConfig, ExportFormat},
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("digest.toml");
        let private = dir.path().join("private");
        let shared = dir.path().join("shared");
        std::fs::create_dir(&shared).unwrap();
        let cfg = Config {
            export: vec![ExportConfig {
                name: "Paper".into(),
                dir: shared.display().to_string(),
                format: ExportFormat::Bundle,
                ..Default::default()
            }],
            ..Default::default()
        };
        deckle_digest::config::save(&main, &cfg).unwrap();
        crate::press::setup_at(&main, &private, None, 0, true, None, || Ok(())).unwrap();
        let (read_tx, read_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let writer_path = main.clone();
        let writer = std::thread::spawn(move || {
            name_kindle_with(&writer_path, "G000AAAA", "Kitchen", || {
                read_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            })
            .unwrap()
        });
        read_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let disable_path = main.clone();
        let disable = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let result =
                crate::press::setup_at(&disable_path, &private, None, 0, false, None, || {
                    panic!("disable must not install")
                });
            done_tx.send(result).unwrap();
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let early = done_rx.recv_timeout(std::time::Duration::from_millis(50));
        release_tx.send(()).unwrap();
        writer.join().unwrap();
        let was_early = early.is_ok();
        let disabled = early
            .unwrap_or_else(|_| {
                done_rx
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap()
            })
            .unwrap();
        disable.join().unwrap();
        assert!(!disabled.enabled);
        let final_config = Config::load(&main).unwrap();
        assert!(
            !final_config.export[0].press_enabled,
            "stale unrelated snapshot reactivated requests"
        );
        assert!(
            !was_early,
            "disable must wait for the unrelated writer's read/write transaction"
        );
        assert_eq!(
            final_config.sync.device_name("G000AAAA").as_deref(),
            Some("Kitchen")
        );
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(shared.join(".deckle-press/producer.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["enabled"], false);
    }

    #[test]
    fn naming_a_kindle_writes_the_daily_config_and_refuses_a_clash() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("digest.toml");
        name_kindle_at(&path, "G000AAAA", "Mom's Kindle").unwrap();
        name_kindle_at(&path, "Kindle/Kindle#G000BBBB", "Dad's Kindle").unwrap();
        let err = name_kindle_at(&path, "Kindle/Kindle#G000BBBB", "MOM'S KINDLE").unwrap_err();
        assert!(err.contains("already called"), "{err}");
        let cfg = deckle_digest::Config::load(&path).unwrap();
        assert_eq!(
            cfg.sync.device_name("G000AAAA").as_deref(),
            Some("Mom's Kindle")
        );
        assert_eq!(
            cfg.sync.find_device("dad's kindle").as_deref(),
            Some("Kindle/Kindle#G000BBBB")
        );
    }

    #[test]
    fn kindle_files_are_books_in_a_folder_walk() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mobi");
        let expanded = expand_book_paths(&[root.to_string_lossy().into_owned()]);
        assert!(expanded.contains(&root.join("mini6.mobi")));
        assert!(expanded.contains(&root.join("mini.azw3")));
        let row = book_row(&root.join("mini6.mobi"));
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "The Deckle MOBI Mini");
    }

    #[test]
    fn a_page_folder_is_one_comic_and_a_cbz_is_a_book_in_a_folder_walk() {
        let tmp = tempfile::tempdir().unwrap();
        let png = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/markdown/images/square.png"),
        )
        .unwrap();
        let pages = tmp.path().join("Picture Book");
        std::fs::create_dir(&pages).unwrap();
        std::fs::write(pages.join("01.png"), &png).unwrap();
        let shelf = tmp.path().join("shelf");
        std::fs::create_dir(&shelf).unwrap();
        std::fs::write(shelf.join("Night Train.cbz"), b"zip").unwrap();
        std::fs::write(shelf.join("cover.png"), &png).unwrap();
        // The page folder is one book; the shelf folder is walked, and its stray image isn't one.
        let expanded = expand_book_paths(&[
            pages.to_string_lossy().into_owned(),
            shelf.to_string_lossy().into_owned(),
        ]);
        assert_eq!(expanded, [pages.clone(), shelf.join("Night Train.cbz")]);
        let row = book_row(&pages);
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "Picture Book");
        assert!(row.reason.starts_with("Fixed layout"), "{}", row.reason);
    }

    #[test]
    fn rtf_files_are_books_in_a_folder_walk() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/rtf");
        let expanded = expand_book_paths(&[root.to_string_lossy().into_owned()]);
        assert!(expanded.contains(&root.join("mini.rtf")));
        let row = book_row(&root.join("mini.rtf"));
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "The Deckle RTF Mini");
    }

    #[test]
    fn odt_files_are_books_in_a_folder_walk() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/odt");
        let expanded = expand_book_paths(&[root.to_string_lossy().into_owned()]);
        assert!(expanded.contains(&root.join("mini.odt")));
        assert!(expanded.contains(&root.join("mini.fodt")));
        assert!(!expanded.contains(&root.join("sheet.ods")));
        let row = book_row(&root.join("mini.odt"));
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "The Deckle ODT Mini");
    }

    #[test]
    fn fb2_files_are_books_in_a_folder_walk() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/fb2");
        let expanded = expand_book_paths(&[root.to_string_lossy().into_owned()]);
        assert!(expanded.contains(&root.join("mini.fb2")));
        assert!(expanded.contains(&root.join("mini.fb2.zip")));
        let row = book_row(&root.join("mini.fb2.zip"));
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "The Deckle FB2 Mini");
    }

    #[test]
    fn markdown_paths_are_one_book_and_inspect_as_imports() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/markdown");
        let paths = vec![
            root.join("mini.md").to_string_lossy().into_owned(),
            root.join("notes").to_string_lossy().into_owned(),
        ];
        let expanded = expand_book_paths(&paths);
        assert_eq!(expanded, vec![root.join("mini.md"), root.join("notes")]);
        let single = book_row(&expanded[0]);
        assert_eq!(single.error, None, "{}", single.reason);
        assert_eq!(single.title, "Deckle Markdown Mini");
        let folder = book_row(&expanded[1]);
        assert_eq!(folder.error, None, "{}", folder.reason);
        assert_eq!(folder.title, "notes");
    }

    #[test]
    fn an_mtp_kindle_profile_carries_its_known_issues_and_a_recorded_firmware() {
        let m = MtpInfo {
            vendor_id: deckle_transport::usb::AMAZON_VENDOR_ID,
            product_id: 1,
            serial: Some("G0X1".into()),
            product: Some("Kindle Scribe".into()),
            bus: 1,
            address: 2,
        };
        let mut reg = DeviceRegistry::default();
        let p = reg.remember(&seen_mtp(&m));
        assert_eq!(p.firmware, None, "the device poll never reads MTP firmware");
        assert_eq!(compat_messages(&p).len(), 3);
        reg.set_firmware(&p.key, "5.18.1.0.1");
        let p = reg.remember(&seen_mtp(&m));
        assert_eq!(p.firmware.as_deref(), Some("5.18.1.0.1"));
    }

    #[test]
    fn plan_rows_follow_the_cover_rule_and_overrides() {
        let auto = Settings::default();
        let ids = vec![
            ("a".to_string(), None, None),
            ("b".to_string(), Some("ebok".to_string()), None),
        ];
        let rows = plan_rows(&ids, &DeviceClass::Mtp, None, false, &auto);
        assert_eq!(rows[0].cde, "pdoc");
        assert_eq!(rows[1].cde, "ebok");
        // a typed ASIN with "Prefer features": the Kindle fetches the store cover
        let typed = [(
            "c".to_string(),
            Some("ebok".to_string()),
            Some("b0fxyz1234".to_string()),
        )];
        let rows = plan_rows(&typed, &DeviceClass::Mtp, None, false, &auto);
        assert_eq!(rows[0].cde, "ebok");
        assert!(rows[0].reason.contains("B0FXYZ1234") && !rows[0].reason.contains("grey"));
        let rows = plan_rows(
            &ids,
            &DeviceClass::MassStorage {
                thumbnails_writable: true,
            },
            None,
            false,
            &auto,
        );
        assert_eq!(rows[0].cde, "ebok");
        assert!(rows[0].write_thumbnail);
        let rows = plan_rows(
            &ids,
            &DeviceClass::MassStorage {
                thumbnails_writable: true,
            },
            Some("pdoc"),
            false,
            &auto,
        );
        assert_eq!(rows[0].cde, "pdoc", "device override applies");
        assert_eq!(rows[1].cde, "ebok", "book override beats device override");
        // the global setting applies when nothing more specific does, exactly like the run
        let global = Settings {
            cde: "pdoc".into(),
            ..Settings::default()
        };
        let rows = plan_rows(
            &ids,
            &DeviceClass::MassStorage {
                thumbnails_writable: true,
            },
            None,
            false,
            &global,
        );
        assert_eq!(rows[0].cde, "pdoc");
        assert_eq!(effective_override(None, None, &global), Some("pdoc"));
        assert_eq!(
            effective_override(None, Some("ebok"), &global),
            Some("ebok")
        );
        assert_eq!(effective_override(None, None, &auto), None);
    }

    #[test]
    fn cli_args_separate_books_from_the_export_target() {
        let (books, target) = parse_cli_args(&[
            "--export-to".into(),
            "/tmp/out".into(),
            "a.epub".into(),
            "b.epub".into(),
        ]);
        assert_eq!(books, ["a.epub", "b.epub"]);
        assert_eq!(target.as_deref(), Some("/tmp/out"));
        let (books, target) = parse_cli_args(&["c.epub".into(), "--verbose".into()]);
        assert_eq!(books, ["c.epub"]);
        assert_eq!(target, None);
        let (books, target) = parse_cli_args(&["--send".into(), "d.epub".into()]);
        assert_eq!(books, ["d.epub"]);
        assert_eq!(target.as_deref(), Some("device:"));
    }

    #[test]
    fn expand_paths_finds_epubs_recursively_and_ignores_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub/deeper")).unwrap();
        std::fs::write(dir.path().join("a.epub"), b"x").unwrap();
        std::fs::write(dir.path().join("sub/B.EPUB"), b"x").unwrap();
        std::fs::write(dir.path().join("sub/deeper/c.epub"), b"x").unwrap();
        std::fs::write(dir.path().join("sub/notes.txt"), b"x").unwrap();
        std::fs::write(dir.path().join("sub/deeper/d.kfx"), b"x").unwrap();
        std::fs::write(dir.path().join("sub/deeper/e.docx"), b"x").unwrap();
        std::fs::write(dir.path().join("story.txt"), b"x").unwrap();
        let direct = dir.path().join("a.epub");
        let found = expand_book_paths(&[
            dir.path().join("sub").to_string_lossy().into_owned(),
            direct.to_string_lossy().into_owned(),
            dir.path().join("story.txt").to_string_lossy().into_owned(),
        ]);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // A folder's notes.txt stays out; a text file named directly comes in.
        assert_eq!(
            names,
            ["B.EPUB", "c.epub", "d.kfx", "e.docx", "a.epub", "story.txt"]
        );
    }

    #[test]
    fn rows_bind_into_one_book_row() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            fixtures.join("docx/deckle-mini.docx"),
            fixtures.join("txt/gutenberg-mini.txt"),
        ]
        .map(|p| p.to_string_lossy().into_owned());
        let row = bind_row(
            &paths,
            " Weekend Reading ",
            Some(" ".into()),
            dir.path(),
            &deckle_digest::Http,
        )
        .unwrap();
        assert_eq!(row.error, None, "{}", row.reason);
        assert_eq!(row.title, "Weekend Reading");
        assert!(row.path.ends_with("Weekend Reading.epub"), "{}", row.path);
        assert!(Path::new(&row.path).is_file());
        let e = bind_row(&paths, "  ", None, dir.path(), &deckle_digest::Http).unwrap_err();
        assert!(e.contains("title"), "{e}");
        let e = bind_row(&paths[..1], "One", None, dir.path(), &deckle_digest::Http).unwrap_err();
        assert!(e.contains("at least two"), "{e}");
    }

    #[test]
    fn word_and_text_rows_show_the_imported_metadata() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let docx = book_row(&fixtures.join("docx/deckle-mini.docx"));
        assert_eq!(docx.error, None, "{}", docx.reason);
        assert_eq!(docx.title, "Deckle Mini Document");
        assert_eq!(docx.cover, None, "the cover is generated at run time");
        let txt = book_row(&fixtures.join("txt/gutenberg-mini.txt"));
        assert_eq!(txt.error, None, "{}", txt.reason);
        assert_eq!(txt.title, "The Deckle Mini Novel");
        assert_eq!(txt.authors, "Ada Testwright");
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("broken.docx");
        std::fs::write(&bad, b"not a zip").unwrap();
        let row = book_row(&bad);
        assert_eq!(row.mode, "error");
        assert!(row.reason.contains("not a Word document"), "{}", row.reason);
    }

    #[test]
    fn a_pdf_row_shows_the_reflowed_metadata_and_a_scan_reads_as_fixed_layout() {
        // Needs PDFium: tools/fetch-pdfium.sh, or DECKLE_PDFIUM.
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf");
        let pdf = book_row(&fixtures.join("book.pdf"));
        assert_eq!(pdf.error, None, "{}", pdf.reason);
        assert_eq!(
            (pdf.title.as_str(), pdf.authors.as_str()),
            ("A Small Book", "B. Writer")
        );
        // A scan has no text to reflow: it goes as its page pictures, like a comic.
        let scan = book_row(&fixtures.join("scan.pdf"));
        assert_eq!(scan.error, None, "{}", scan.reason);
        assert!(scan.reason.starts_with("Fixed layout"), "{}", scan.reason);
        let found = expand_book_paths(&[fixtures.to_string_lossy().into_owned()]);
        assert!(
            found.iter().any(|p| p.ends_with("book.pdf")),
            "a folder drop takes PDFs"
        );
    }

    #[test]
    fn book_row_carries_cover_data_url_and_cover_mode() {
        let row = book_row(&deckle_kfx::fixtures::path("deckle-mini.epub"));
        assert_eq!(row.title, "Deckle Mini Fixture");
        assert_eq!(row.authors, "Jane Testwright");
        assert_eq!(row.series.as_deref(), Some("Fixture Series #2"));
        assert!(
            row.cover
                .as_deref()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(row.mode, "cover");
        assert!(row.reason.contains("X-Ray"));
        assert!(row.error.is_none());
    }

    #[test]
    fn a_saved_page_imports_as_a_book_row_and_a_stub_as_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let para = "The council met again tonight to argue about the new library and its roof. ";
        let page = dir.path().join("essay.html");
        std::fs::write(
            &page,
            format!(
                "<html><head><title>The Roof Question</title></head><body><article>\
                 <h1>The Roof Question</h1>{}</article></body></html>",
                format!("<p>{para}</p>").repeat(40)
            ),
        )
        .unwrap();
        let stub = dir.path().join("paywall.html");
        std::fs::write(&stub, "<html><body><p>Subscribe.</p></body></html>").unwrap();
        let offline = |u: &str| -> Result<Vec<u8>, String> { Err(format!("offline: {u}")) };
        let rows = article_rows(
            &[
                page.to_string_lossy().into_owned(),
                stub.to_string_lossy().into_owned(),
                "https://ex.com/gone".into(),
            ],
            &offline,
            &dir.path().join("articles"),
        );
        assert_eq!(rows[0].title, "The Roof Question");
        assert!(rows[0].error.is_none());
        assert!(rows[0].path.ends_with(".epub"), "{}", rows[0].path);
        assert!(
            rows[0]
                .cover
                .as_deref()
                .unwrap()
                .starts_with("data:image/jpeg")
        );
        assert_eq!(rows[1].mode, "error");
        assert_eq!(rows[1].title, "paywall");
        assert!(
            rows[1].reason.contains("under 120 words"),
            "{}",
            rows[1].reason
        );
        assert_eq!(rows[2].title, "https://ex.com/gone");
        assert!(rows[2].reason.contains("offline"));
    }

    #[test]
    fn book_row_reports_drm_as_an_error_row() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("broken.epub");
        std::fs::write(&p, b"not a zip").unwrap();
        let row = book_row(&p);
        assert_eq!(row.mode, "error");
        assert!(row.error.as_deref().unwrap().contains("zip"));
        assert_eq!(row.title, "broken");
    }

    #[test]
    fn the_summary_alone_makes_recaps_without_putting_them_in_chapters() {
        let s = Settings {
            book_summary: true,
            ..Default::default()
        };
        let e = extras(&s).unwrap();
        assert!(e.summary && !e.chapters);
        let both = Settings {
            chapter_recaps: true,
            ..s
        };
        assert!(extras(&both).is_some_and(|e| e.summary && e.chapters && !e.series));
        let series = Settings {
            series_recap: true,
            ..Default::default()
        };
        assert!(extras(&series).is_some_and(|e| e.series && !e.chapters && !e.summary));
    }

    #[test]
    fn settings_round_trip_through_json_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let s = load_settings_from(&file).unwrap();
        assert_eq!(s.cde, "auto");
        assert!(s.pages_auto);
        assert_eq!(s.llm_provider, "off");
        assert_eq!(s.word_wise_level, 5);
        assert!(s.word_wise);
        assert!(
            !s.metadata_fill,
            "the Open Library metadata fill is off by default"
        );
        assert!(!s.amazon_match);
        assert!(
            s.generated_cover,
            "a coverless book gets a cover by default"
        );
        assert!(!s.typography, "the typography pass is off by default");
        assert!(!s.popup_notes, "the pop-up notes pass is off by default");
        assert!(!s.chapter_recaps, "chapter recaps are off by default");
        assert!(!s.book_summary, "the book summary is off by default");
        assert!(!s.series_recap, "the series recap is off by default");
        assert!(!s.welcome_seen, "a new install gets the welcome");
        assert_eq!(extras(&s), None);
        assert!(s.book_presets.is_empty());
        let mut changed = s.clone();
        changed.book_presets.insert(
            "/books/novel.epub".into(),
            deckle_core::preset::Preset::Novel,
        );
        changed.cde = "ebok".into();
        changed.metadata_fill = true;
        changed.typography = true;
        changed.generated_cover = false;
        changed.popup_notes = true;
        changed.chapter_recaps = true;
        changed.book_summary = true;
        changed.series_recap = true;
        changed.welcome_seen = true;
        changed.illustrations_api_key = "sk-image".into();
        changed.previewer_path = Some("/x/KindlePreviewer4CLI".into());
        save_settings_to(&file, &changed).unwrap();
        assert_eq!(load_settings_from(&file), Ok(changed));
    }

    #[test]
    fn an_existing_settings_file_without_the_offer_key_has_not_seen_it() {
        let s: Settings = serde_json::from_str(r#"{"kindle_converter":"previewer"}"#).unwrap();
        assert_eq!(s.kindle_converter, "previewer");
        assert!(!s.converter_offer_seen);
    }

    #[test]
    fn a_new_install_has_seen_the_offer() {
        assert!(Settings::default().converter_offer_seen);
    }

    #[test]
    fn an_old_settings_file_has_no_illustrations_key_and_keeps_the_llm_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, br#"{"llm_api_key":"sk-ant-x"}"#).unwrap();
        let s = load_settings_from(&file).unwrap();
        assert_eq!(s.illustrations_api_key, "");
        assert_eq!(s.llm_api_key, "sk-ant-x");
        assert!(
            !s.chapter_recaps,
            "a file from before recaps keeps them off"
        );
        assert!(!s.book_summary && !s.series_recap);
    }

    #[test]
    fn setting_the_illustrations_key_changes_that_field_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let s = Settings {
            llm_api_key: "sk-ant-x".into(),
            cde: "ebok".into(),
            ..Settings::default()
        };
        save_settings_to(&file, &s).unwrap();
        set_illustrations_key_at(&file, "  sk-image ").unwrap();
        let back = load_settings_from(&file).unwrap();
        assert_eq!(back.illustrations_api_key, "sk-image");
        assert_eq!(back.llm_api_key, "sk-ant-x");
        assert_eq!(back.cde, "ebok");
        // No file yet: one is started
        let fresh = dir.path().join("new").join("settings.json");
        set_illustrations_key_at(&fresh, "k").unwrap();
        assert_eq!(
            load_settings_from(&fresh).unwrap().illustrations_api_key,
            "k"
        );
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, b"{ not json").unwrap();
        let err = set_illustrations_key_at(&file, "k").unwrap_err();
        assert!(err.contains("not saved"), "{err}");
        assert_eq!(std::fs::read(&file).unwrap(), b"{ not json");
    }

    #[test]
    fn the_kindle_converter_setting_round_trips_and_an_unknown_word_reads_as_auto() {
        use deckle_core::pipeline::KindleConverter;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        // The words are the ones the command line takes.
        for (word, c) in [
            ("previewer", KindleConverter::Previewer),
            ("native", KindleConverter::Native),
            ("auto", KindleConverter::Auto),
        ] {
            assert_eq!(serde_json::to_value(c).unwrap(), word);
            let s = Settings {
                kindle_converter: word.into(),
                ..Settings::default()
            };
            save_settings_to(&file, &s).unwrap();
            let back = load_settings_from(&file).unwrap();
            assert_eq!(back.kindle_converter, word);
            assert_eq!(back.kindle_converter(), c);
        }
        assert_eq!(Settings::default().kindle_converter, "auto");
        // A word this Deckle doesn't know.
        std::fs::write(&file, br#"{"kindle_converter":"bogus"}"#).unwrap();
        let s = load_settings_from(&file).unwrap();
        assert_eq!(s.kindle_converter, "auto");
        assert_eq!(s.kindle_converter(), KindleConverter::Auto);
        // Saving an unknown word writes the default.
        let odd = Settings {
            kindle_converter: "bogus".into(),
            ..Settings::default()
        };
        save_settings_to(&file, &odd).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(raw["kindle_converter"], "auto");
    }

    /// No released Deckle saved `kindle_converter`, so a settings file without it is an
    /// upgrade from one whose books Kindle Previewer made: it reads `previewer`, and the
    /// one-time question asks the owner. No file at all is a new install: `auto`.
    #[test]
    fn a_settings_file_without_the_converter_reads_previewer_and_no_file_reads_auto() {
        use deckle_core::pipeline::KindleConverter;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let s = load_settings_from(&file).unwrap();
        assert_eq!(s.kindle_converter, "auto");
        assert!(s.converter_offer_seen, "a new install is not asked");
        for old in [
            "{}",
            r#"{"welcome_seen":true}"#,
            r#"{"cde":"ebok","llm_provider":"off","welcome_seen":true}"#,
        ] {
            std::fs::write(&file, old).unwrap();
            let s = load_settings_from(&file).unwrap();
            assert_eq!(s.kindle_converter, "previewer", "{old}");
            assert_eq!(s.kindle_converter(), KindleConverter::Previewer, "{old}");
            assert!(!s.converter_offer_seen, "{old}");
            // Saved once, it is a choice like any other.
            save_settings_to(&file, &s).unwrap();
            let raw: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            assert_eq!(raw["kindle_converter"], "previewer", "{old}");
        }
        // A saved word is kept.
        for word in ["auto", "native"] {
            std::fs::write(&file, format!(r#"{{"kindle_converter":"{word}"}}"#)).unwrap();
            assert_eq!(load_settings_from(&file).unwrap().kindle_converter, word);
        }
    }

    /// Only an unset setting changes to `auto`: an owner who saved `previewer` keeps it.
    #[test]
    fn a_saved_previewer_word_is_kept() {
        use deckle_core::pipeline::KindleConverter;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, br#"{"kindle_converter":"previewer"}"#).unwrap();
        let s = load_settings_from(&file).unwrap();
        assert_eq!(s.kindle_converter, "previewer");
        assert_eq!(s.kindle_converter(), KindleConverter::Previewer);
        save_settings_to(&file, &s).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(raw["kindle_converter"], "previewer");
    }

    /// The setting names no program, so the web app may change it; the Previewer's location
    /// stays the server's.
    #[test]
    fn the_web_app_may_change_the_kindle_converter_but_not_the_previewer() {
        let dir = tempfile::tempdir().unwrap();
        let state = settings_state(dir.path());
        let saved = Settings {
            previewer_path: Some("/server/previewer".into()),
            ..Settings::default()
        };
        set_settings(&state, saved).unwrap();
        let from_browser = Settings {
            previewer_path: Some("/elsewhere".into()),
            kindle_converter: "native".into(),
            ..Settings::default()
        };
        set_settings_masked(&state, from_browser).unwrap();
        let back = load_settings_from(&state.settings_file).unwrap();
        assert_eq!(back.kindle_converter, "native");
        assert_eq!(back.previewer_path.as_deref(), Some("/server/previewer"));
    }

    /// An EPUB whose only chapter holds MathML, which the built-in converter can't do yet.
    #[cfg(unix)] // only its test runs the Unix fake Previewer
    fn math_book(dir: &Path) -> PathBuf {
        book_with_body(
            &dir.join("sums.epub"),
            "<h1>One</h1><p>Sums.</p>\
             <math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math>",
        )
    }

    /// An EPUB at `path` whose only chapter's body is `body`.
    fn book_with_body(path: &Path, body: &str) -> PathBuf {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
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
            "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" \
             version=\"3.0\" unique-identifier=\"id\"><metadata \
             xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
             <dc:identifier id=\"id\">urn:uuid:app-converter-test</dc:identifier>\
             <dc:title>Sums</dc:title><dc:creator>Test Author</dc:creator>\
             <dc:language>en</dc:language></metadata><manifest>\
             <item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\" \
             media-type=\"application/xhtml+xml\"/>\
             <item id=\"c0\" href=\"c0.xhtml\" media-type=\"application/xhtml+xml\"/>\
             </manifest><spine><itemref idref=\"c0\"/></spine></package>",
        );
        put(
            "OEBPS/nav.xhtml",
            "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" \
             xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Nav</title></head><body>\
             <nav epub:type=\"toc\"><ol><li><a href=\"c0.xhtml\">One</a></li></ol></nav>\
             </body></html>",
        );
        put(
            "OEBPS/c0.xhtml",
            &format!(
                "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head>\
                 <title>One</title></head><body>{body}</body></html>"
            ),
        );
        std::fs::write(path, z.finish().unwrap().into_inner()).unwrap();
        path.to_path_buf()
    }

    /// The final event of sending `book` to a folder with `settings`.
    fn sent(book: &Path, settings: &Settings) -> ProgressEvent {
        let out = tempfile::tempdir().unwrap();
        let mut events: Vec<ProgressEvent> = Vec::new();
        run_books_with(
            &[RunRequest {
                id: "b".into(),
                path: book.to_string_lossy().into_owned(),
                cde: None,
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            &RunTarget::Folder {
                path: out.path().to_string_lossy().into_owned(),
            },
            settings,
            None,
            false,
            &mut |e| events.push(e),
        );
        events.pop().unwrap()
    }

    #[test]
    #[cfg(unix)]
    fn the_kindle_converter_setting_reaches_the_run() {
        let tmp = tempfile::tempdir().unwrap();
        let book = math_book(tmp.path());
        let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../deckle-core/tests/fake_previewer/ok.sh");
        let with = |word: &str| Settings {
            previewer_path: Some(fake.to_string_lossy().into_owned()),
            pages_auto: false,
            kindle_converter: word.into(),
            ..Settings::default()
        };
        // Previewer found: `previewer` uses it, `native` never does, `auto` falls back to it.
        let p = sent(&book, &with("previewer"));
        assert_eq!(p.status, "done", "{:?}", p.error);
        let n = sent(&book, &with("native"));
        assert_eq!(n.status, "failed");
        let e = n.error.unwrap();
        assert!(e.starts_with("convert: ") && e.contains("math"), "{e}");
        assert!(!e.contains("Kindle Previewer"), "{e}");
        let a = sent(&book, &with("auto"));
        assert_eq!(a.status, "done", "{:?}", a.error);
    }

    /// As the command line says it: a book the built-in converter refused because Previewer
    /// wasn't there says Previewer could convert it, except under `native`, and only where
    /// Previewer runs. (An SVG picture: math is written as text without Previewer now, and
    /// preformatted text converts.)
    #[test]
    fn a_refused_book_without_previewer_says_previewer_can_convert_it() {
        let tmp = tempfile::tempdir().unwrap();
        let book = book_with_body(
            &tmp.path().join("svg.epub"),
            "<h1>One</h1><p>Sums.</p><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" \
             height=\"9\"><rect width=\"9\" height=\"9\"/></svg>",
        );
        let missing = tmp.path().join("no-previewer");
        for (word, hint) in [("previewer", true), ("auto", true), ("native", false)] {
            let hint = hint && PREVIEWER_RUNS_HERE;
            let settings = Settings {
                previewer_path: Some(missing.to_string_lossy().into_owned()),
                pages_auto: false,
                kindle_converter: word.into(),
                ..Settings::default()
            };
            let last = sent(&book, &settings);
            assert_eq!(last.status, "failed", "{word}");
            let e = last.error.unwrap();
            assert!(
                e.starts_with("convert: ") && e.contains("SVG pictures cannot be converted"),
                "{word}: {e}"
            );
            assert_eq!(
                e.ends_with(". Kindle Previewer can convert this book if you install it."),
                hint,
                "{word}: {e}"
            );
        }
    }

    /// Only content the built-in converter can't do yet gets the sentence: not a book it
    /// couldn't read at all.
    #[test]
    fn a_book_the_built_in_converter_cant_read_does_not_point_at_previewer() {
        let tmp = tempfile::tempdir().unwrap();
        let book = book_with_body(&tmp.path().join("empty.epub"), "");
        let settings = Settings {
            previewer_path: Some(
                tmp.path()
                    .join("no-previewer")
                    .to_string_lossy()
                    .into_owned(),
            ),
            pages_auto: false,
            ..Settings::default()
        };
        let last = sent(&book, &settings);
        assert_eq!(last.status, "failed");
        let e = last.error.unwrap();
        assert!(e.starts_with("convert: "), "{e}");
        assert!(!e.contains("Kindle Previewer"), "{e}");
    }

    /// Where Previewer can't run (Linux, the web app's container), nothing says to install it.
    #[test]
    fn the_install_sentence_is_never_said_where_previewer_cannot_run() {
        let unsupported = "convert: OEBPS/c0.xhtml: math cannot be converted";
        let missing = Path::new("/nonexistent/previewer");
        let said = |runs_here| {
            let mut report = RunReport {
                error: Some(unsupported.into()),
                ..Default::default()
            };
            previewer_could_convert(
                &mut report,
                KindleConverter::Previewer,
                Some(missing),
                runs_here,
            );
            report.error.unwrap()
        };
        assert_eq!(said(false), unsupported);
        assert_eq!(
            said(true),
            format!("{unsupported}. Kindle Previewer can convert this book if you install it.")
        );
    }

    /// Without Previewer a batch is sent: the EPUB is made by the built-in converter, and the
    /// comic fails on its own row, saying it needs Previewer.
    #[test]
    fn a_mixed_batch_without_previewer_sends_the_epub_and_fails_the_comic_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let comic = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/comic/fixed-layout-rtl.epub");
        let request = |id: &str, path: &Path| RunRequest {
            id: id.into(),
            path: path.to_string_lossy().into_owned(),
            cde: None,
            asin: None,
            upgrade_of: None,
            cover: None,
            details: None,
        };
        let settings = Settings {
            previewer_path: Some(
                tmp.path()
                    .join("no-previewer")
                    .to_string_lossy()
                    .into_owned(),
            ),
            pages_auto: false,
            ..Settings::default()
        };
        let mut events: Vec<ProgressEvent> = Vec::new();
        run_books_with(
            &[
                request("epub", &deckle_kfx::fixtures::path("deckle-mini.epub")),
                request("comic", &comic),
            ],
            &RunTarget::Folder {
                path: out.to_string_lossy().into_owned(),
            },
            &settings,
            None,
            false,
            &mut |e| events.push(e),
        );
        let last = |id: &str| events.iter().rev().find(|e| e.id == id).unwrap().clone();
        let epub = last("epub");
        assert_eq!(epub.status, "done", "{:?}", epub.error);
        let comic = last("comic");
        assert_eq!(comic.status, "failed");
        assert_eq!(
            comic.error.unwrap(),
            needs_previewer_error(PREVIEWER_RUNS_HERE)
        );
    }

    #[test]
    fn a_fixed_layout_book_says_it_needs_previewer_and_where_it_cant_run_says_so() {
        assert_eq!(
            needs_previewer_error(true),
            format!(
                "previewer: fixed-layout books need Kindle Previewer, which is not installed; \
                 download it from {}",
                previewer::PREVIEWER_DOWNLOAD_URL
            )
        );
        assert_eq!(
            needs_previewer_error(false),
            "previewer: fixed-layout books need Kindle Previewer, which doesn't run on Linux"
        );
        // Any other error stays as it was.
        let mut other = RunReport {
            error: Some("convert: the book shows nothing".into()),
            ..Default::default()
        };
        explain_missing_previewer(&mut other, false);
        assert_eq!(other.error.unwrap(), "convert: the book shows nothing");
    }

    #[test]
    fn a_row_says_whether_the_book_is_fixed_layout() {
        let fixed = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/comic/fixed-layout-rtl.epub");
        assert!(book_row(&fixed).fixed_layout);
        assert!(!book_row(&deckle_kfx::fixtures::path("deckle-mini.epub")).fixed_layout);
        assert!(!book_row(&golden_kfx()).fixed_layout, "a KFX is sent as is");
    }

    fn keyed_state(dir: &Path, keys: deckle_digest::secret::MemoryKeyring) -> AppState {
        AppState {
            settings_file: dir.join("settings.json"),
            devices_file: dir.join("devices.json"),
            preload: Default::default(),
            preload_target: Default::default(),
            start_tab: "books",
            keys: Box::new(keys),
        }
    }

    fn settings_state(dir: &Path) -> AppState {
        keyed_state(dir, deckle_digest::secret::MemoryKeyring::default())
    }

    /// #26: a truncated settings.json shows as defaults with a note, and no save replaces it.
    #[test]
    fn a_damaged_settings_file_shows_defaults_and_is_never_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        let state = settings_state(dir.path());
        let file = &state.settings_file;
        let truncated = br#"{"llm_api_key":"sk-made-up","cde":"eb"#;
        std::fs::write(file, truncated).unwrap();

        let shown = get_settings_shown(&state);
        assert_eq!(shown.settings, Settings::default());
        let note = shown.damaged.expect("the damage is said");
        assert!(note.contains(&file.display().to_string()), "{note}");
        assert!(note.contains("settings.json.damaged-"), "{note}");

        let welcome_closed = Settings {
            welcome_seen: true,
            llm_api_key: "sk-new".into(),
            ..shown.settings.clone()
        };
        for e in [
            set_settings(&state, welcome_closed.clone()).unwrap_err(),
            set_settings_masked(&state, welcome_closed.clone()).unwrap_err(),
            set_settings_keeping_keys(&state, welcome_closed).unwrap_err(),
            set_illustrations_key(&state, "k".into()).unwrap_err(),
            set_illustrations_key_at(file, "k").unwrap_err(),
            get_settings(&state).unwrap_err(),
            load_settings_from(file).unwrap_err(),
        ] {
            assert!(e.contains(&file.display().to_string()), "{e}");
        }
        assert_eq!(std::fs::read(file).unwrap(), truncated);
        // Refused before the keychain is touched (#28), so a key never half-saves.
        use deckle_digest::secret::{ILLUSTRATIONS_KEY, LLM_KEY};
        assert_eq!(saved_key(&state, LLM_KEY), None);
        assert_eq!(saved_key(&state, ILLUSTRATIONS_KEY), None);
    }

    /// A key pasted into a field of another type: serde's message would quote it. The damage
    /// note names the line and column only, so the key never reaches the web app.
    #[test]
    fn a_key_in_a_damaged_settings_file_is_never_quoted() {
        let dir = tempfile::tempdir().unwrap();
        let state = settings_state(dir.path());
        let key = "sk-made-up-key-0001";
        std::fs::write(
            &state.settings_file,
            format!("{{\n  \"llm_api_key\": \"\",\n  \"xray\": \"{key}\"\n}}"),
        )
        .unwrap();
        let shown = get_settings_shown(&state);
        let note = shown.damaged.clone().expect("damaged");
        assert!(note.contains("line 3"), "{note}");
        let masked = serde_json::to_string(&get_settings_masked(&state)).unwrap();
        let errors = [
            set_settings(&state, Settings::default()).unwrap_err(),
            set_settings_masked(&state, Settings::default()).unwrap_err(),
            set_illustrations_key_at(&state.settings_file, "k").unwrap_err(),
            load_settings_from(&state.settings_file).unwrap_err(),
        ];
        for text in [note, masked].iter().chain(&errors) {
            assert!(!text.contains(key), "{text}");
        }
    }

    /// Damaged in a folder where no copy can be kept: every save is refused. Skipped as root.
    #[cfg(unix)]
    #[test]
    fn no_settings_save_when_no_copy_could_be_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ro = dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        let state = settings_state(&ro);
        let truncated = br#"{"llm_api_key":"sk-made-up","cde":"eb"#;
        std::fs::write(&state.settings_file, truncated).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(ro.join("probe"), b"").is_ok() {
            eprintln!("skipped: running as root");
            return;
        }
        assert!(get_settings_shown(&state).damaged.is_some());
        assert!(set_settings(&state, Settings::default()).is_err());
        assert!(set_illustrations_key_at(&state.settings_file, "k").is_err());
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(std::fs::read(&state.settings_file).unwrap(), truncated);
        assert_eq!(std::fs::read_dir(&ro).unwrap().count(), 1);
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_never_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        let state = settings_state(dir.path());
        // A folder where the file should be: there, but not readable as a file.
        std::fs::create_dir(&state.settings_file).unwrap();
        assert!(get_settings_shown(&state).damaged.is_some());
        assert!(set_settings(&state, Settings::default()).is_err());
        assert!(state.settings_file.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn settings_are_saved_0600_whatever_the_old_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let state = settings_state(dir.path());
        std::fs::write(&state.settings_file, b"{}").unwrap();
        std::fs::set_permissions(&state.settings_file, std::fs::Permissions::from_mode(0o644))
            .unwrap();
        set_settings(&state, Settings::default()).unwrap();
        let mode = std::fs::metadata(&state.settings_file)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(get_settings_shown(&state).damaged, None);
    }

    fn saved_key(state: &AppState, account: &str) -> Option<String> {
        use deckle_digest::secret::API_SERVICE;
        state
            .keys
            .get(API_SERVICE, account)
            .unwrap()
            .map(|k| k.to_string())
    }

    #[test]
    fn api_keys_are_kept_in_the_keychain_not_the_settings_file() {
        // #28: the file is readable by anything with the user's access to the config folder
        use deckle_digest::secret::{ILLUSTRATIONS_KEY, LLM_KEY, MemoryKeyring};
        let dir = tempfile::tempdir().unwrap();
        let state = keyed_state(dir.path(), MemoryKeyring::default());
        let s = Settings {
            llm_api_key: "sk-ant-x".into(),
            illustrations_api_key: "sk-image".into(),
            cde: "ebok".into(),
            ..Settings::default()
        };
        set_settings(&state, s).unwrap();
        let on_disk = load_settings_from(&state.settings_file).unwrap();
        assert_eq!(
            (
                on_disk.llm_api_key.as_str(),
                on_disk.illustrations_api_key.as_str()
            ),
            ("", "")
        );
        assert_eq!(on_disk.cde, "ebok");
        assert_eq!(saved_key(&state, LLM_KEY).as_deref(), Some("sk-ant-x"));
        assert_eq!(
            saved_key(&state, ILLUSTRATIONS_KEY).as_deref(),
            Some("sk-image")
        );
        // what the app runs with has them; what the window gets doesn't
        assert_eq!(get_settings(&state).unwrap().llm_api_key, "sk-ant-x");
        let shown = get_settings_masked(&state);
        assert_eq!(shown.settings.llm_api_key, MASKED_KEY);
        assert_eq!(shown.settings.illustrations_api_key, MASKED_KEY);
        // a save with the mask keeps the key; an empty one removes it
        let mut back = shown.settings.clone();
        back.illustrations_api_key = String::new();
        set_settings_keeping_keys(&state, back).unwrap();
        assert_eq!(saved_key(&state, LLM_KEY).as_deref(), Some("sk-ant-x"));
        assert_eq!(saved_key(&state, ILLUSTRATIONS_KEY), None);
    }

    #[test]
    fn a_key_left_in_an_older_settings_file_moves_into_the_keychain() {
        use deckle_digest::secret::{LLM_KEY, MemoryKeyring};
        let dir = tempfile::tempdir().unwrap();
        let state = keyed_state(dir.path(), MemoryKeyring::default());
        std::fs::write(
            &state.settings_file,
            br#"{"llm_api_key":"sk-ant-x","cde":"ebok"}"#,
        )
        .unwrap();
        assert_eq!(get_settings(&state).unwrap().llm_api_key, "sk-ant-x");
        assert_eq!(saved_key(&state, LLM_KEY).as_deref(), Some("sk-ant-x"));
        let on_disk = load_settings_from(&state.settings_file).unwrap();
        assert_eq!(on_disk.llm_api_key, "", "the file no longer holds it");
        assert_eq!(on_disk.cde, "ebok");
    }

    #[test]
    fn without_a_keychain_the_keys_stay_in_the_settings_file() {
        // Docker: no keychain, so the file (0600) is where they live, as before
        use deckle_digest::secret::MemoryKeyring;
        let dir = tempfile::tempdir().unwrap();
        let state = keyed_state(dir.path(), MemoryKeyring::unavailable());
        let s = Settings {
            llm_api_key: "sk-ant-x".into(),
            ..Settings::default()
        };
        set_settings(&state, s).unwrap();
        assert_eq!(
            load_settings_from(&state.settings_file)
                .unwrap()
                .llm_api_key,
            "sk-ant-x"
        );
        assert_eq!(get_settings(&state).unwrap().llm_api_key, "sk-ant-x");
        set_illustrations_key(&state, "k".into()).unwrap();
        assert_eq!(
            load_settings_from(&state.settings_file)
                .unwrap()
                .illustrations_api_key,
            "k"
        );
    }

    #[test]
    fn setting_the_image_key_leaves_the_ai_key_in_the_keychain() {
        use deckle_digest::secret::{ILLUSTRATIONS_KEY, LLM_KEY, MemoryKeyring};
        let dir = tempfile::tempdir().unwrap();
        let state = keyed_state(dir.path(), MemoryKeyring::default());
        let s = Settings {
            llm_api_key: "sk-ant-x".into(),
            ..Settings::default()
        };
        set_settings(&state, s).unwrap();
        set_illustrations_key(&state, " sk-image ".into()).unwrap();
        assert_eq!(
            saved_key(&state, ILLUSTRATIONS_KEY).as_deref(),
            Some("sk-image")
        );
        assert_eq!(saved_key(&state, LLM_KEY).as_deref(), Some("sk-ant-x"));
        // the mask the window shows changes nothing
        set_illustrations_key(&state, MASKED_KEY.into()).unwrap();
        assert_eq!(
            saved_key(&state, ILLUSTRATIONS_KEY).as_deref(),
            Some("sk-image")
        );
        assert_eq!(
            load_settings_from(&state.settings_file)
                .unwrap()
                .illustrations_api_key,
            ""
        );
    }

    #[test]
    fn the_desktop_may_choose_the_previewer_the_web_app_may_not() {
        use deckle_digest::secret::MemoryKeyring;
        let dir = tempfile::tempdir().unwrap();
        let state = keyed_state(dir.path(), MemoryKeyring::default());
        let s = Settings {
            previewer_path: Some("/Applications/Kindle Previewer 3.app".into()),
            ..Settings::default()
        };
        set_settings_keeping_keys(&state, s.clone()).unwrap();
        assert_eq!(
            get_settings(&state).unwrap().previewer_path,
            s.previewer_path
        );
        let other = Settings {
            previewer_path: Some("/tmp/evil".into()),
            ..Settings::default()
        };
        set_settings_masked(&state, other).unwrap();
        assert_eq!(
            get_settings(&state).unwrap().previewer_path,
            s.previewer_path
        );
    }

    fn golden_kfx() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/mini/deckle-mini-pdoc.golden.kfx")
    }

    #[test]
    fn a_kfx_lists_as_ready_with_its_own_cover() {
        let row = book_row(&golden_kfx());
        assert_eq!(row.mode, "ready");
        assert!(row.error.is_none());
        assert!(!row.title.is_empty());
        assert!(row.reason.contains("PDOC"));
        assert!(row.cover.unwrap().starts_with("data:image/jpeg;base64,"));
        let bad = tempfile::tempdir().unwrap();
        let junk = bad.path().join("junk.kfx");
        std::fs::write(&junk, b"nope").unwrap();
        assert_eq!(book_row(&junk).mode, "error");
    }

    #[test]
    fn a_kfx_is_sent_unchanged_under_its_own_name_without_previewer() {
        let out = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        let kfx = src.path().join("deckle-daily-2026-10-20.kfx");
        std::fs::copy(golden_kfx(), &kfx).unwrap();
        let settings = Settings {
            previewer_path: Some("/nonexistent/previewer".into()),
            ..Settings::default()
        };
        let mut events: Vec<ProgressEvent> = Vec::new();
        run_books_with(
            &[RunRequest {
                id: "k".into(),
                path: kfx.to_string_lossy().into_owned(),
                cde: Some("ebok".into()),
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            &RunTarget::Folder {
                path: out.path().to_string_lossy().into_owned(),
            },
            &settings,
            None,
            false,
            &mut |e| events.push(e),
        );
        let last = events.last().unwrap();
        assert_eq!(last.status, "done", "{:?}", last.error);
        assert_eq!(
            last.cde.as_deref(),
            Some("PDOC"),
            "the KFX's own type, not the override"
        );
        let sent = out.path().join("deckle-daily-2026-10-20.kfx");
        assert_eq!(std::fs::read(sent).unwrap(), std::fs::read(&kfx).unwrap());
    }

    /// A one-page CBZ with no `ComicInfo.xml`: it reads left to right by itself.
    fn ltr_cbz(path: &Path) -> PathBuf {
        use std::io::Write;
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 6)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut zw = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zw.start_file("1.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        zw.write_all(png.get_ref()).unwrap();
        zw.finish().unwrap();
        path.to_path_buf()
    }

    #[test]
    fn a_comics_reading_order_comes_from_settings_and_only_for_comics() {
        use deckle_comic::Direction;
        let tmp = tempfile::tempdir().unwrap();
        let cbz = ltr_cbz(&tmp.path().join("Night Train.cbz"));
        let epub = deckle_kfx::fixtures::path("deckle-mini.epub");
        let mut settings = Settings::default();
        assert_eq!(comic_direction(&settings, &cbz), None);
        for p in [&cbz, &epub] {
            settings
                .book_directions
                .insert(p.to_string_lossy().into_owned(), ReadingDirection::Rtl);
        }
        assert_eq!(
            comic_direction(&settings, &cbz),
            Some(Direction::RightToLeft)
        );
        // An EPUB keeps its own spine, whatever settings say.
        assert_eq!(comic_direction(&settings, &epub), None);

        // The row says how the comic reads by itself; not a comic: none.
        assert_eq!(book_row(&cbz).comic_rtl, Some(false));
        assert_eq!(book_row(&epub).comic_rtl, None);

        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            json["book_directions"][cbz.to_string_lossy().as_ref()],
            "rtl"
        );
        let back: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(back, settings);
    }

    #[test]
    fn a_comic_set_right_to_left_is_made_into_a_right_to_left_epub() {
        let tmp = tempfile::tempdir().unwrap();
        let cbz = ltr_cbz(&tmp.path().join("Night Train.cbz"));
        let (_dir, epub) = with_direction(&cbz, deckle_comic::Direction::RightToLeft).unwrap();
        assert_eq!(epub.file_name().unwrap(), "Night Train.epub");
        let info = inspect(&epub).unwrap();
        assert!(info.fixed_layout && info.right_to_left);

        // A page folder keeps its whole name, as the library names its EPUB.
        let pages = tmp.path().join("Vol. 2");
        std::fs::create_dir(&pages).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 6)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        std::fs::write(pages.join("1.png"), png.into_inner()).unwrap();
        let (_dir, epub) = with_direction(&pages, deckle_comic::Direction::LeftToRight).unwrap();
        assert_eq!(epub.file_name().unwrap(), "Vol. 2.epub");
        assert!(!inspect(&epub).unwrap().right_to_left);
    }

    #[test]
    #[cfg(unix)]
    fn a_comic_set_right_to_left_is_sent() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let cbz = ltr_cbz(&tmp.path().join("Night Train.cbz"));
        let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../deckle-core/tests/fake_previewer/ok.sh");
        let mut settings = Settings {
            previewer_path: Some(fake.to_string_lossy().into_owned()),
            pages_auto: false,
            ..Settings::default()
        };
        settings
            .book_directions
            .insert(cbz.to_string_lossy().into_owned(), ReadingDirection::Rtl);
        let mut events: Vec<ProgressEvent> = Vec::new();
        run_books_inner(
            &[RunRequest {
                id: "c1".into(),
                path: cbz.to_string_lossy().into_owned(),
                cde: None,
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            &RunTarget::Folder {
                path: out.path().to_string_lossy().into_owned(),
            },
            &settings,
            &mut |e| events.push(e),
        );
        let last = events.last().unwrap();
        assert_eq!(last.status, "done", "{:?}", last.error);
        let sent = PathBuf::from(last.delivered.as_deref().unwrap());
        assert!(sent.starts_with(out.path()), "{}", sent.display());
        assert!(
            sent.file_stem()
                .unwrap()
                .to_string_lossy()
                .contains("Night Train"),
            "{}",
            sent.display()
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_comic_that_wont_convert_in_its_set_order_fails_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let broken = tmp.path().join("Broken.cbz");
        std::fs::write(&broken, b"not a zip").unwrap();
        let mut settings = Settings::default();
        settings
            .book_directions
            .insert(broken.to_string_lossy().into_owned(), ReadingDirection::Rtl);
        let mut events: Vec<ProgressEvent> = Vec::new();
        run_books_inner(
            &[RunRequest {
                id: "c1".into(),
                path: broken.to_string_lossy().into_owned(),
                cde: None,
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            &RunTarget::Folder {
                path: tmp.path().to_string_lossy().into_owned(),
            },
            &settings,
            &mut |e| events.push(e),
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].status, "failed");
        assert!(events[0].error.is_some());
    }

    #[test]
    #[cfg(unix)]
    fn run_books_emits_stage_events_and_a_final_result_per_book() {
        let out = tempfile::tempdir().unwrap();
        let fake = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../deckle-core/tests/fake_previewer/ok.sh");
        let settings = Settings {
            previewer_path: Some(fake.to_string_lossy().into_owned()),
            pages_auto: false,
            ..Settings::default()
        };
        let mut events: Vec<ProgressEvent> = Vec::new();
        let target = RunTarget::Folder {
            path: out.path().to_string_lossy().into_owned(),
        };
        run_books_inner(
            &[RunRequest {
                id: "b1".into(),
                path: deckle_kfx::fixtures::path("deckle-mini.epub")
                    .to_string_lossy()
                    .into_owned(),
                cde: None,
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            &target,
            &settings,
            &mut |e| events.push(e),
        );
        let stages: Vec<String> = events.iter().filter_map(|e| e.stage.clone()).collect();
        assert_eq!(
            stages,
            ["inspect", "normalize", "convert", "repackage", "deliver"]
        );
        let last = events.last().unwrap();
        assert_eq!(last.id, "b1");
        assert_eq!(last.status, "done");
        assert!(
            last.delivered
                .as_deref()
                .unwrap()
                .ends_with("Deckle Mini Fixture.kfx")
        );
        assert!(last.error.is_none());
        assert_eq!(
            last.cde.as_deref(),
            Some("PDOC"),
            "folder target ships PDOC"
        );
        assert!(last.reason.as_deref().unwrap().contains("PDOC"));
        assert!(last.asin.as_deref().unwrap().ends_with("DECK"));
    }

    /// What `run_books` emitted, in order; `done` fires on `run-finished`.
    struct Recorded {
        events: std::sync::Mutex<Vec<(String, serde_json::Value)>>,
        done: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
    }

    impl Events for Recorded {
        fn emit(&self, event: &str, payload: serde_json::Value) {
            self.events
                .lock()
                .unwrap()
                .push((event.to_owned(), payload));
            if event == "run-finished"
                && let Some(tx) = self.done.lock().unwrap().take()
            {
                tx.send(()).unwrap();
            }
        }
    }

    #[test]
    fn run_books_emits_progress_then_finished() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let state = AppState {
            settings_file: dir.path().join("settings.json"),
            devices_file: dir.path().join("devices.json"),
            preload: Default::default(),
            preload_target: Default::default(),
            start_tab: "books",
            keys: Box::new(deckle_digest::secret::MemoryKeyring::default()),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let rec = Arc::new(Recorded {
            events: Default::default(),
            done: std::sync::Mutex::new(Some(tx)),
        });
        run_books(
            rec.clone(),
            &state,
            vec![RunRequest {
                id: "gone".into(),
                path: dir
                    .path()
                    .join("missing.epub")
                    .to_string_lossy()
                    .into_owned(),
                cde: None,
                asin: None,
                upgrade_of: None,
                cover: None,
                details: None,
            }],
            RunTarget::Folder {
                path: out.to_string_lossy().into_owned(),
            },
        )
        .unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(30))
            .expect("run-finished");
        let events = rec.events.lock().unwrap();
        let (last, progress) = events.split_last().unwrap();
        assert_eq!(*last, ("run-finished".to_owned(), serde_json::Value::Null));
        assert!(!progress.is_empty());
        assert!(progress.iter().all(|(name, _)| name == "book-progress"));
        let (_, result) = progress.last().unwrap();
        assert_eq!(result["id"], "gone");
        assert_eq!(result["status"], "failed");
        assert!(result["error"].is_string(), "{result}");
    }
}

#[cfg(test)]
mod remarkable_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A stand-in tablet: lists nothing, records each upload's body.
    fn tablet() -> (String, Arc<Mutex<Vec<Vec<u8>>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let uploads = Arc::new(Mutex::new(Vec::new()));
        let seen = uploads.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut r = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if r.read_line(&mut line).is_err() {
                    continue;
                }
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).is_err() || h == "\r\n" || h.is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; len];
                let _ = r.read_exact(&mut body);
                let (status, reply) = if line.starts_with("GET /documents/") {
                    ("200 OK", "[]")
                } else if line.starts_with("POST /upload") {
                    seen.lock().unwrap().push(body);
                    ("201 Created", "{}")
                } else {
                    ("404 Not Found", "")
                };
                let mut s = stream;
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        (base, uploads)
    }

    fn request(id: &str, path: &Path) -> RunRequest {
        RunRequest {
            id: id.into(),
            path: path.to_string_lossy().into_owned(),
            cde: None,
            asin: None,
            upgrade_of: None,
            cover: None,
            details: None,
        }
    }

    /// Send to reMarkable (fixed-layout spec §12.4): a comic goes as a PDF, a missing book
    /// fails, and with no tablet the book waits in the outbox.
    #[test]
    fn a_comic_goes_to_the_tablet_as_a_pdf_and_waits_when_none_answers() {
        let dir = tempfile::tempdir().unwrap();
        let img = image::RgbImage::from_pixel(600, 800, image::Rgb([200, 40, 40]));
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let cbz = dir.path().join("Ink.cbz");
        let mut zw = zip::ZipWriter::new(std::fs::File::create(&cbz).unwrap());
        zw.start_file("1.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        zw.write_all(png.get_ref()).unwrap();
        zw.finish().unwrap();
        let settings = Settings::default();
        let rm = deckle_digest::config::RemarkableConfig::default();
        let queue = deckle_core::queue::Queue::new(dir.path().join("outbox"));

        let (base, uploads) = tablet();
        let mut events = Vec::new();
        send_books_to_remarkable(
            &[
                request("comic", &cbz),
                request("gone", &dir.path().join("missing.epub")),
            ],
            &settings,
            &rm,
            &queue,
            Some(&base),
            &mut |e| events.push(e),
        );
        let finals: Vec<&ProgressEvent> = events.iter().filter(|e| e.status != "running").collect();
        assert_eq!(finals.len(), 2, "{events:?}");
        let comic = finals.iter().find(|e| e.id == "comic").unwrap();
        assert_eq!(comic.status, "done");
        assert_eq!(comic.delivered.as_deref(), Some("reMarkable: Ink.pdf"));
        let gone = finals.iter().find(|e| e.id == "gone").unwrap();
        assert_eq!(gone.status, "failed");
        let got = uploads.lock().unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].windows(5).any(|w| w == b"%PDF-"));
        assert!(queue.pending().is_empty(), "sent, so nothing waits");

        // No tablet: the book waits.
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let gone = format!("http://{}", free.local_addr().unwrap());
        drop(free);
        let mut events = Vec::new();
        send_books_to_remarkable(
            &[request("comic", &cbz)],
            &settings,
            &rm,
            &queue,
            Some(&gone),
            &mut |e| events.push(e),
        );
        let last = events.last().unwrap();
        assert_eq!(last.status, "done");
        assert_eq!(
            last.delivered.as_deref(),
            Some("Ink.pdf, waiting in the reMarkable's outbox")
        );
        assert_eq!(queue.pending().len(), 1);
    }
}
