// SPDX-License-Identifier: GPL-3.0-only
//! An EPUB as Calibre 9.18 hands it to kfxgen, from the file alone (phase 2 plan, Task 11).
//!
//! [`read_book`] runs phase 2's steps in Calibre's order: the package and Calibre's view of it
//! ([`crate::epub`]); each spine file parsed and its chapters marked
//! ([`crate::dom::mark_chapters`]), the contents made from them when the book has none
//! ([`crate::dom::generated_toc`], `structure.py` `DetectStructure`); then, file by file in
//! spine order, `<body>`'s style set ([`css::prepare_body`]), the first cascade over the file's
//! stylesheets ([`css::cascade`]), kfxgen's `data-kfxgen-*` marks (`convert::marks`, which its
//! plugin's `specialize_css_for_output` makes there) and the flattener ([`css::flatten`], one
//! [`ClassNamer`] for the book); and last `RemoveFakeMargins` over the whole book
//! ([`css::remove_fake_margins`]).
//! What it gives is what kfxgen's `convert_oeb_to_kfx` receives, checked against dumps taken
//! inside a kfxgen conversion (`tests/it/book.rs`, `tests/it/corpus_cascade.rs`).
//!
//! Hostile input: the archive is read through [`EpubReader`], whose entries are capped one by
//! one and together when it is opened; each file's tree, stylesheets and cascades through the
//! limits of [`crate::dom`] and [`crate::css`], and the styles of the whole book by
//! [`deckle_limits::MAX_BOOK_CASCADE_DECLS`] in the [`ClassNamer`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use deckle_kfx::epub_zip::{EpubReader, InspectError, join, percent_decode};
use deckle_limits::{MAX_BOOK_DOM_NODES, XmlError};

use crate::cancel;
use crate::convert::marks;
use crate::css::{
    self, Budget, ClassNamer, DEFAULT_PROFILE, Decls, Flat, Origin, Profile, Rule, Sheet, Styles,
    cascade, flatten, media_ok, parse_sheet_in, prepare_body, remove_fake_margins,
};
use crate::dom::{self, Dom, SVG_NS, XHTML_NS, generated_toc, mark_chapters};
use crate::epub::package::{abshref, urlnormalize};
use crate::epub::{self, OEB_STYLES, Oeb, Package, oeb_view, read_package};

/// A book as kfxgen receives it from Calibre.
#[derive(Debug, Clone)]
pub struct Book {
    /// The package files as written.
    pub package: Package,
    /// Calibre's book view. When the book has no contents file, `toc` holds the contents
    /// Calibre makes from its chapters and links.
    pub oeb: Oeb,
    /// The spine files in spine order.
    pub files: Vec<File>,
    /// The `@font-face` rules of each spine file, in spine order, as kfxgen's `Stylizer`
    /// reports them (`font_table.py` `build_font_table` collects them so; it drops the
    /// repeats).
    pub font_face: Vec<Decls>,
    /// The units of [`deckle_limits::MAX_CASCADE_DECLS`] the book's files used together,
    /// counted against [`deckle_limits::MAX_BOOK_CASCADE_DECLS`] ([`ClassNamer::units`]).
    pub style_units: usize,
}

/// A spine file after Calibre's flattener.
#[derive(Debug, Clone)]
pub struct File {
    /// Its href from the book's root, as Calibre's manifest writes it.
    pub href: String,
    /// Its tree as kfxgen's `Stylizer` reads it: chapter marks, contents ids and kfxgen's
    /// `data-kfxgen-*` marks in, styles moved into classes, `<style>` and stylesheet links gone.
    pub dom: Dom,
    /// The styles kfxgen's `Stylizer` gives its elements.
    pub flat: Flat,
    /// The rules of the first cascade, `html.css`'s first, as Calibre applied them: the only
    /// place the book's own CSS is still seen (`rules/NNN.json` in the dumps).
    pub first_pass_rules: Vec<Rule>,
}

impl File {
    /// The style values of the file's elements, as Calibre's `Style` gives them.
    pub fn styles<'a>(&'a self, profile: &'a Profile) -> Styles<'a> {
        Styles::new(&self.dom, &self.flat, profile)
    }
}

/// Why a book could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(std::io::Error),
    /// Not an EPUB Deckle can open, or a file it names is not in it.
    #[error(transparent)]
    Zip(InspectError),
    /// The OPF is not XML Deckle will read: refused for its depth or entities, or not
    /// well-formed.
    #[error("{file}: {source}")]
    Xml { file: String, source: XmlError },
    /// The OPF is not UTF-8.
    #[error("{file} is not UTF-8")]
    Encoding { file: String },
    /// The package is one Calibre refuses: an OPF in a foreign namespace, DTBook content, or
    /// no usable spine entry.
    #[error("{0}")]
    Package(String),
    /// A limit passed: the archive's size, a file's tree, its stylesheets or its styles, or
    /// the styles of the whole book. `what` says which, and in which file.
    #[error("{what}")]
    TooLarge { what: String },
    #[error(
        "EPUB is DRM-protected (META-INF/encryption.xml); only DRM-free books can be converted"
    )]
    Drm,
    /// A style value Calibre has no default for was asked of an element that has none
    /// ([`Styles::inherited`], [`Styles::computed`]).
    #[error("CSS property {prop} has no value and no default")]
    NoDefault { prop: String },
    /// The conversion's deadline passed ([`crate::cancel`]).
    #[error("this book took too long to convert")]
    TimedOut,
}

impl From<cancel::TimedOut> for Error {
    fn from(_: cancel::TimedOut) -> Error {
        Error::TimedOut
    }
}

impl From<InspectError> for Error {
    fn from(e: InspectError) -> Error {
        match e {
            InspectError::Drm => Error::Drm,
            InspectError::Io(e) => Error::Io(e),
            InspectError::TooLarge(_) | InspectError::EntryTooLarge(_) => Error::TooLarge {
                what: e.to_string(),
            },
            e => Error::Zip(e),
        }
    }
}

impl From<epub::Error> for Error {
    fn from(e: epub::Error) -> Error {
        match e {
            epub::Error::Zip(e) => e.into(),
            epub::Error::Xml { file, source } => Error::Xml { file, source },
            epub::Error::Package(why) => Error::Package(why),
            epub::Error::TooLarge(what) => Error::TooLarge { what },
            epub::Error::TimedOut => Error::TimedOut,
        }
    }
}

/// A style error with no file named: [`css::Error::NoDefault`] is [`Error::NoDefault`], a
/// limit [`Error::TooLarge`].
impl From<css::Error> for Error {
    fn from(e: css::Error) -> Error {
        match e {
            // The deadline stops the selector matching as its limit does.
            _ if cancel::passed() => Error::TimedOut,
            css::Error::NoDefault { prop } => Error::NoDefault { prop },
            e => Error::TooLarge {
                what: e.to_string(),
            },
        }
    }
}

/// A limit a file's styles passed, the file named; [`Error::TimedOut`] when the deadline
/// passed, which stops the selector matching as its limit does.
fn too_large_in(href: &str, e: impl std::fmt::Display) -> Error {
    if cancel::passed() {
        return Error::TimedOut;
    }
    Error::TooLarge {
        what: format!("{href}: {e}"),
    }
}

/// A [`flatten`] error in the file `href`: named, unless the book's limit was passed, which no
/// one file is to blame for.
fn flatten_error(href: &str, e: css::Error) -> Error {
    match e {
        css::Error::BookCascade(_) | css::Error::BookSelectors(_) => Error::from(e),
        e => too_large_in(href, e),
    }
}

/// The book at `path` as kfxgen receives it from Calibre 9.18.
pub fn read_book(path: &Path) -> Result<Book, Error> {
    let mut zip = EpubReader::open(path)?;
    let package = read_package(&mut zip).map_err(|e| match e {
        // `read_package` reads the OPF as UTF-8 text (the nav and NCX it reads as missing).
        // A checksum that fails is the same kind of error: the bytes say which it is.
        epub::Error::Zip(InspectError::Io(io))
            if io.kind() == std::io::ErrorKind::InvalidData
                && zip
                    .read_bytes(&zip.opf_path.clone())
                    .is_ok_and(|b| std::str::from_utf8(&b).is_err()) =>
        {
            Error::Encoding {
                file: zip.opf_path.clone(),
            }
        }
        e => e.into(),
    })?;
    let mut oeb = oeb_view(&package, &mut zip)?;
    let css_items = stylesheets(&package);
    let mut linked = LinkedSheets::default();

    // `parse_html`, then `DetectStructure`: marks in every file, then the contents.
    let mut doms = Vec::with_capacity(oeb.spine.len());
    let mut nodes = 0usize;
    for s in &oeb.spine {
        cancel::check_now()?;
        let bytes = zip.read_bytes(&percent_decode(&s.href))?;
        epub::check_size(&s.href, bytes.len())?;
        let mut dom = dom::parse(&bytes).map_err(|e| match e {
            dom::Error::TimedOut => Error::TimedOut,
            e => too_large_in(&s.href, e),
        })?;
        drop(bytes);
        // Every tree is held until the book is styled.
        nodes = nodes.saturating_add(dom.held());
        if nodes > MAX_BOOK_DOM_NODES {
            return Err(Error::TooLarge {
                what: format!(
                    "this book's files hold more than {MAX_BOOK_DOM_NODES} nodes and attributes"
                ),
            });
        }
        mark_chapters(&mut dom);
        doms.push(dom);
    }
    if oeb.auto_generated_toc {
        let mut files: Vec<(&str, bool, &mut Dom)> = oeb
            .spine
            .iter()
            .zip(doms.iter_mut())
            .map(|(s, d)| (s.href.as_str(), s.linear, d))
            .collect();
        oeb.toc = generated_toc(&mut files);
    }

    // `CSSFlattener`: each file in spine order, one namer for the book.
    let mut namer = ClassNamer::default();
    let mut files = Vec::with_capacity(doms.len());
    let mut font_face = Vec::new();
    for (s, mut dom) in oeb.spine.iter().zip(doms) {
        cancel::check_now()?;
        let href = &s.href;
        prepare_body(&mut dom);
        let sheets = file_sheets(&mut zip, &css_items, &mut linked, href, &dom)?;
        let mut first =
            cascade(&mut dom, href, sheets, &DEFAULT_PROFILE).map_err(|e| too_large_in(href, e))?;
        // kfxgen's `specialize_css_for_output`, which Calibre calls just before flattening.
        marks::mark(&mut dom, &mut first).map_err(|e| too_large_in(href, e))?;
        // `flatten` takes the first cascade whole and keeps neither.
        let first_pass_rules = std::mem::take(&mut first.rules);
        // Both stay until the book is done.
        namer.charge_kept(&first_pass_rules, &first.font_face)?;
        font_face.append(&mut first.font_face);
        let flat = flatten(&mut dom, href, first, &mut namer, &DEFAULT_PROFILE)
            .map_err(|e| flatten_error(href, e))?;
        files.push(File {
            href: href.clone(),
            dom,
            flat,
            first_pass_rules,
        });
    }
    // The kept sheets (up to `MAX_LINKED_SHEET_BYTES`) are not needed past the last file.
    drop(linked);
    let mut docs: Vec<(&Dom, &mut Flat)> =
        files.iter_mut().map(|f| (&f.dom, &mut f.flat)).collect();
    remove_fake_margins(&mut namer, &mut docs);
    // A deadline that passed in a step that reads every error as the same failure.
    cancel::check_now()?;

    Ok(Book {
        package,
        oeb,
        files,
        font_face,
        style_units: namer.units(),
    })
}

/// The bytes of the file `href` (from the book's root, as [`Oeb`]'s manifest writes it) of the
/// book at `path`, read through the archive's limits.
pub fn manifest_bytes(path: &Path, href: &str) -> Result<Vec<u8>, Error> {
    let mut zip = EpubReader::open(path)?;
    Ok(zip.read_bytes(&percent_decode(href))?)
}

/// The book's stylesheets as paths from the EPUB root, the ones a file's links and imports
/// may name: the manifest items Calibre's manifest holds as CSS, their media type lower-cased
/// or guessed from the extension when empty (`reader.py` `_manifest_from_opf`, `base.py`
/// `OEB_STYLES`).
pub fn stylesheets(pkg: &Package) -> HashSet<String> {
    let opf_dir = pkg.opf_path.rsplit_once('/').map_or("", |(d, _)| d);
    pkg.manifest
        .iter()
        .filter(|i| epub::is_stylesheet(&i.href, &i.media_type))
        .map(|i| join(opf_dir, &percent_decode(&i.href)))
        .collect()
}

#[cfg(test)]
thread_local! {
    /// The linked stylesheets [`file_sheets`] has parsed on this thread.
    static SHEET_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The most heap bytes the sheets [`LinkedSheets`] keeps may hold ([`heap_bytes`]): past it a
/// sheet is read for each file that links it, as before, so a book holds at most this much more.
const MAX_LINKED_SHEET_BYTES: usize = 64 * 1024 * 1024;

/// The linked stylesheets a book's files have read, by their path from the EPUB root
/// ([`file_sheets`]): each as read with its first rule index 0 and its own `@page` rules dropped,
/// with the rules and declaration units reading it charged. Sheets are kept until they hold
/// [`MAX_LINKED_SHEET_BYTES`]; the rest are read for each file.
#[derive(Default)]
pub struct LinkedSheets {
    sheets: HashMap<String, (Sheet, (usize, usize))>,
    /// The [`heap_bytes`] of the kept sheets.
    held: usize,
}

/// A spine file's stylesheets in Calibre's order (`stylizer.py` `Stylizer.__init__`): each
/// `<style>` and `<link rel=stylesheet>` in document order, with their imports. A linked
/// sheet's own `@page` rules are dropped, not those inside an `@media` (`base.py`
/// `_parse_css`); its URLs and those in a
/// `<style>` are made book-absolute (`flatcss.py` `CSSFlattener.__call__`, `replaceUrls`).
/// `css_items` are the book's stylesheets ([`stylesheets`]); a link or import to anything
/// else is skipped. A stylesheet is decoded as Calibre decodes it (`OEBBook.decode`). The
/// file's sheets share one budget: [`deckle_limits::MAX_STYLE_RULES`] and
/// [`deckle_limits::MAX_STYLE_DECLS`] hold for all of them together, charged as they are read.
///
/// `linked` holds linked sheets the book's earlier files read: one in it is not read
/// again, but charged to this file what reading it charged, with its rule indexes moved to
/// follow the file's sheets before it. One that would pass the limits is read again, so it is
/// refused as reading it would refuse it.
pub fn file_sheets(
    zip: &mut EpubReader,
    css_items: &HashSet<String>,
    linked: &mut LinkedSheets,
    href: &str,
    dom: &Dom,
) -> Result<Vec<Sheet>, Error> {
    // The first read error, kept while the import callback can only answer "none".
    let failed: RefCell<Option<InspectError>> = RefCell::new(None);
    // Calibre keeps hrefs quoted (`My%20Book/a.css`) and looks a sheet up by its quoted,
    // book-absolute href; `css_items` and the archive's names are unquoted.
    let mut read_css = |quoted: &str| -> Option<String> {
        let path = percent_decode(quoted);
        if failed.borrow().is_some() || !css_items.contains(&path) {
            return None;
        }
        match zip.read_bytes(&path) {
            Ok(bytes) => Some(dom::decode(&bytes)),
            Err(InspectError::MissingFile(_)) => None,
            Err(e) => {
                *failed.borrow_mut() = Some(e);
                None
            }
        }
    };
    let budget = Budget::default();
    let mut sheets = Vec::new();
    // Calibre's rule index runs on across the file's sheets.
    let mut next = 0;
    for n in dom.descendants() {
        // `elem.tag in (XHTML('style'), SVG('style'))`, `elem.tag == XHTML('link')`.
        let sheet = match (dom.tag(n), dom.namespace(n)) {
            ("style", Some(XHTML_NS | SVG_NS)) => {
                // `elem.get('type', CSS_MIME) in OEB_STYLES`, as written.
                if dom
                    .attr(n, "type")
                    .is_some_and(|t| !OEB_STYLES.contains(&t))
                    || !media_ok(dom.attr(n, "media").unwrap_or(""))
                {
                    continue;
                }
                let mut text = dom.text(n).to_owned();
                for &c in dom.children(n) {
                    for t in [dom.text(c), dom.tail(c)] {
                        if !t.is_empty() {
                            text.push_str("\n\n");
                            text.push_str(t);
                        }
                    }
                }
                if text.is_empty() {
                    continue;
                }
                // `ihref = item.abshref(rule.href)`.
                let mut import = |h: &str| read_css(&abshref(href, h));
                parse_sheet_in(&budget, &text, Origin::Book, href, next, &mut import)
            }
            ("link", Some(XHTML_NS)) => {
                let Some(link) = dom.attr(n, "href").filter(|h| !h.is_empty()) else {
                    continue;
                };
                if !dom
                    .attr(n, "rel")
                    .unwrap_or("stylesheet")
                    .eq_ignore_ascii_case("stylesheet")
                    || !OEB_STYLES.contains(
                        &dom.attr(n, "type")
                            .unwrap_or("text/css")
                            .to_lowercase()
                            .as_str(),
                    )
                    || !media_ok(dom.attr(n, "media").unwrap_or(""))
                {
                    continue;
                }
                // `path = item.abshref(urlnormalize(href))`.
                let path = abshref(href, &urlnormalize(link));
                if let Some((sheet, (rules, decls))) = linked.sheets.get(&path)
                    && budget.has_room(*rules, *decls)
                {
                    budget.charge(*rules, *decls);
                    Ok(reindexed(sheet, next))
                } else {
                    let Some(text) = read_css(&path) else {
                        continue;
                    };
                    let mut import = |h: &str| read_css(&abshref(&path, h));
                    #[cfg(test)]
                    SHEET_PARSES.with(|c| c.set(c.get() + 1));
                    let before = budget.spent();
                    let parsed =
                        parse_sheet_in(&budget, &text, Origin::Book, &path, 0, &mut import);
                    parsed.map(|mut sheet| {
                        // `_parse_css` deletes the `@page` rules at the top of the sheet.
                        sheet.page.retain(|p| p.nested);
                        // A sheet whose import could not be read is not kept: the book stops.
                        let held = linked.held.saturating_add(heap_bytes(&sheet));
                        if failed.borrow().is_none() && held <= MAX_LINKED_SHEET_BYTES {
                            let after = budget.spent();
                            let charged = (
                                after.0.saturating_sub(before.0),
                                after.1.saturating_sub(before.1),
                            );
                            let sheet_at = reindexed(&sheet, next);
                            linked.held = held;
                            linked.sheets.insert(path, (sheet, charged));
                            sheet_at
                        } else {
                            // Not kept: its own rules are moved, not copied, so a large sheet
                            // is not held twice.
                            reindex(&mut sheet, next);
                            sheet
                        }
                    })
                }
            }
            _ => continue,
        };
        if let Some(e) = failed.take() {
            return Err(e.into());
        }
        let sheet = sheet.map_err(|e| too_large_in(href, e))?;
        next = sheet.next_index;
        sheets.push(sheet);
    }
    Ok(sheets)
}

/// About the heap bytes `sheet` holds: each allocation's capacity rounded up to 16 bytes, as
/// allocators round them, and the declarations the selectors of a list share counted once. A
/// sheet's text is not held once read: parsed, it can take 25 times its bytes.
fn heap_bytes(sheet: &Sheet) -> usize {
    let round = |n: usize| n.next_multiple_of(16);
    let decls = |d: &Decls| {
        let strings: usize = (d.iter())
            .map(|(k, v)| round(k.capacity()) + round(v.value.capacity()))
            .sum();
        round(d.capacity() * size_of::<(String, css::Decl)>()) + strings
    };
    let mut seen = HashSet::new();
    let rules: usize = (sheet.rules.iter())
        .map(|r| {
            // An `Arc`'s two counts, then the `Vec`.
            let shared = if seen.insert(Arc::as_ptr(&r.decls)) {
                round(2 * size_of::<usize>() + size_of::<Decls>()) + decls(&r.decls)
            } else {
                0
            };
            round(r.selector.capacity()) + shared
        })
        .sum();
    let font_face: usize = sheet.font_face.iter().map(decls).sum();
    let page: usize = sheet.page.iter().map(|p| decls(&p.decls)).sum();
    round(sheet.rules.capacity() * size_of::<Rule>())
        + rules
        + round(sheet.font_face.capacity() * size_of::<Decls>())
        + font_face
        + round(sheet.page.capacity() * size_of::<css::PageRule>())
        + page
}

/// [`reindexed`] in place, for a sheet that is not kept.
fn reindex(sheet: &mut Sheet, first: u32) {
    for r in &mut sheet.rules {
        r.index = first.saturating_add(r.index);
    }
    sheet.next_index = first.saturating_add(sheet.next_index);
}

/// `sheet`, read with its first rule index 0, as read with `first`: each index counted on from
/// `first` as the parser counts it, stopping at `u32::MAX`. Its rules are copied, their
/// declarations shared.
fn reindexed(sheet: &Sheet, first: u32) -> Sheet {
    Sheet {
        rules: (sheet.rules.iter())
            .map(|r| Rule {
                index: first.saturating_add(r.index),
                ..r.clone()
            })
            .collect(),
        font_face: sheet.font_face.clone(),
        page: sheet.page.clone(),
        next_index: first.saturating_add(sheet.next_index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Past a book's limit no one file is to blame; past a file's, the file is named.
    #[test]
    fn a_book_limit_in_flatten_names_no_file() {
        let what = |e| match flatten_error("c.xhtml", e) {
            Error::TooLarge { what } => what,
            other => panic!("{other:?}"),
        };
        let book = css::Error::BookCascade(1).to_string();
        assert_eq!(what(css::Error::BookCascade(1)), book);
        let book = css::Error::BookSelectors(1).to_string();
        assert_eq!(what(css::Error::BookSelectors(1)), book);
        let file = format!("c.xhtml: {}", css::Error::Cascade(1));
        assert_eq!(what(css::Error::Cascade(1)), file);
    }

    /// The deadline stops the selector matching as its limit does: a file's style error after
    /// a check saw it pass is the deadline's.
    #[test]
    fn matching_stopped_by_the_deadline_is_timed_out() {
        use std::time::{Duration, Instant};
        let css: String = (0..50_000)
            .map(|i| format!("q{i} span {{ color: red }}\n"))
            .collect();
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{}</body></html>"#,
            "<p><span>x</span></p>".repeat(2_000)
        );
        let mut dom = dom::parse(page.as_bytes()).unwrap();
        prepare_body(&mut dom);
        let sheet = css::parse_sheet(&css, Origin::Book, "s.css", 0, &mut |_| None).unwrap();
        let start = Instant::now();
        let got = cancel::with_deadline(Duration::from_millis(50), || {
            cascade(&mut dom, "a.xhtml", vec![sheet], &DEFAULT_PROFILE)
                .map(drop)
                .map_err(|e| too_large_in("a.xhtml", e))
        });
        assert!(matches!(got, Err(Error::TimedOut)), "{got:?}");
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    /// A book of three files linking `css/a.css` (which imports `b.css` and holds an `@page`
    /// rule): `text/one.xhtml` as `../css/a.css`, `two.xhtml` as `css/a.css` after a `<style>`,
    /// and `text/three.xhtml` twice, a `<style>` between, so the second link's rules must
    /// outrank the `<style>`'s.
    fn three_files_linking_one_sheet(dir: &Path) -> std::path::PathBuf {
        let a = "@import \"b.css\";\n@page { margin: 1em }\n\
                 p { color: red; margin-top: 2em }\n.x { font-weight: bold }\n\
                 span { text-indent: 1em }\n";
        let b = "p { font-family: serif; color: green }\n";
        let link =
            |href: &str| format!(r#"<link href="{href}" rel="stylesheet" type="text/css"/>"#);
        let style = "<style>p { color: blue; margin-top: 3em }</style>";
        let page = |head: String| {
            format!(
                r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{head}</head><body><p>One</p><p class="x">Two <span>s</span></p></body></html>"#
            )
        };
        let one = page(link("../css/a.css"));
        let two = page(format!("{style}{}", link("css/a.css")));
        let three = page(format!(
            "{}{style}{}",
            link("../css/a.css"),
            link("../css/a.css")
        ));
        let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="one" href="text/one.xhtml" media-type="application/xhtml+xml"/><item id="two" href="two.xhtml" media-type="application/xhtml+xml"/><item id="three" href="text/three.xhtml" media-type="application/xhtml+xml"/><item id="a" href="css/a.css" media-type="text/css"/><item id="b" href="css/b.css" media-type="text/css"/></manifest><spine><itemref idref="one"/><itemref idref="two"/><itemref idref="three"/></spine></package>"#;
        let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
        let files: [(&str, &[u8]); 8] = [
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container),
            ("content.opf", opf.as_bytes()),
            ("text/one.xhtml", one.as_bytes()),
            ("two.xhtml", two.as_bytes()),
            ("text/three.xhtml", three.as_bytes()),
            ("css/a.css", a.as_bytes()),
            ("css/b.css", b.as_bytes()),
        ];
        let entries: Vec<(&str, &[u8], u64)> =
            files.iter().map(|&(n, d)| (n, d, d.len() as u64)).collect();
        let path = dir.join("book.epub");
        std::fs::write(&path, deckle_kfx::fixtures::stored_zip(&entries)).unwrap();
        path
    }

    /// Some of what kfxgen's `resolve` gives each `<p>` and `<span>` of `file`.
    fn resolved_values(file: &File) -> Vec<String> {
        use crate::convert::{Resolver, TextBudget};
        let budget = TextBudget::new();
        let resolver = Resolver::new(file, &DEFAULT_PROFILE, &budget);
        let mut out = Vec::new();
        for n in file.dom.descendants() {
            let tag = file.dom.tag(n);
            if !matches!(tag, "p" | "span") {
                continue;
            }
            let resolved = resolver.resolve(n).unwrap().unwrap();
            for prop in [
                "color",
                "margin-top",
                "font-weight",
                "font-family",
                "text-indent",
            ] {
                let v = resolved.get(prop).unwrap();
                out.push(format!("{tag} {prop}={v:?}"));
            }
        }
        out
    }

    /// Each linked sheet is read once for the book, however its files name it, and each file's
    /// cascade is what it was when every link read the sheet again (commit dc5fffbf).
    #[test]
    fn a_sheet_linked_by_two_hrefs_is_parsed_once_and_cascades_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = three_files_linking_one_sheet(dir.path());
        SHEET_PARSES.with(|c| c.set(0));
        let book = read_book(&path).unwrap();
        assert_eq!(SHEET_PARSES.with(std::cell::Cell::get), 1);
        assert_eq!(book.files.len(), 3);
        for file in &book.files {
            assert_eq!(resolved_values(file), DC5FFFBF_VALUES, "{}", file.href);
        }
    }

    /// [`resolved_values`] of each file of [`three_files_linking_one_sheet`] at commit dc5fffbf:
    /// the same in all three. In `text/three.xhtml`, the second link's `color` and
    /// `margin-top` outrank the `<style>` before it.
    const DC5FFFBF_VALUES: &[&str] = &[
        r#"p color=Some(Str("red"))"#,
        r#"p margin-top=Some(Str("2em"))"#,
        r#"p font-weight=Some(None)"#,
        r#"p font-family=Some(Str("serif"))"#,
        r#"p text-indent=Some(None)"#,
        r#"p color=Some(Str("red"))"#,
        r#"p margin-top=Some(Str("2em"))"#,
        r#"p font-weight=Some(Str("bold"))"#,
        r#"p font-family=Some(Str("serif"))"#,
        r#"p text-indent=Some(None)"#,
        r#"span color=Some(Str("red"))"#,
        r#"span margin-top=Some(None)"#,
        r#"span font-weight=Some(Str("bold"))"#,
        r#"span font-family=Some(Str("serif"))"#,
        r#"span text-indent=Some(Str("1em"))"#,
    ];

    /// Once the kept sheets would hold more than [`MAX_LINKED_SHEET_BYTES`], a further sheet is
    /// read for each file that links it, a kept one is still not, and each file's sheets and
    /// cascade are what reading every link gives.
    #[test]
    fn a_sheet_past_the_cap_is_read_for_each_file() {
        let dir = tempfile::tempdir().unwrap();
        // `text/one.xhtml` and `text/three.xhtml` both link `css/a.css`, which imports `b.css`.
        let path = three_files_linking_one_sheet(dir.path());
        let mut zip = EpubReader::open(&path).unwrap();
        let css_items = stylesheets(&read_package(&mut zip).unwrap());
        let docs: Vec<(&str, Dom)> = ["text/one.xhtml", "text/three.xhtml"]
            .into_iter()
            .map(|href| (href, dom::parse(&zip.read_bytes(href).unwrap()).unwrap()))
            .collect();
        let mut sheets_and_cascade = |linked: &mut LinkedSheets, href: &str, dom: &Dom| {
            let sheets = file_sheets(&mut zip, &css_items, linked, href, dom).unwrap();
            let mut dom = dom.clone();
            prepare_body(&mut dom);
            let cascaded = cascade(&mut dom, href, sheets.clone(), &DEFAULT_PROFILE).unwrap();
            (sheets, format!("{:?}", cascaded.specified))
        };
        // What every link read gives.
        let want: Vec<_> = (docs.iter())
            .map(|(href, dom)| sheets_and_cascade(&mut LinkedSheets::default(), href, dom))
            .collect();

        // What `css/a.css` holds once kept.
        let mut alone = LinkedSheets::default();
        sheets_and_cascade(&mut alone, docs[0].0, &docs[0].1);
        let held = alone.held;
        assert!(held > 0);

        // One byte too few left for it: it is read for each file.
        let mut linked = LinkedSheets {
            held: MAX_LINKED_SHEET_BYTES - held + 1,
            ..LinkedSheets::default()
        };
        SHEET_PARSES.with(|c| c.set(0));
        let got: Vec<_> = (docs.iter())
            .map(|(href, dom)| sheets_and_cascade(&mut linked, href, dom))
            .collect();
        assert_eq!(SHEET_PARSES.with(std::cell::Cell::get), 3);
        assert!(linked.sheets.is_empty());
        assert_eq!(got, want);

        // Just enough: it is kept and read once, and the cap is full.
        let mut linked = LinkedSheets {
            held: MAX_LINKED_SHEET_BYTES - held,
            ..LinkedSheets::default()
        };
        SHEET_PARSES.with(|c| c.set(0));
        let got: Vec<_> = (docs.iter())
            .map(|(href, dom)| sheets_and_cascade(&mut linked, href, dom))
            .collect();
        assert_eq!(SHEET_PARSES.with(std::cell::Cell::get), 1);
        assert_eq!(linked.held, MAX_LINKED_SHEET_BYTES);
        assert_eq!(got, want);
    }

    /// The same for a style error no file is named in.
    #[test]
    fn a_style_error_after_the_deadline_passed_is_timed_out() {
        let selectors = || css::Error::Selectors(css::TooLarge);
        assert!(matches!(Error::from(selectors()), Error::TooLarge { .. }));
        cancel::with_deadline(std::time::Duration::ZERO, || {
            assert!(cancel::check_now().is_err());
            assert!(matches!(Error::from(selectors()), Error::TimedOut));
        });
    }
}
