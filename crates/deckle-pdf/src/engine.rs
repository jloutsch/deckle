// SPDX-License-Identifier: GPL-3.0-or-later
//! PDFium: finding the library, reading a document into [`Page`]s and cutting pictures out of a
//! rendered page (PDF spec §3).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::*;

use crate::PdfError;
use crate::layout::{Glyph, Mark, Page, Rect};

/// Points to pixels when a page is rendered for its pictures: 144 dpi, sharp on any Kindle.
const RENDER_SCALE: f32 = 2.0;

/// `DECKLE_PDFIUM`: the PDFium library file, or the folder it is in.
pub const ENV: &str = "DECKLE_PDFIUM";

/// The PDFium build `tools/fetch-pdfium.sh` pins (its `TAG`, with `/` as `-`).
pub const PINNED: &str = "chromium-8111";

/// Where `tools/fetch-pdfium.sh` keeps PDFium for every checkout on this machine:
/// `DECKLE_PDFIUM_CACHE`, else the user cache, then the pinned build and this platform.
fn cache_dir(var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let base = if let Some(c) = var("DECKLE_PDFIUM_CACHE") {
        c
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches/deckle/pdfium")
    } else if cfg!(windows) {
        var("LOCALAPPDATA")?.join("deckle").join("pdfium")
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))?
            .join("deckle/pdfium")
    };
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", "x86_64") => "mac-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "win-x64",
        _ => return None,
    };
    Some(base.join(PINNED).join(platform))
}

/// Where PDFium may be, in order: `DECKLE_PDFIUM`, beside the executable, the app bundle's
/// `Frameworks` (macOS), and in a development build the workspace's `target/pdfium`, where
/// `tools/fetch-pdfium.sh` puts it, then the machine's copy that script keeps, so a fresh
/// checkout or worktree needs no run of its own.
pub fn candidates() -> Vec<PathBuf> {
    let name = Pdfium::pdfium_platform_library_name();
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os(ENV).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        out.push(if p.is_dir() { p.join(&name) } else { p });
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        out.push(dir.join(&name));
        out.push(dir.join("../Frameworks").join(&name));
    }
    if cfg!(debug_assertions) {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pdfium");
        out.push(target.join("lib").join(&name));
        out.push(target.join("bin").join(&name));
        let now = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        // As the build saw it too: a test may run Deckle with a home folder of its own.
        let built = |k: &str| {
            match k {
                "DECKLE_PDFIUM_CACHE" => option_env!("DECKLE_PDFIUM_CACHE"),
                "HOME" => option_env!("HOME"),
                "LOCALAPPDATA" => option_env!("LOCALAPPDATA"),
                "XDG_CACHE_HOME" => option_env!("XDG_CACHE_HOME"),
                _ => None,
            }
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
        };
        for cache in [cache_dir(now), cache_dir(built)].into_iter().flatten() {
            for dir in ["lib", "bin"] {
                let p = cache.join(dir).join(&name);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

/// The process's PDFium, bound on first use: PDFium is initialised once per process.
pub fn pdfium() -> Result<&'static Pdfium, PdfError> {
    PDFIUM
        .get_or_init(|| {
            let tried = candidates();
            for path in tried.iter().filter(|p| p.is_file()) {
                if let Ok(bindings) = Pdfium::bind_to_library(path) {
                    return Ok(Pdfium::new(bindings));
                }
            }
            match Pdfium::bind_to_system_library() {
                Ok(bindings) => Ok(Pdfium::new(bindings)),
                Err(_) => Err(tried
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")),
            }
        })
        .as_ref()
        .map_err(|tried| PdfError::NoEngine(tried.clone()))
}

/// An open document and the pages it renders, kept for cutting pictures.
pub struct Document<'a> {
    doc: PdfDocument<'a>,
    /// The page last rendered for its pictures, with the scale it was rendered at
    /// ([`RENDER_SCALE`], or less for a huge page). One page only: figures are cut in page
    /// order, and each rendering can be up to 100 megapixels.
    rendered: Option<(usize, image::DynamicImage, f32)>,
}

/// Title and author from the document's info, when they look like a person wrote them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub title: Option<String>,
    pub author: Option<String>,
}

fn real(value: Option<PdfDocumentMetadataTag>) -> Option<String> {
    let v = value?.value().trim().to_owned();
    let lower = v.to_lowercase();
    let junk = v.is_empty()
        || lower == "untitled"
        || lower.starts_with("microsoft word - ")
        || [".doc", ".docx", ".pdf", ".indd", ".tex", ".dvi", ".qxd"]
            .iter()
            .any(|ext| lower.ends_with(ext));
    (!junk).then_some(v)
}

/// Fonts whose glyphs are mathematics.
fn math_font(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "cmmi", "cmsy", "cmex", "msam", "msbm", "math", "symbol", "stix", "euclid", "mt extra",
        "rsfs", "esint", "mthsy", "mtsy", "mtmi",
    ]
    .iter()
    .any(|m| n.contains(m))
}

impl<'a> Document<'a> {
    /// Open a generated proof without saving private edition content to disk.
    pub fn from_bytes(bytes: &'a [u8]) -> Result<Self, PdfError> {
        let doc = pdfium()?
            .load_pdf_from_byte_slice(bytes, None)
            .map_err(|e| PdfError::Unreadable(e.to_string()))?;
        Ok(Self {
            doc,
            rendered: None,
        })
    }

    pub fn open(pdfium: &'a Pdfium, path: &Path) -> Result<Self, PdfError> {
        let doc = pdfium.load_pdf_from_file(path, None).map_err(|e| match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                PdfError::Locked
            }
            e => PdfError::Unreadable(e.to_string()),
        })?;
        Ok(Document {
            doc,
            rendered: None,
        })
    }

    pub fn info(&self) -> Info {
        let m = self.doc.metadata();
        Info {
            title: real(m.get(PdfDocumentMetadataTagType::Title)),
            author: real(m.get(PdfDocumentMetadataTagType::Author)),
        }
    }

    /// The outline's top two levels, in order, with the page each bookmark opens. Bookmarks
    /// that open no page in this document are left out.
    pub fn outline(&self) -> Vec<Mark> {
        let page = |b: &PdfBookmark| {
            b.destination()
                .and_then(|d| d.page_index().ok())
                .or_else(|| {
                    let action = b.action()?;
                    let dest = action.as_local_destination_action()?.destination().ok()?;
                    dest.page_index().ok()
                })
                .map(|i| i as usize)
        };
        let mut out = Vec::new();
        let mut push = |level: u8, b: &PdfBookmark| {
            if let (Some(title), Some(page)) = (b.title(), page(b)) {
                out.push(Mark { level, title, page });
            }
        };
        let mut top = self.doc.bookmarks().root();
        // An outline can loop back on itself; no real book has this many chapters.
        for _ in 0..2000 {
            let Some(b) = top else { break };
            push(1, &b);
            for c in b.iter_direct_children().take(2000) {
                push(2, &c);
            }
            top = b.next_sibling();
        }
        out
    }

    /// Every page's glyphs, images and drawings.
    pub fn pages(&self) -> Result<Vec<Page>, PdfError> {
        let mut out = Vec::new();
        for page in self.doc.pages().iter() {
            out.push(read_page(&page).map_err(|e| PdfError::Unreadable(e.to_string()))?);
        }
        Ok(out)
    }

    /// How many pages the document has.
    pub fn page_count(&self) -> usize {
        self.doc.pages().len() as usize
    }

    /// Page `index` rendered whole, `height` pixels tall, on white: a scanned page as a picture
    /// (fixed-layout spec §9, phase 4b).
    pub fn render(&self, index: usize, height: u32) -> Result<image::DynamicImage, PdfError> {
        let err = |e: PdfiumError| PdfError::Unreadable(e.to_string());
        let page = self.doc.pages().get(index as PdfPageIndex).map_err(err)?;
        let (w, h) = (page.width().value, page.height().value);
        let wanted = height as f32 / h.abs().max(1.0);
        let scale = fitting_scale(w, h, wanted);
        let config = if scale < wanted {
            PdfRenderConfig::new().scale_page_by_factor(scale)
        } else {
            PdfRenderConfig::new().set_target_height(height as Pixels)
        }
        .set_clear_color(PdfColor::WHITE)
        .render_form_data(true);
        page.render_with_config(&config)
            .map_err(err)?
            .as_image()
            .map_err(err)
    }

    /// `rect` on page `index` as a PNG, rendered at [`RENDER_SCALE`] (less for a page too large
    /// for it).
    pub fn picture(&mut self, index: usize, rect: Rect) -> Result<Vec<u8>, PdfError> {
        let err = |e: PdfiumError| PdfError::Unreadable(e.to_string());
        if self.rendered.as_ref().is_none_or(|(at, ..)| *at != index) {
            // The last page's picture goes first, so only one is ever held.
            self.rendered = None;
            let page = self.doc.pages().get(index as PdfPageIndex).map_err(err)?;
            let scale = fitting_scale(page.width().value, page.height().value, RENDER_SCALE);
            let config = PdfRenderConfig::new()
                .scale_page_by_factor(scale)
                .set_clear_color(PdfColor::WHITE)
                .render_form_data(true);
            let image = page
                .render_with_config(&config)
                .map_err(err)?
                .as_image()
                .map_err(err)?;
            self.rendered = Some((index, image, scale));
        }
        let (_, image, scale) = self.rendered.as_ref().expect("rendered above");
        let px = |v: f32| (v.max(0.0) * scale).round() as u32;
        let x = px(rect.x0).min(image.width().saturating_sub(1));
        let y = px(rect.y0).min(image.height().saturating_sub(1));
        let w = px(rect.width()).clamp(1, image.width() - x);
        let h = px(rect.height()).clamp(1, image.height() - y);
        let mut png = Vec::new();
        image
            .crop_imm(x, y, w, h)
            .to_rgb8()
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| PdfError::Unreadable(e.to_string()))?;
        Ok(png)
    }
}

/// How much of a page's text is never drawn (render mode 3, or 7: clip only).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hidden {
    None,
    Some,
    All,
}

fn is_invisible(mode: PdfPageTextRenderMode) -> bool {
    matches!(
        mode,
        PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping
    )
}

/// Whether the page's text objects are all drawn, all invisible, or a mix.
fn hidden_text(page: &PdfPage) -> Hidden {
    let (mut drawn, mut invisible) = (false, false);
    for object in page.objects().iter() {
        if let Some(text) = object.as_text_object() {
            if is_invisible(text.render_mode()) {
                invisible = true;
            } else {
                drawn = true;
            }
        }
    }
    match (drawn, invisible) {
        (_, false) => Hidden::None,
        (false, true) => Hidden::All,
        (true, true) => Hidden::Some,
    }
}

/// The scale, at most `wanted`, at which a `w` × `h` point page renders within
/// [`MAX_PDF_RENDER_PIXELS`](deckle_limits::MAX_PDF_RENDER_PIXELS) (size-limits design): a page
/// too large for `wanted` renders smaller, not refused.
fn fitting_scale(w: f32, h: f32, wanted: f32) -> f32 {
    let max = deckle_limits::MAX_PDF_RENDER_PIXELS as f64;
    let (w, h) = (f64::from(w.abs().max(1.0)), f64::from(h.abs().max(1.0)));
    let pixels = |s: f64| (w * s).ceil() * (h * s).ceil();
    let mut s = f64::from(wanted);
    if pixels(s) > max {
        s = (max / (w * h)).sqrt();
        // Each side is rounded up to whole pixels: a thin page's short side most of all.
        while pixels(s) > max {
            s *= 0.9;
        }
    }
    s as f32
}

fn read_page(page: &PdfPage) -> Result<Page, PdfiumError> {
    let (width, height) = (page.width().value, page.height().value);
    let flip = |r: PdfRect| Rect {
        x0: r.left().value,
        y0: height - r.top().value,
        x1: r.right().value,
        y1: height - r.bottom().value,
    };
    let hidden = hidden_text(page);
    let mut glyphs: Vec<Glyph> = Vec::new();
    // Whitespace (often generated by PDFium, with no box) only marks a space before what follows.
    let mut space = false;
    let text = page.text()?;
    for ch in text.chars().iter() {
        let Some(raw) = ch.unicode_char() else {
            continue;
        };
        // PDFium reports a hyphen it takes for a line-end break as U+0002; it was drawn as a
        // hyphen, and whether it stays is the layout's call. Only U+00AD is soft for certain.
        let line_end_hyphen = raw == '\u{2}' || ch.is_hyphen().unwrap_or(false);
        let c = if line_end_hyphen { '-' } else { raw };
        if c.is_whitespace() || (c.is_control() && !line_end_hyphen) {
            space = true;
            continue;
        }
        // Text that's never drawn (an OCR layer laid over a scanned page) isn't part of the
        // page anyone reads: leaving it out lets a scan be seen as one. Asked per character
        // only on a page that mixes drawn and undrawn text; the lookup is slow.
        if hidden == Hidden::All
            || (hidden == Hidden::Some && ch.render_mode().is_ok_and(is_invisible))
        {
            continue;
        }
        // Rotated text (a chart's axis label, a margin note) stays out of the flow.
        if ch
            .angle_degrees()
            .is_ok_and(|a| a.abs() > 1.0 && (a - 360.0).abs() > 1.0)
        {
            continue;
        }
        let Ok(bounds) = ch.loose_bounds() else {
            continue;
        };
        let name = ch.font_name();
        let weight = ch.font_weight();
        let r = flip(bounds);
        glyphs.push(Glyph {
            c,
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            size: ch.scaled_font_size().value,
            bold: name.contains("Bold")
                || name.contains("Black")
                || name.contains("Heavy")
                || matches!(
                    weight,
                    Some(
                        PdfFontWeight::Weight600
                            | PdfFontWeight::Weight700Bold
                            | PdfFontWeight::Weight800
                            | PdfFontWeight::Weight900
                    )
                ),
            italic: ch.font_is_italic() || name.contains("Italic") || name.contains("Oblique"),
            math: math_font(&name),
            soft_hyphen: raw == '\u{ad}',
            space_before: std::mem::take(&mut space),
        });
    }
    let mut images = Vec::new();
    let mut paths = Vec::new();
    for object in page.objects().iter() {
        let Ok(bounds) = object.bounds() else {
            continue;
        };
        let r = flip(bounds.to_rect());
        match object.object_type() {
            PdfPageObjectType::Image => images.push(r),
            PdfPageObjectType::Path
            | PdfPageObjectType::Shading
            | PdfPageObjectType::XObjectForm => paths.push(r),
            _ => {}
        }
    }
    Ok(Page {
        // The layout's gutter and channel tables have a row a point across the page: held to
        // the PDF specification's largest page, whatever the MediaBox says.
        width: width.clamp(0.0, deckle_limits::MAX_PDF_PAGE_POINTS),
        height,
        glyphs,
        images,
        paths,
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_shared_copy_is_the_build_the_script_pins() {
        let script = include_str!("../../../tools/fetch-pdfium.sh");
        let tag = script
            .lines()
            .find_map(|l| l.strip_prefix("TAG=\""))
            .and_then(|t| t.strip_suffix('"'))
            .expect("TAG in tools/fetch-pdfium.sh");
        assert_eq!(super::PINNED, tag.replace('/', "-"));
    }

    use super::{Document, Rect, fitting_scale, math_font, pdfium};

    #[test]
    fn only_the_page_being_cut_stays_rendered() {
        // Figures come in page order, so one rendered page is kept at a time, not one a page
        // (each up to 100 megapixels).
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf/book.pdf");
        let pdfium = pdfium().expect("run tools/fetch-pdfium.sh first");
        let mut doc = Document::open(pdfium, &path).unwrap();
        assert!(doc.page_count() >= 2, "{}", doc.page_count());
        let rect = Rect {
            x0: 10.0,
            y0: 10.0,
            x1: 60.0,
            y1: 40.0,
        };
        for page in [0, 0, 1] {
            doc.picture(page, rect).unwrap();
            assert_eq!(doc.rendered.iter().count(), 1, "after page {page}");
        }
        // A page cut again after another is rendered again, the same.
        let again = doc.picture(1, rect).unwrap();
        assert_eq!(again, doc.picture(1, rect).unwrap());
        assert_eq!(doc.rendered.iter().count(), 1);
    }

    #[test]
    fn a_page_renders_within_the_pixel_limit() {
        let px = |w: f64, h: f64, s: f32| (w * f64::from(s)).ceil() * (h * f64::from(s)).ceil();
        // A letter page at 2× is far inside: the wanted scale stands.
        assert_eq!(fitting_scale(612.0, 792.0, 2.0), 2.0);
        // The largest page the PDF specification allows, and a hostile MediaBox.
        for (w, h) in [(14_400.0, 14_400.0), (2_147_484_260.0, 792.0), (1.0, 1e12)] {
            let s = fitting_scale(w as f32, h as f32, 2.0);
            assert!(s < 2.0 && s > 0.0, "{w}×{h}: {s}");
            assert!(
                px(w, h, s) <= deckle_limits::MAX_PDF_RENDER_PIXELS as f64,
                "{w}×{h}"
            );
        }
        // No size, or a negative one, renders as the wanted scale.
        assert_eq!(fitting_scale(0.0, -5.0, 2.0), 2.0);
    }

    #[test]
    fn math_fonts_by_name() {
        for name in [
            "CMMI10",
            "ABCDEF+AdvMacMthSyN",
            "MTSY",
            "MTMI",
            "MathPi-One",
            "STIX",
        ] {
            assert!(math_font(name), "{name}");
        }
        // Computer Modern's typewriter text, Times: not math.
        for name in ["CMTEX10", "CMTT10", "Times-Roman"] {
            assert!(!math_font(name), "{name}");
        }
    }
}
