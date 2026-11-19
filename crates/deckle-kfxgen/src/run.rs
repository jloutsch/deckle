// SPDX-License-Identifier: GPL-3.0-only
//! [`epub_to_kfx`]: the whole conversion, as a caller outside the crate makes it. It runs on a
//! thread of its own, with a stack a debug build's reader needs and a time limit, and every
//! failure, a panic too, comes back as a [`Refusal`] of a bounded size.

use std::any::Any;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use deckle_limits::{MAX_CONVERT_SECONDS, MAX_WARNING_CHARS, XmlError};

use crate::convert::{self, ConvertOptions, cut, warn_all};
use crate::generate::{GenerateError, generate_owned};
use crate::{book, cancel};

/// The conversion thread's stack: a debug build's reader recurses about 10 KB a level of a
/// file's nesting (`tests/it/deep_nesting.rs`), a release build's under 2 MiB in all. It is
/// reserved, not used.
const STACK: usize = 64 << 20;

/// [`Refusal::Invalid`]'s words for a panic inside the conversion.
pub(crate) const STOPPED: &str = "the built-in converter stopped on this book";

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
/// several threads may convert at once.
pub fn epub_to_kfx(epub: &Path, opts: &ConvertOptions) -> Result<Native, Failure> {
    let epub = epub.to_owned();
    let opts = ConvertOptions {
        disable_approximate_pages: true,
        ..*opts
    };
    let limit = Duration::from_secs(MAX_CONVERT_SECONDS);
    #[cfg(test)]
    let limit = tests::DEADLINE.with(std::cell::Cell::get).unwrap_or(limit);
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

/// [`epub_to_kfx`]'s work, on its thread.
fn run(epub: &Path, opts: &ConvertOptions) -> Result<Native, Failure> {
    #[cfg(test)]
    if epub == Path::new(tests::PANICS) {
        panic!("{}", "x".repeat(300));
    }
    let mut warnings = Vec::new();
    let model = match convert::convert_into(epub, opts, &mut warnings) {
        Ok(model) => model,
        Err(e) => {
            return Err(Failure {
                refusal: e.into(),
                warnings,
            });
        }
    };
    match generate_owned(model) {
        Ok(out) => {
            warn_all(&mut warnings, out.warnings);
            Ok(Native {
                bytes: out.bytes,
                warnings,
            })
        }
        Err(e) => Err(Failure {
            refusal: e.into(),
            warnings,
        }),
    }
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
        warnings: vec![format!("  the built-in converter stopped: {}", cut(said))],
    }
}

/// `s`, a message that can hold a file name or text the book gives, cut in the middle to
/// [`MAX_WARNING_CHARS`] characters, "…" marking the cut: its start and its end, where the
/// reason is, are kept.
fn bound(s: String) -> String {
    let half = MAX_WARNING_CHARS / 2;
    let n = s.chars().count();
    if n <= MAX_WARNING_CHARS {
        return s;
    }
    let at = |c: usize| s.char_indices().nth(c).map_or(s.len(), |(i, _)| i);
    format!("{}…{}", &s[..at(half)], &s[at(n - half)..])
}

impl From<book::Error> for Refusal {
    fn from(e: book::Error) -> Refusal {
        use book::Error as E;
        match e {
            E::TooLarge { what } => Refusal::TooLarge { what: bound(what) },
            e @ E::Xml {
                source: XmlError::TooDeep | XmlError::TooManyAttributes(_),
                ..
            } => Refusal::TooLarge {
                what: bound(e.to_string()),
            },
            E::TimedOut => Refusal::TimedOut,
            e @ (E::Io(_)
            | E::Zip(_)
            | E::Xml { .. }
            | E::Encoding { .. }
            | E::Package(_)
            | E::Drm
            | E::NoDefault { .. }) => Refusal::Invalid(bound(e.to_string())),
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
                file: cut(&file).into_owned(),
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
            e @ (E::Model(_) | E::Container(_)) => Refusal::Invalid(bound(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::generate;

    /// A book [`epub_to_kfx`] panics on, in tests, with a message of 300 characters.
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
        let cut = format!("{}…", "x".repeat(deckle_limits::MAX_WARNING_CHARS));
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
}
