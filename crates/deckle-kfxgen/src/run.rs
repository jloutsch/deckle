// SPDX-License-Identifier: GPL-3.0-only
//! [`epub_to_kfx`]: the whole conversion, as a caller outside the crate makes it. It runs on a
//! thread of its own, with a stack a debug build's reader needs and a time limit, and every
//! failure, a panic too, comes back as a [`Refusal`] of a bounded size.

use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use deckle_limits::{MAX_CONVERT_SECONDS, MAX_WARNING_CHARS, XmlError};

use crate::convert::{self, ConvertOptions, cut, warn, warn_all};
use crate::generate::{GenerateError, GenerateOutput, generate_owned};
use crate::{book, cancel};

/// The conversion thread's stack, so the caller's does not matter (#116): `roxmltree` recurses
/// a level of a file's nesting at a time, and at the reader's limit (256 levels) a conversion
/// took 3.9 MiB in a debug build, 183 KiB in a release build. It is reserved, not used.
const STACK: usize = 64 << 20;

/// [`Refusal::Invalid`]'s words for a panic inside the conversion.
pub(crate) const STOPPED: &str = "the built-in converter stopped on this book";

/// [`Refusal::Invalid`]'s words when the converter's own words say why, not the book's: what
/// it says goes in a warning.
pub(crate) const COULD_NOT: &str = "this book could not be converted by the built-in converter";

/// A KFX [`epub_to_kfx`] made, with what kfxgen would have logged as a warning on the way.
#[derive(Debug)]
pub struct Native {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

/// Why [`epub_to_kfx`] made no KFX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The book uses something the converter refuses, or the generator does not do yet:
    /// `feature` names it, `file` the book file it is in (empty when the generator refused it).
    Unsupported { feature: String, file: String },
    /// A limit passed; `what` says which, and in which file.
    TooLarge { what: String },
    /// The conversion ran past [`deckle_limits::MAX_CONVERT_SECONDS`].
    TimedOut,
    /// No spine file gives any content.
    NoContent,
    /// Anything else: the book cannot be read, or the converter cannot write it.
    Invalid(String),
}

/// One plain sentence, of about 1 KB at most: a file name or message the book gives is cut.
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unsupported { feature, file } if file.is_empty() => {
                write!(f, "{feature} cannot be converted")
            }
            Refusal::Unsupported { feature, file } => {
                write!(f, "{file}: {feature} cannot be converted")
            }
            Refusal::TooLarge { what } => f.write_str(what),
            Refusal::TimedOut => write!(
                f,
                "this book took longer than {MAX_CONVERT_SECONDS} seconds to convert"
            ),
            Refusal::NoContent => f.write_str("the book shows nothing"),
            Refusal::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Refusal {}

/// A [`Refusal`], with the warnings said before it.
#[derive(Debug)]
pub struct Failure {
    pub refusal: Refusal,
    pub warnings: Vec<String>,
}

/// The EPUB at `epub` as a KFX: [`convert::convert_into`] then
/// [`generate`](crate::generate::generate), with `opts` as given but
/// `disable_approximate_pages`, always on (the app adds pages later).
///
/// The work runs on a new thread, its stack [`STACK`] bytes, which this call waits for: within
/// [`MAX_CONVERT_SECONDS`] it stops at its next check with [`Refusal::TimedOut`] (a check can
/// come a second or two late; the thread is never left running). Everything the book made is
/// dropped on that thread but the KFX's bytes. A panic there is [`Refusal::Invalid`] with
/// [`STOPPED`]'s words, its message in the warnings, cut. Nothing is shared between calls:
/// several threads may convert at once. The path is the caller's: it must name a regular
/// file, since opening one that blocks (a FIFO) waits outside any deadline.
///
/// What the book names (its files, the words of a panic) reaches a [`Refusal`] and the
/// warnings made here with each control and bidi control character made harmless
/// ([`clean`]): they are printed to terminals and logs.
pub fn epub_to_kfx(epub: &Path, opts: &ConvertOptions) -> Result<Native, Failure> {
    let epub = epub.to_owned();
    let opts = ConvertOptions {
        disable_approximate_pages: true,
        ..*opts
    };
    let limit = limit();
    let thread = std::thread::Builder::new()
        .name("deckle-kfxgen".to_owned())
        .stack_size(STACK)
        .spawn(move || cancel::with_deadline(limit, || run(&epub, &opts)));
    match thread {
        Ok(thread) => thread.join().unwrap_or_else(|panic| Err(stopped(&*panic))),
        Err(e) => Err(Failure {
            refusal: Refusal::Invalid(format!("the built-in converter could not start: {e}")),
            warnings: Vec::new(),
        }),
    }
}

/// The time one conversion may take: in tests, the deadline the calling thread set
/// (`tests::DEADLINE`), if any.
pub(crate) fn limit() -> Duration {
    #[cfg(test)]
    if let Some(deadline) = tests::DEADLINE.with(std::cell::Cell::get) {
        return deadline;
    }
    Duration::from_secs(MAX_CONVERT_SECONDS)
}

/// [`epub_to_kfx`]'s work, on its thread.
fn run(epub: &Path, opts: &ConvertOptions) -> Result<Native, Failure> {
    #[cfg(test)]
    if epub == Path::new(tests::PANICS) {
        panic!("{}\n{}", "x".repeat(150), "x".repeat(149));
    }
    let mut warnings = Vec::new();
    let model = match convert::convert_into(epub, opts, &mut warnings) {
        Ok(model) => model,
        Err(e) => return Err(failure(e, warnings)),
    };
    match generate_owned(model) {
        Ok(out) => Ok(native(warnings, out)),
        Err(e) => Err(failure(e, warnings)),
    }
}

/// The KFX `out`, with the converter's `warnings` and then the generator's.
fn native(mut warnings: Vec<String>, out: GenerateOutput) -> Native {
    warn_all(&mut warnings, out.warnings);
    Native {
        bytes: out.bytes,
        warnings,
    }
}

/// The failure `e` is, after the converter's `warnings`. A [`COULD_NOT`] refusal's reason, in
/// the converter's own words, goes in a last warning, cut and cleaned.
fn failure<E: Into<Refusal> + fmt::Display>(e: E, mut warnings: Vec<String>) -> Failure {
    let said = e.to_string();
    let refusal = e.into();
    if matches!(&refusal, Refusal::Invalid(w) if w == COULD_NOT) {
        warn(
            &mut warnings,
            format!(
                "  the built-in converter could not convert this book: {}",
                bound(said)
            ),
        );
    }
    Failure { refusal, warnings }
}

/// The failure a panic with the payload `panic` is: its message, which can hold the book's
/// text, goes in a warning cut to [`MAX_WARNING_CHARS`] characters; the default panic hook has
/// already printed it whole to standard error.
fn stopped(panic: &(dyn Any + Send)) -> Failure {
    let said = (panic.downcast_ref::<&str>().copied())
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    Failure {
        refusal: Refusal::Invalid(STOPPED.to_owned()),
        warnings: vec![format!(
            "  the built-in converter stopped: {}",
            clean(&cut(said))
        )],
    }
}

/// `s`, a message that can hold a file name or text the book gives, cut in the middle to
/// [`MAX_WARNING_CHARS`] characters, "…" marking the cut: its start and its end, where the
/// reason is, are kept. [`clean`]ed.
fn bound(s: String) -> String {
    let half = MAX_WARNING_CHARS / 2;
    let n = s.chars().count();
    if n <= MAX_WARNING_CHARS {
        return clean(&s).into_owned();
    }
    let at = |c: usize| s.char_indices().nth(c).map_or(s.len(), |(i, _)| i);
    clean(&format!("{}…{}", &s[..at(half)], &s[at(n - half)..])).into_owned()
}

/// `s` on one line, as it reads: a line break or tab a space, and the line and paragraph
/// separators; any other control character (ESC among them, which a terminal runs), each bidi
/// control (which turns the text round it) and each invisible format character (zero-width
/// characters, the soft hyphen, the byte-order mark, word joiners, tag characters) U+FFFD.
pub(crate) fn clean(s: &str) -> Cow<'_, str> {
    let harmful = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{2028}'..='\u{202E}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{FEFF}'
                    | '\u{E0000}'..='\u{E007F}'
            )
    };
    if !s.chars().any(harmful) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(
        s.chars()
            .map(|c| match c {
                '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => ' ',
                c if harmful(c) => '\u{FFFD}',
                c => c,
            })
            .collect(),
    )
}

impl From<book::Error> for Refusal {
    fn from(e: book::Error) -> Refusal {
        use book::Error as E;
        match e {
            E::TooLarge { what } => Refusal::TooLarge { what: bound(what) },
            e @ E::Xml {
                source:
                    XmlError::TooDeep
                    | XmlError::TooManyAttributes(_)
                    | XmlError::EntityText(_)
                    | XmlError::TooManyEntities(_),
                ..
            } => Refusal::TooLarge {
                what: bound(e.to_string()),
            },
            E::TimedOut => Refusal::TimedOut,
            // The converter's words, not the book's: [`failure`] keeps them in a warning.
            E::Io(_) | E::NoDefault { .. } => Refusal::Invalid(COULD_NOT.to_owned()),
            e @ (E::Zip(_) | E::Xml { .. } | E::Encoding { .. } | E::Package(_) | E::Drm) => {
                Refusal::Invalid(bound(e.to_string()))
            }
        }
    }
}

impl From<convert::Error> for Refusal {
    fn from(e: convert::Error) -> Refusal {
        use convert::Error as E;
        match e {
            E::Book(e) => e.into(),
            E::Unsupported { feature, file } => Refusal::Unsupported {
                feature: feature.to_owned(),
                file: clean(&cut(&file)).into_owned(),
            },
            E::NoContent => Refusal::NoContent,
            E::TooLarge { what } => Refusal::TooLarge { what: bound(what) },
            E::TimedOut => Refusal::TimedOut,
        }
    }
}

/// What the generator refuses (a table or layout feature not ported yet) is
/// [`Refusal::Unsupported`], named, with no file: the generator does not know which.
impl From<GenerateError> for Refusal {
    fn from(e: GenerateError) -> Refusal {
        use GenerateError as E;
        match e {
            E::Unsupported(feature) => Refusal::Unsupported {
                feature: feature.to_owned(),
                file: String::new(),
            },
            E::TimedOut => Refusal::TimedOut,
            E::TooLarge(what) => Refusal::TooLarge { what: bound(what) },
            // The converter's words, not the book's: [`failure`] keeps them in a warning.
            E::Model(_) | E::Container(_) => Refusal::Invalid(COULD_NOT.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::generate;

    /// A book [`epub_to_kfx`] panics on, in tests, with a message of 300 characters, a line
    /// break among them.
    pub(super) const PANICS: &str = "deckle-kfxgen-panics-on-this.epub";

    thread_local! {
        /// The deadline [`epub_to_kfx`] sets when called from this thread, in place of
        /// [`MAX_CONVERT_SECONDS`]'s.
        pub(super) static DEADLINE: std::cell::Cell<Option<Duration>> =
            const { std::cell::Cell::new(None) };
    }

    /// A book whose spine lists its stylesheet (a warning, said as soon as the book is read)
    /// and whose page shows 500 transparent PNGs, each drawn onto white: seconds of work in
    /// a debug build, checked between pictures.
    fn slow_book(dir: &Path) -> std::path::PathBuf {
        let pngs: Vec<(String, Vec<u8>)> = (0..500)
            .map(|i| {
                (
                    format!("p{i}.png"),
                    crate::cancel::shapes::clear_noise(256, i),
                )
            })
            .collect();
        let mut items = String::from(
            r#"<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="css" href="s.css" media-type="text/css"/>"#,
        );
        let mut body = String::new();
        for (i, (name, _)) in pngs.iter().enumerate() {
            items += &format!(r#"<item id="f{i}" href="{name}" media-type="image/png"/>"#);
            body += &format!(r#"<p><img src="{name}" alt=""/></p>"#);
        }
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine><itemref idref="a"/><itemref idref="css"/></spine></package>"#
        );
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{body}</body></html>"#
        );
        let container: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
        let mut entries: Vec<(&str, &[u8], u64)> = vec![
            ("mimetype", b"application/epub+zip", 20),
            ("META-INF/container.xml", container, container.len() as u64),
            ("content.opf", opf.as_bytes(), opf.len() as u64),
            ("a.xhtml", page.as_bytes(), page.len() as u64),
            ("s.css", b"p { margin: 0 }", 15),
        ];
        for (name, png) in &pngs {
            entries.push((name, png, png.len() as u64));
        }
        let path = dir.join("slow.epub");
        std::fs::write(&path, deckle_kfx::fixtures::stored_zip(&entries)).unwrap();
        path
    }

    /// Past its deadline the conversion stops between pictures: `TimedOut`, with the warning
    /// said before it. The call returns once the thread is done, and the next conversion on
    /// the same calling thread gives the usual bytes.
    #[test]
    fn a_book_past_its_deadline_is_timed_out_and_the_next_converts() {
        let dir = tempfile::tempdir().unwrap();
        let path = slow_book(dir.path());
        let deadline = Duration::from_secs(1);
        DEADLINE.with(|d| d.set(Some(deadline)));
        let start = std::time::Instant::now();
        let got = epub_to_kfx(&path, &ConvertOptions::default()).map(drop);
        let took = start.elapsed();
        DEADLINE.with(|d| d.set(None));
        let got = got.unwrap_err();
        assert_eq!(got.refusal, Refusal::TimedOut);
        assert_eq!(
            got.warnings,
            [r#"  Spine item "s.css" is not a document: left out"#]
        );
        assert!(took < deadline + Duration::from_secs(3), "{took:?}");

        let fixture = deckle_kfx::fixtures::kfxgen("sources/links.epub");
        let opts = ConvertOptions {
            disable_approximate_pages: true,
            ..ConvertOptions::default()
        };
        let want = generate(&convert::convert(&fixture, &opts).unwrap().model).unwrap();
        let got = epub_to_kfx(&fixture, &opts).map_err(|f| f.refusal).unwrap();
        assert!(got.bytes == want.bytes);
    }

    #[test]
    fn a_panic_is_a_refusal_and_the_caller_goes_on() {
        let got = epub_to_kfx(Path::new(PANICS), &ConvertOptions::default());
        let got = got.map(drop).unwrap_err();
        assert_eq!(got.refusal, Refusal::Invalid(STOPPED.to_owned()));
        assert_eq!(
            got.refusal.to_string(),
            "the built-in converter stopped on this book"
        );
        // Cut at 200 characters, its line break a space.
        let cut = format!("{} {}…", "x".repeat(150), "x".repeat(49));
        assert_eq!(
            got.warnings,
            [format!("  the built-in converter stopped: {cut}")]
        );
        // The calling thread goes on, and so does the next conversion.
        let got = epub_to_kfx(Path::new("no such book.epub"), &ConvertOptions::default());
        assert!(matches!(
            got.map(drop).unwrap_err().refusal,
            Refusal::Invalid(_)
        ));
    }

    #[test]
    fn a_deadline_passed_is_timed_out_from_every_step() {
        for got in [
            Refusal::from(book::Error::TimedOut),
            Refusal::from(convert::Error::TimedOut),
            Refusal::from(convert::Error::Book(book::Error::TimedOut)),
            Refusal::from(GenerateError::TimedOut),
        ] {
            assert_eq!(got, Refusal::TimedOut);
        }
        assert_eq!(
            Refusal::TimedOut.to_string(),
            "this book took longer than 300 seconds to convert"
        );
    }

    /// The deadline outside tests is `MAX_CONVERT_SECONDS`.
    #[test]
    fn the_deadline_is_the_time_limit() {
        assert_eq!(limit(), Duration::from_secs(MAX_CONVERT_SECONDS));
    }

    /// The generator's warnings follow the converter's, counted past `MAX_WARNINGS` as the
    /// converter's are.
    #[test]
    fn the_generators_warnings_are_counted_with_the_converters() {
        let mine: Vec<String> = (0..deckle_limits::MAX_WARNINGS - 1)
            .map(|i| format!("  w{i}"))
            .collect();
        let out = GenerateOutput {
            bytes: Vec::new(),
            fragments: deckle_kfx::fragment::FragmentList::new(),
            warnings: (0..5).map(|i| format!("  g{i}")).collect(),
        };
        let got = native(mine, out).warnings;
        assert_eq!(got.len(), deckle_limits::MAX_WARNINGS);
        assert_eq!(got[0], "  w0");
        assert_eq!(got[got.len() - 1], "  and 5 more warnings");
    }

    /// A refusal in the converter's own words says one plain sentence; the words go in the
    /// last warning. No EPUB reaches a model error since kfxgen #872, so it is made here.
    #[test]
    fn the_converters_own_words_go_in_a_warning() {
        let got = failure(GenerateError::Model("a cell's padding".into()), vec![]);
        assert_eq!(got.refusal.to_string(), COULD_NOT);
        assert_eq!(
            got.warnings,
            ["  the built-in converter could not convert this book: model: a cell's padding"]
        );
    }

    /// Line breaks, tabs and line and paragraph separators become spaces; other control
    /// characters, bidi controls and invisible format characters U+FFFD.
    #[test]
    fn control_and_bidi_characters_are_made_harmless() {
        assert_eq!(clean("a\nb\r\tc"), "a b  c");
        assert_eq!(clean("a\u{1b}[2J"), "a\u{FFFD}[2J");
        assert_eq!(
            clean("a\u{202E}b\u{2066}\u{061C}"),
            "a\u{FFFD}b\u{FFFD}\u{FFFD}"
        );
        assert!(matches!(clean("plain «é»"), Cow::Borrowed(_)));
        assert_eq!(clean("a\u{2028}b\u{2029}c"), "a b c");
        for c in [
            '\u{00AD}',
            '\u{200B}',
            '\u{200D}',
            '\u{2060}',
            '\u{2064}',
            '\u{FEFF}',
            '\u{E0001}',
            '\u{E007F}',
        ] {
            assert_eq!(clean(&format!("a{c}b")), "a\u{FFFD}b", "{:?}", c);
        }
    }
}
