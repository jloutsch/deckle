//! The limits Deckle holds every file it opens to, in one place.
//!
//! - Size limits (`docs/superpowers/specs/2026-11-12-input-size-limits-design.md`): the constants
//!   below, [`read_capped`] and [`Budget`]. A file over a limit gives a [`TooLarge`] error that
//!   names the limit, not a crash.
//! - Nesting depth (`2026-11-12-nesting-depth-limits-design.md`): [`MAX_DEPTH`],
//!   [`MAX_ION_DEPTH`], and with the `xml` feature `parse_xml`.
//! - State files (`2026-11-12-state-file-safety-design.md`): with the `state` feature, the
//!   `state_file` module.
//! - Pictures: the [`png`] module, what a PNG must not hand its decoder; the [`picture`] module,
//!   what a JPEG or GIF header says its decode will cost; and [`quietly`], a decoder or parser
//!   panic caught as an error and not printed.
//!
//! With default features this crate depends on nothing.

use std::fmt;
use std::io::{self, Read};

#[cfg(feature = "xml")]
mod xml;
/// The `roxmltree` that [`parse_xml`] parses with, so callers name the same version.
#[cfg(feature = "xml")]
pub use roxmltree;
#[cfg(feature = "xml")]
pub use xml::{XmlError, parse_xml, parse_xml_limiting_attributes};

#[cfg(feature = "state")]
pub mod state_file;

pub mod picture;
pub mod png;
mod quiet;
pub use quiet::quietly;

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

// --- Size limits. The numbers and the reasons for them are in the size-limits design. ---

/// EPUB, KPF, CBZ: one archive entry, unpacked.
pub const MAX_ENTRY_BYTES: u64 = 256 * MB;
/// EPUB, KPF: the whole archive, unpacked. The EPUB inside a KPF draws on the KPF's budget.
pub const MAX_BOOK_BYTES: u64 = GB;
/// CBZ, CBR: the whole archive, unpacked.
pub const MAX_COMIC_BYTES: u64 = 4 * GB;
/// CBZ, CBR: one page, as a compressed image file.
pub const MAX_COMIC_PAGE_BYTES: u64 = 256 * MB;
/// DOCX: the whole package unpacked, all parts and images together.
pub const MAX_DOCX_BYTES: u64 = 50 * MB;
/// MOBI/AZW3: one inflated `FONT` record.
pub const MAX_FONT_BYTES: u64 = 32 * MB;
/// MOBI/AZW3: all inflated `FONT` records of one book together.
pub const MAX_FONTS_BYTES: u64 = 256 * MB;
/// MOBI: decompressed text. The header's text length is used, capped at this.
pub const MAX_MOBI_TEXT_BYTES: u64 = 256 * MB;
/// Image decode, width × height, except comic pages.
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// EPUB → KFX (deckle-kfxgen): width × height of every picture decoded for one book, together,
/// as the headers state them. Without it, the time is bounded only by the archive: a 1 GB book
/// of 100-megapixel pictures that compress well takes about 15 minutes of CPU, and with it
/// about 1.5 minutes. Real books stay far under: 500 comic pages at 4 megapixels are 2
/// gigapixels, 300 camera photos at 24 megapixels 7.2.
pub const MAX_BOOK_IMAGE_PIXELS: u64 = 10_000_000_000;
/// EPUB → KFX (deckle-kfxgen): the bytes of the pictures one book keeps, together, as they go
/// into the KFX (after any resizing or re-encoding), its cover's too. They are held to the end
/// and copied once into the KFX, about twice their size at the peak: 258 pictures of 1 MB
/// kept as they are peaked at 540 MB in 0.6 s (live heap, release build). Without it only the
/// archive bounded them: 1 GiB of pictures took 2.2 GB. Real books stay far under: the nine
/// Gutenberg books keep at most 26 MB (pg86), a long illustrated omnibus perhaps 50 MB.
pub const MAX_BOOK_IMAGE_BYTES: u64 = 256 * MB;
/// PDF: a rendered page, width × height in pixels. A page over it renders at a scale that fits.
pub const MAX_PDF_RENDER_PIXELS: u64 = 100_000_000;
/// PDF: page width or height in points, the PDF specification's own maximum.
pub const MAX_PDF_PAGE_POINTS: f32 = 14_400.0;
/// TXT: chapters (and table-of-contents entries). Past it the rest stays in the last chapter.
pub const MAX_TXT_CHAPTERS: usize = 10_000;
/// KFX: the symbol table's `max_id`.
pub const MAX_KFX_SYMBOLS: u32 = 1_000_000;
/// KFX, KPF: Ion values (and annotations, and a unit for every 64 bytes of symbol text copied)
/// decoded from one file. About 2.5 times the most seen in a real file: up to 466,499 in a real
/// library, 1,971,808 in a 17 MB KFX generated from a long test book. A decoded value measured
/// about 320 bytes in memory, so the tree can reach about 1.6 GB at the limit. The `$608`
/// structures the fix-up copies in, one per `$146` reference, count against a second budget of
/// the same size (GHSA-vmh5-733r-v936). The whole fragment list cloned for writing is not
/// counted; jloutsch/deckle#79 tracks it.
pub const MAX_ION_VALUES: u64 = 5_000_000;
/// ODT, FB2, RTF, TXT, MOBI and Markdown: the file (ODT: unpacked), read whole.
pub const MAX_IMPORT_BYTES: u64 = 50 * MB;
/// PDF: the file.
pub const MAX_PDF_BYTES: u64 = 200 * MB;
/// ODT, FB2, RTF: one embedded picture.
pub const MAX_EMBEDDED_IMAGE_BYTES: u64 = 10 * MB;
/// A KOReader plugin archive, unpacked.
pub const MAX_PLUGIN_BYTES: u64 = 20 * MB;
/// EPUB to KFX: the text the entities a book file defines in its DOCTYPE expand to. A short
/// value referenced many times multiplies: a 100 KB file can name 100 MB.
pub const MAX_ENTITY_TEXT: u64 = 16 * MB;
/// EPUB to KFX and every parse that allows a DTD: the entities a DOCTYPE may declare. The
/// parser looks each name up among all of them, so its time grows with declarations times
/// names: 20,000 empty ones named 200,000 times (2.4 MB) took 8.8 s. At this limit the worst
/// case measured, a 16 MiB file declaring 1,024 names of 4 characters and naming the last
/// throughout, took 6 to 14 s (release build; 12 to 14 s on a loaded machine). XHTML 1.0's
/// full set is 253.
pub const MAX_ENTITY_DECLS: usize = 1_024;
/// Every XML parse (`parse_xml`): the attributes of one start tag, refused in the scan before
/// the file is parsed. `roxmltree` compares each attribute with the ones before it, so a tag's
/// time grows with the square of its attributes: 100,000 took 8.7 s. At this limit a tag of
/// about 100 KB takes 130 ms, so a file of them about 1.3 s a MB; 100,000 are refused in 1 ms
/// (release build). The fixtures and the nine Gutenberg books have at most 12 in a tag (an ODT
/// root's namespace declarations).
pub const MAX_XML_ATTRIBUTES: usize = 10_000;

/// EPUB to KFX: CSS rules for one book file, counting a rule for each selector of a list, each
/// `@font-face` and `@page` read, and each `@import` read or followed; and, apart, the classes
/// Calibre's CSS flattening gives one book file.
pub const MAX_STYLE_RULES: usize = 50_000;

/// EPUB to KFX: what the CSS of one book file may hold besides its rules ([`MAX_STYLE_RULES`]),
/// in units: one for each declaration read (each declaration a shorthand becomes, so `border`
/// counts 12 and `margin` 4), one more for each 64 bytes of a declaration (times the
/// declarations it becomes) or of a selector, and one for each 64 bytes of each stylesheet's
/// text. Units are charged as the text is read, so a stylesheet is refused when it reaches
/// the limit, before the rest of it is held in memory.
pub const MAX_STYLE_DECLS: usize = 150_000;

/// EPUB to KFX: steps matching the CSS selectors of one book file against it may take, in both
/// cascades (the book's rules, then the flattened classes) together: one for
/// each element a selector's compound is tested on, times the tests in that compound, one for
/// each element a combinator moves through, and one more for each 64 bytes of an attribute
/// value compared. The slowest kinds of step (a class test, `:has()`, `:nth-child(of)`: about
/// 20 ns a step, measured on an M-series Mac) reach it in about 2 seconds in a release build;
/// 2,000 rules of the kinds books use on a file of 20,000 elements take about 12 million.
pub const MAX_SELECTOR_WORK: u64 = 100_000_000;

/// EPUB to KFX: the steps of [`MAX_SELECTOR_WORK`] all a book's files take together, both
/// cascades of each. The nine Gutenberg books take at most 21,828 (pg76), the 13 cascade
/// fixture books at most 1,971, 200 chapters of an ordinary novel (`css_flatten`'s
/// `NOVEL_CSS`) 310,000; one file of 20,000 elements and 2,000 rules of the kinds books use,
/// about 12 million. At the limit, with the slowest kinds of step, a book takes about 20
/// seconds before it is refused (40 files each just under [`MAX_SELECTOR_WORK`]: 6.6 s,
/// because most of those steps are faster). Revisit with these figures if real books come
/// near it.
pub const MAX_BOOK_SELECTOR_WORK: u64 = 1_000_000_000;

/// EPUB to KFX: declarations the two cascades of one book file (Calibre's first pass, and
/// kfxgen's over the flattened classes) store for its elements, together, in units: one for
/// each declaration copied into an element's styles, one more for each 64 bytes of it, and one
/// for each set of rules found to match an element, and one for each 64 bytes of the class
/// names the flattener writes into each element. Elements the same rules match share one
/// copy, so a book's units grow with its distinct styles, not its elements. A `style`
/// attribute counts its text, a unit for each 64 bytes, before it is read. At the limit the
/// first cascade alone takes about 85 MB (81 to 83 MB measured at 480,000 units: 40,000
/// elements of 11 declarations each of their own), both together up to about 120 MB (118 MB
/// measured for 45,000 elements of a declaration each of their own, refused in the second),
/// release build. Both cascades sharing the limit, a file fits about 12,000 to 25,000 elements
/// each styled its own way (25,000 of one declaration each; fewer with more), and an element's
/// pseudo-class declarations are counted for it in both cascades. The files of nine Gutenberg
/// books use at most 1,495 in the first; the 49 cascade fixture files at most 1,049 in both.
/// Apart from the cascades, the converter's resolvers for a file count the style text they copy
/// or read per element against the same limit, together: a unit for each 64 bytes (a value
/// under 64 bytes costs nothing) and one for each pseudo-class declaration copied, so a long
/// value read for every element is refused after bounded work; the 185 fixture files use at
/// most 173.
pub const MAX_CASCADE_DECLS: usize = 500_000;

/// EPUB to KFX: the units of [`MAX_CASCADE_DECLS`] all a book's files use together, each
/// file's two cascades counted, and the first-pass rules and `@font-face` rules each file
/// keeps (a unit a rule, a unit a declaration and one more for each 64 bytes of it): a book's
/// styles stay held until its last file is styled.
/// About 135 bytes a unit stay held (121 to 134 measured over 2.7 to 3.8 million units, in
/// books of 6 files of 24,000 elements styled their own way, 100 files of 6,000 elements of
/// 2,000 styles each, and 1,500 files of 300 elements of 100 styles; release build), so at
/// the limit a book's styles take about 400 MB besides its trees. Kept rules cost more a
/// unit: 100 files each keeping 45,000 one-declaration rules were refused at 690 MB. Through
/// `read_book`, the 13 cascade fixture books use at most 7,492 units and the nine Gutenberg
/// books at most 51,196 (pg98); 200 chapters of an ordinary novel (`css_flatten`'s
/// `NOVEL_CSS`, cascades only) use 135,800. Through `epub_to_kfx`, pages keeping 45,000 rules
/// each, to the limit, peaked at 593 MB in 1.7 s (live heap, release build).
pub const MAX_BOOK_CASCADE_DECLS: usize = 3_000_000;

/// EPUB to KFX: the units of [`MAX_CASCADE_DECLS`] the converter charges all a book's files
/// together in one pass over them, for the text and style values it copies or reads (a unit for
/// each 64 bytes): each file has [`MAX_CASCADE_DECLS`] of its own, and what a pass copies stays
/// held until the book's chapters are made, so without this a book of many files each just
/// under its own limit holds the files times 32 MB (100 files of 34.6 KB copying a long link
/// target into each word: 2.7 GB peak). At the limit a pass has copied or read about 128 MB;
/// that book is refused at a 139 MB peak (release build). The nine Gutenberg books charge at
/// most 5,409 units in a pass (pg76).
pub const MAX_BOOK_TEXT_BUDGET: usize = 2_000_000;

/// EPUB to KFX: the nodes of one book file's tree, refused while the file is parsed: read as
/// XML (a document, the OPF, the nav, the NCX, an XML item), its elements, runs of text,
/// comments and processing instructions (`roxmltree`'s `nodes_limit`); read as HTML, its
/// elements and their attributes. The trees of nine Gutenberg books and the cascade fixtures
/// hold at most 530 elements a file.
pub const MAX_DOM_NODES: usize = 500_000;

/// EPUB to KFX: the elements and attributes of all a book's files together, counted for every
/// document read for its links and again for the trees held until the book is styled. The
/// nine Gutenberg books hold at most 7,718 (pg76). Through `epub_to_kfx` (live heap, release
/// build): 1,960,000 hidden paragraphs on vertical pages, each given the marks of a vertical
/// page, peaked at 970 MB in 18.1 s (1.17 GB of the process's footprint); 1,960,000 plain
/// paragraphs read as HTML are refused by [`MAX_BOOK_BLOCKS`] at 962 MB in 14.3 s, the
/// largest footprint of any book at one limit (2.14 GB); 980,000 anchors peaked at 600 MB in
/// 10.2 s. [`MAX_BOOK_BLOCKS`] and [`MAX_BOOK_RUNS`] bound the nodes that become blocks and
/// runs.
pub const MAX_BOOK_DOM_NODES: usize = 2_000_000;

/// EPUB to KFX: the blocks (paragraphs, headings, pictures, tables and the like) the converter
/// makes of all a book's files in one pass, each cell of a native table counted as a block too
/// (the generator makes each like one: 149,900 one-word cells peaked at 840 MB in 6.7 s, and
/// 400,000 converted at 2.2 GB before they were counted), refused inside the file that passes
/// it. Each block
/// costs about 6 KB at the peak, most of it while the KFX is made: through `epub_to_kfx`,
/// 149,900 one-word paragraphs in 4 files peaked at 872 MB in 9.6 s (814 MB of the process's
/// footprint), the same with a span of their own margin each 874 MB in 11.7 s, and an SVG of
/// pictures past the limit is refused at 698 MB (live heap, release build). At 500,000 a book
/// of one-word paragraphs peaked at 3.6 GB. The nine Gutenberg books make at most 3,498 blocks
/// and cells (pg98).
pub const MAX_BOOK_BLOCKS: usize = 150_000;

/// EPUB to KFX: the run units the blocks of one pass hold together, a table's cells included,
/// counted after each file: a run (a styled part of a paragraph's text: a word in italics, a
/// link) counts 1, a note marker [`NOTE_MARKER_RUNS`], and each place the links lead to
/// [`LINK_TARGET_RUNS`] once, a picture among words [`INLINE_PICTURE_RUNS`]. The generator
/// holds about 4.1 KB a run, and while it makes a paragraph about 1.5 KB more a run of that
/// paragraph, so the worst case is every run in one paragraph of one file: 170,000 alternating
/// `<i>` and `<b>` peaked at 961 MB in 2.5 s through `epub_to_kfx` (live heap, release build;
/// 240,000 at 1,354 MB, so 250,000, the limit before, let it pass 1 GiB). At the limit, 1,000
/// to a paragraph: words in italics 596 MB; links to one anchor a page 617 MB; links each to an
/// anchor of its own 508 MB; note markers 488 MB; markers whose notes link back 449 MB; half
/// italics and half markers 540 MB; pictures among words 338 MB. Counting every run alike,
/// 122,500 note markers each with a link back peaked at 1.57 GB. The nine Gutenberg books hold
/// at most 1,410 units (pg76).
pub const MAX_BOOK_RUNS: usize = 170_000;

/// EPUB to KFX: the units of [`MAX_BOOK_RUNS`] a note marker (a link marked `noteref`) counts.
pub const NOTE_MARKER_RUNS: usize = 3;

/// EPUB to KFX: the units of [`MAX_BOOK_RUNS`] a picture among words counts (one alone in its
/// paragraph is a block, counted by [`MAX_BOOK_BLOCKS`]). It costs about 4 KB at the peak, a
/// little more than a run: through `epub_to_kfx`, 85,000 at the limit (`w<img/>`, 1,000 to a
/// paragraph, one tiny PNG) peaked at 338 MB in 2.7 s (live heap, release build); counted by
/// no limit, 400,000 peaked at 1,625 MB.
pub const INLINE_PICTURE_RUNS: usize = 2;

/// EPUB to KFX: the units of [`MAX_BOOK_RUNS`] each place a book's links lead to counts, once
/// however many links lead there: the generator makes an anchor and a position of each.
pub const LINK_TARGET_RUNS: usize = 1;

/// EPUB to KFX: the distinct styles the generator makes of a book's paragraphs, runs, tables
/// and boxes, and of its pictures (one `$157` each). Past it the generator makes no more and
/// the book is refused before the next paragraph; pictures' styles past it are refused before
/// they are made. A run of a
/// style of its own costs about 10.6 KB at the peak against 3.5 KB for one in italics, a
/// paragraph about 10 KB against 6 KB. Through `epub_to_kfx`: 9,900 words of styles of their
/// own and 160,000 in italics peaked at 664 MB in 5.0 s; 9,900 paragraphs of styles of their
/// own and 140,000 plain at 923 MB in 10.7 s; 9,900 pictures of widths of their own and
/// 140,000 sharing one at 817 MB in 16 s; 170,000 words of styles of their own are refused at
/// 545 MB in 2.7 s, and one paragraph of 170,000 words each in a language of its own at 977 MB
/// in 2.0 s (live heap, release build). Before this limit 250,000 words of styles of their own
/// peaked at 2.6 GB, and 149,000 pictures of widths of their own converted at 1,205 MB. The fixtures make
/// at most 133 styles (74 of text and paragraphs, 59 of pictures) and the nine Gutenberg books
/// 49 (pg76).
pub const MAX_BOOK_STYLES: usize = 10_000;

/// EPUB to KFX: one book file read as a document or as XML (a spine document, the OPF, the nav,
/// the NCX, an XML manifest item), refused before it is parsed. It also bounds the copies of
/// titles and keys a book's contents repeat. The nine Gutenberg books' largest is 70 KB (pg23).
/// A quarter of [`MAX_BOOK_CONTENT_BYTES`], so no file is much of a book's text: at 32 MiB a
/// file of one paragraph of text peaked at 302 MB read as XML and 432 MB read as HTML, one of
/// attributes, read as XML, 774 MB; at 16 MiB a file of 256-attribute tags is refused by
/// [`MAX_BOOK_DOM_NODES`] at 333 MB in 0.6 s through `epub_to_kfx` (live heap, release build).
pub const MAX_CONTENT_FILE_BYTES: u64 = 16 * MB;

/// EPUB to KFX: the documents and XML files a book reads together (its spine documents, the
/// files they link, the nav, the NCX, XML items), each counted once as it is read, with what
/// its tree holds (text, attribute values, comments, processing instructions) past its bytes
/// (decoded from GBK or windows-1252, or expanded from a DTD entity). The nine Gutenberg books read at most 989 KB (pg98). Through `epub_to_kfx`, under
/// the limit, 4 files of 16 MiB of words read as HTML peaked at 914 MB in 4.3 s, 2 files of
/// windows-1252 decoded to 3 bytes a byte at 501 MB in 2.2 s, and 4 files of DTD entities grown
/// to 16 MB each at 770 MB in 2.7 s (live heap, release build). At 256 MiB, 8 files of 32 MiB
/// of words read as HTML peaked at 4.6 GB.
pub const MAX_BOOK_CONTENT_BYTES: u64 = 64 * MB;

/// EPUB to KFX: the attributes of one start tag, refused before the file is parsed: read as
/// XML in the scan (`parse_xml_limiting_attributes`), and read as HTML before `html5ever`
/// runs. Both compare each attribute with the ones before it, so a tag's time grows with the
/// square of its attributes (80,000 took 30 s as XML, 12 s as HTML). The nine Gutenberg books
/// and the fixtures have at most 7 in a tag. A 31 MiB file of 256-attribute tags is refused by
/// `MAX_BOOK_DOM_NODES` after 1.2 s at 685 MB.
pub const MAX_TAG_ATTRIBUTES: usize = 256;

/// EPUB to KFX: the warnings kept for one book, the last of them saying how many more there
/// were. Not a refusal: past it the book converts and only the count grows. A 20 MB NCX of
/// contents entries naming no shown file gave 20 MB of warnings before it (70 MB when the
/// titles are combining marks, which a warning writes escaped); real books give a handful.
pub const MAX_WARNINGS: usize = 1_000;
/// EPUB to KFX: the characters of a title, name or link copied from the book into a warning;
/// a longer one is cut there and ends "…". They are counted before a title is escaped, which
/// writes a character as up to 10 (`\u{10ffff}`), so a line can reach about 1.8 KB (2 KB at
/// most). Together with [`MAX_WARNINGS`] it bounds what the warnings hold: about 2 MB.
pub const MAX_WARNING_CHARS: usize = 200;

/// EPUB to KFX: the seconds one book's conversion may run, refused past it. The limits above
/// bound each part of the work, not their sum: a book built near them takes a minute or more
/// (499,000 one-word paragraphs in 4 files: 45.5 s, release build), and pictures add up with
/// no limit of their own (a 1,920-pixel PNG drawn onto white: 1.7 s). The nine Gutenberg books
/// convert in 2.7 s together, release build.
pub const MAX_CONVERT_SECONDS: u64 = 300;

/// Largest reservation made from a size a file declares (rule 1 of the size-limits design):
/// `Vec::with_capacity(declared.min(MAX_RESERVE))`.
pub const MAX_RESERVE: usize = 64 * 1024;

// --- Nesting depth. ---

/// Deepest element or group nesting any reader accepts.
pub const MAX_DEPTH: usize = 256;
/// Deepest Ion value nesting (KFX, KPF) the Ion decoder accepts.
pub const MAX_ION_DEPTH: usize = 128;

/// A read or a running total went past its limit.
///
/// Its message names the limit in plain words ("more than 256 MB"), for a reader's error to
/// wrap: "this book unpacks to more than 1 GB".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge {
    /// The limit in bytes that was passed.
    pub limit: u64,
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "more than {}", plain_size(self.limit))
    }
}

impl std::error::Error for TooLarge {}

impl From<TooLarge> for io::Error {
    fn from(e: TooLarge) -> Self {
        io::Error::new(io::ErrorKind::InvalidData, e)
    }
}

impl TooLarge {
    /// The `TooLarge` inside an `io::Error` from [`read_capped`] or [`Budget::read`], if that
    /// is why it failed.
    pub fn in_io(e: &io::Error) -> Option<TooLarge> {
        e.get_ref()?.downcast_ref::<TooLarge>().copied()
    }
}

/// `1073741824` as "1 GB", `268435456` as "256 MB", anything else in bytes.
fn plain_size(bytes: u64) -> String {
    if bytes >= GB && bytes.is_multiple_of(GB) {
        format!("{} GB", bytes / GB)
    } else if bytes >= MB && bytes.is_multiple_of(MB) {
        format!("{} MB", bytes / MB)
    } else {
        format!("{bytes} bytes")
    }
}

/// Reads `r` to the end, failing with [`TooLarge`] past `limit` bytes.
///
/// At most `limit + 1` bytes are read. The error is an `io::Error` so read errors pass
/// through too; [`TooLarge::in_io`] tells the two apart, and its message names the limit.
pub fn read_capped(r: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    r.take(limit.saturating_add(1)).read_to_end(&mut out)?;
    if out.len() as u64 > limit {
        return Err(TooLarge { limit }.into());
    }
    Ok(out)
}

/// A running total for one file: [`add`](Budget::add) fails once the total passes `limit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    limit: u64,
    used: u64,
}

impl Budget {
    /// A budget of `limit` bytes, none used.
    pub fn new(limit: u64) -> Self {
        Budget { limit, used: 0 }
    }

    /// Counts `n` more bytes. Fails, and counts nothing, when the total would pass the limit.
    pub fn add(&mut self, n: u64) -> Result<(), TooLarge> {
        if n > self.remaining() {
            return Err(TooLarge { limit: self.limit });
        }
        self.used += n;
        Ok(())
    }

    /// Reads `r` to the end through both this budget and a per-entry limit, and counts what
    /// was read. Fails with the limit that was passed: `entry_limit`, or this budget's limit
    /// when what is left of it is smaller.
    pub fn read(&mut self, r: impl Read, entry_limit: u64) -> io::Result<Vec<u8>> {
        let (cap, limit) = if self.remaining() < entry_limit {
            (self.remaining(), self.limit)
        } else {
            (entry_limit, entry_limit)
        };
        let out = read_capped(r, cap).map_err(|e| match TooLarge::in_io(&e) {
            Some(_) => TooLarge { limit }.into(),
            None => e,
        })?;
        self.used += out.len() as u64;
        Ok(out)
    }

    /// The limit this budget was made with.
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// Bytes counted so far.
    pub fn used(&self) -> u64 {
        self.used
    }

    /// Bytes still allowed.
    pub fn remaining(&self) -> u64 {
        self.limit - self.used
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that yields `n` zero bytes and counts what was taken from it.
    struct Zeros {
        left: u64,
        taken: u64,
    }

    impl Read for Zeros {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = (buf.len() as u64).min(self.left) as usize;
            buf[..n].fill(0);
            self.left -= n as u64;
            self.taken += n as u64;
            Ok(n)
        }
    }

    fn zeros(n: u64) -> Zeros {
        Zeros { left: n, taken: 0 }
    }

    #[test]
    fn read_capped_reads_up_to_the_limit() {
        assert_eq!(read_capped(&b"hello"[..], 5).unwrap(), b"hello");
        assert_eq!(read_capped(&b""[..], 0).unwrap(), b"");
    }

    #[test]
    fn read_capped_refuses_one_byte_over() {
        let e = read_capped(&b"hello!"[..], 5).unwrap_err();
        assert_eq!(TooLarge::in_io(&e), Some(TooLarge { limit: 5 }));
        assert_eq!(e.to_string(), "more than 5 bytes");
    }

    #[test]
    fn read_capped_stops_reading_at_limit_plus_one() {
        let mut r = zeros(u64::MAX);
        let e = read_capped(&mut r, 1000).unwrap_err();
        assert!(TooLarge::in_io(&e).is_some());
        assert_eq!(r.taken, 1001);
    }

    #[test]
    fn read_capped_passes_read_errors_through() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("disk gone"))
            }
        }
        let e = read_capped(Broken, 10).unwrap_err();
        assert_eq!(TooLarge::in_io(&e), None);
        assert_eq!(e.to_string(), "disk gone");
    }

    #[test]
    fn the_message_names_the_limit_in_plain_words() {
        assert_eq!(
            TooLarge {
                limit: MAX_BOOK_BYTES
            }
            .to_string(),
            "more than 1 GB"
        );
        assert_eq!(
            TooLarge {
                limit: MAX_ENTRY_BYTES
            }
            .to_string(),
            "more than 256 MB"
        );
        assert_eq!(
            TooLarge {
                limit: MAX_COMIC_BYTES
            }
            .to_string(),
            "more than 4 GB"
        );
    }

    #[test]
    fn budget_allows_up_to_the_limit_and_refuses_past_it() {
        let mut b = Budget::new(10);
        b.add(4).unwrap();
        b.add(6).unwrap();
        assert_eq!(b.remaining(), 0);
        assert_eq!(b.add(1), Err(TooLarge { limit: 10 }));
        assert_eq!(b.used(), 10, "a refused add counts nothing");
    }

    #[test]
    fn budget_add_does_not_overflow() {
        let mut b = Budget::new(10);
        b.add(5).unwrap();
        assert_eq!(b.add(u64::MAX), Err(TooLarge { limit: 10 }));
        assert_eq!(b.used(), 5);
    }

    #[test]
    fn budget_read_applies_both_limits() {
        let mut b = Budget::new(10);
        assert_eq!(b.read(&b"abcd"[..], 5).unwrap(), b"abcd");
        assert_eq!(b.used(), 4);

        // Over the entry limit, with room left in the budget.
        let e = b.read(&b"abcdef"[..], 5).unwrap_err();
        assert_eq!(TooLarge::in_io(&e), Some(TooLarge { limit: 5 }));
        assert_eq!(b.used(), 4);

        // Within the entry limit, over what is left of the budget (6 bytes).
        let mut r = zeros(u64::MAX);
        let e = b.read(&mut r, 100).unwrap_err();
        assert_eq!(TooLarge::in_io(&e), Some(TooLarge { limit: 10 }));
        assert_eq!(r.taken, 7, "stops one byte past what is left");
        assert_eq!(b.used(), 4);

        assert_eq!(b.read(&b"123456"[..], 100).unwrap(), b"123456");
        assert_eq!(b.remaining(), 0);
    }
}
