// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal EPUB container access shared by the pipeline stages.

use std::io::{Read, Seek};
use std::path::Path;

use deckle_limits::{Budget, MAX_BOOK_BYTES, MAX_ENTRY_BYTES, TooLarge, read_capped};

/// What can go wrong opening or reading an EPUB archive.
#[derive(Debug, thiserror::Error)]
pub enum InspectError {
    #[error("not a zip/EPUB file")]
    NotZip,
    #[error("EPUB has no META-INF/container.xml")]
    NoContainerXml,
    #[error("EPUB has no package document (OPF)")]
    NoOpf,
    #[error(
        "EPUB is DRM-protected (META-INF/encryption.xml); only DRM-free books can be converted"
    )]
    Drm,
    #[error("XML error: {0}")]
    Xml(String),
    #[error("missing file in EPUB: {0}")]
    MissingFile(String),
    #[error("I/O error: {0}")]
    Io(std::io::Error),
    #[error("this book unpacks to {0}")]
    TooLarge(deckle_limits::TooLarge),
    #[error("a file in this book unpacks to {0}")]
    EntryTooLarge(deckle_limits::TooLarge),
}

/// Most bytes `META-INF/container.xml` and `META-INF/encryption.xml` may hold; each is refused
/// past it before it is parsed. Real ones hold a few KB.
const MAX_META_INF_BYTES: u64 = 1024 * 1024;

/// `f`, the entry `name` of `META-INF`, read whole within [`MAX_META_INF_BYTES`].
fn read_meta_inf(f: impl Read, name: &str) -> Result<Vec<u8>, InspectError> {
    read_capped(f, MAX_META_INF_BYTES).map_err(|e| match TooLarge::in_io(&e) {
        Some(t) => InspectError::Xml(format!("{name} is {t}")),
        None => InspectError::Io(e),
    })
}

/// An EPUB opened for reading: zip archive plus the OPF location.
pub struct EpubReader {
    pub zip: zip::ZipArchive<std::fs::File>,
    pub opf_path: String,
    pub opf_dir: String,
    /// Most bytes one entry may unpack to; [`read_string`](Self::read_string) and
    /// [`read_bytes`](Self::read_bytes) stop there.
    entry_limit: u64,
    /// Most bytes the whole book may unpack to, checked against the declared sizes at open.
    book_limit: u64,
}

impl EpubReader {
    /// Opens the EPUB at `path`, refusing one whose entries declare more than
    /// [`MAX_ENTRY_BYTES`] each or [`MAX_BOOK_BYTES`] together.
    pub fn open(path: &Path) -> Result<Self, InspectError> {
        Self::open_with(path, MAX_ENTRY_BYTES, MAX_BOOK_BYTES)
    }

    pub fn open_with(path: &Path, entry_limit: u64, book_limit: u64) -> Result<Self, InspectError> {
        let file = std::fs::File::open(path).map_err(InspectError::Io)?;
        let mut zip = zip::ZipArchive::new(file).map_err(|_| InspectError::NotZip)?;
        // `zip` stops each entry at its declared size, so these bound every later read.
        check_declared_sizes(&zip, entry_limit, book_limit)
            .map_err(|e| too_large(e, entry_limit))?;
        if let Ok(mut f) = zip.by_name("META-INF/encryption.xml") {
            let bytes = match read_meta_inf(&mut f, "META-INF/encryption.xml") {
                Err(e @ InspectError::Xml(_)) => return Err(e),
                read => read.unwrap_or_default(),
            };
            let xml = String::from_utf8_lossy(&bytes);
            // Refused for its depth or entities, it says so rather than counting as DRM.
            if let Err(
                e @ (deckle_limits::XmlError::TooDeep | deckle_limits::XmlError::EntityMarkup),
            ) = deckle_limits::parse_xml(&xml, Default::default())
            {
                return Err(InspectError::Xml(format!("META-INF/encryption.xml: {e}")));
            }
            if encryption_is_drm(&xml) {
                return Err(InspectError::Drm);
            }
        }
        let container = {
            let f = zip
                .by_name("META-INF/container.xml")
                .map_err(|_| InspectError::NoContainerXml)?;
            utf8(read_meta_inf(f, "META-INF/container.xml")?)?
        };
        let doc = deckle_limits::parse_xml(&container, Default::default())
            .map_err(|e| InspectError::Xml(e.to_string()))?;
        let opf_path = doc
            .descendants()
            .find(|n| n.has_tag_name("rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .ok_or(InspectError::NoOpf)?
            .to_owned();
        if zip.by_name(&opf_path).is_err() {
            return Err(InspectError::NoOpf);
        }
        let opf_dir = match opf_path.rfind('/') {
            Some(i) => opf_path[..i + 1].to_owned(),
            None => String::new(),
        };
        Ok(EpubReader {
            zip,
            opf_path,
            opf_dir,
            entry_limit,
            book_limit,
        })
    }

    /// Most bytes one entry may unpack to.
    pub fn entry_limit(&self) -> u64 {
        self.entry_limit
    }

    /// Most bytes the whole book may unpack to.
    pub fn book_limit(&self) -> u64 {
        self.book_limit
    }

    pub fn read_string(&mut self, name: &str) -> Result<String, InspectError> {
        let mut f = self
            .zip
            .by_name(name)
            .map_err(|_| InspectError::MissingFile(name.to_owned()))?;
        read_text(&mut f, self.entry_limit)
    }

    pub fn read_bytes(&mut self, name: &str) -> Result<Vec<u8>, InspectError> {
        let mut f = self
            .zip
            .by_name(name)
            .map_err(|_| InspectError::MissingFile(name.to_owned()))?;
        read_entry(&mut f, self.entry_limit)
    }

    /// The first `n` bytes of `name`, fewer when it is shorter; the rest is not read.
    pub fn read_prefix(&mut self, name: &str, n: u64) -> Result<Vec<u8>, InspectError> {
        let f = self
            .zip
            .by_name(name)
            .map_err(|_| InspectError::MissingFile(name.to_owned()))?;
        let mut out = Vec::new();
        f.take(n).read_to_end(&mut out).map_err(InspectError::Io)?;
        Ok(out)
    }

    /// Resolves an href relative to the OPF directory, dropping any fragment.
    pub fn resolve(&self, href: &str) -> String {
        let href = href.split('#').next().unwrap_or("");
        let href = percent_decode(href);
        join(&self.opf_dir, &href)
    }

    pub fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(|r| r.ok().map(|c| c.into_owned()))
            .collect()
    }
}

/// Fails when an entry of `zip` declares more than `entry_limit` bytes unpacked, or all of them
/// together more than `total_limit`: the cheap check before anything is read. `zip` stops an
/// entry at its declared size, so a zip that passes cannot unpack to more.
pub fn check_declared_sizes<R: Read + Seek>(
    zip: &zip::ZipArchive<R>,
    entry_limit: u64,
    total_limit: u64,
) -> Result<(), TooLarge> {
    let mut total = Budget::new(total_limit);
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index_data(i) else {
            continue;
        };
        if entry.size() > entry_limit {
            return Err(TooLarge { limit: entry_limit });
        }
        total.add(entry.size())?;
    }
    Ok(())
}

/// Reads one opened zip entry, at most `limit` bytes.
pub fn read_entry(f: impl Read, limit: u64) -> Result<Vec<u8>, InspectError> {
    read_capped(f, limit).map_err(|e| io_error(e, limit))
}

fn read_text(f: impl Read, limit: u64) -> Result<String, InspectError> {
    utf8(read_entry(f, limit)?)
}

fn utf8(bytes: Vec<u8>) -> Result<String, InspectError> {
    String::from_utf8(bytes).map_err(|_| {
        InspectError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        ))
    })
}

/// The error for `e`, from a read capped at `entry_limit` bytes.
pub fn io_error(e: std::io::Error, entry_limit: u64) -> InspectError {
    match TooLarge::in_io(&e) {
        Some(t) => too_large(t, entry_limit),
        None => InspectError::Io(e),
    }
}

/// [`InspectError::EntryTooLarge`] when `e` is the per-entry limit, else
/// [`InspectError::TooLarge`].
pub fn too_large(e: TooLarge, entry_limit: u64) -> InspectError {
    if e.limit == entry_limit {
        InspectError::EntryTooLarge(e)
    } else {
        InspectError::TooLarge(e)
    }
}

pub fn join(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = dir
        .trim_end_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                16,
            )
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

const FONT_OBFUSCATION_ALGORITHMS: [&str; 2] = [
    "http://www.idpf.org/2008/embedding",
    "http://ns.adobe.com/pdf/enc#RC",
];
const FONT_EXTENSIONS: [&str; 6] = [".ttf", ".otf", ".woff", ".woff2", ".eot", ".dfont"];

/// True when `META-INF/encryption.xml` encrypts anything beyond obfuscated fonts (IDPF/Adobe
/// font mangling is routine in DRM-free books). Unparseable files count as DRM.
pub fn encryption_is_drm(xml: &str) -> bool {
    let Ok(doc) = deckle_limits::parse_xml(xml, Default::default()) else {
        return true;
    };
    let mut saw_any = false;
    for data in doc
        .descendants()
        .filter(|n| n.has_tag_name("EncryptedData"))
    {
        saw_any = true;
        let algorithm = data
            .descendants()
            .find(|n| n.has_tag_name("EncryptionMethod"))
            .and_then(|n| n.attribute("Algorithm"))
            .unwrap_or("");
        let uri = data
            .descendants()
            .find(|n| n.has_tag_name("CipherReference"))
            .and_then(|n| n.attribute("URI"))
            .unwrap_or("")
            .to_lowercase();
        let font_algorithm = FONT_OBFUSCATION_ALGORITHMS.contains(&algorithm);
        let font_file = FONT_EXTENSIONS.iter().any(|e| uri.ends_with(e));
        if !(font_algorithm && font_file) {
            return true;
        }
    }
    // An encryption.xml with no EncryptedData entries encrypts nothing.
    let _ = saw_any;
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::stored_epub as epub_with;

    fn file(bytes: &[u8]) -> tempfile::NamedTempFile {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), bytes).unwrap();
        f
    }

    #[test]
    fn an_entry_declaring_2_pow_60_bytes_is_refused_at_open() {
        let f = file(&epub_with(&[("big.bin", b"tiny", 1 << 60)]));
        let e = EpubReader::open(f.path()).err().unwrap();
        assert!(
            matches!(e, InspectError::EntryTooLarge(t) if t.limit == MAX_ENTRY_BYTES),
            "{e}"
        );
        assert_eq!(
            e.to_string(),
            "a file in this book unpacks to more than 256 MB"
        );
    }

    #[test]
    fn declared_sizes_past_the_book_limit_are_refused_at_open() {
        let f = file(&epub_with(&[("a.bin", b"a", 900), ("b.bin", b"b", 900)]));
        let e = EpubReader::open_with(f.path(), 1000, 1500).err().unwrap();
        assert!(
            matches!(e, InspectError::TooLarge(t) if t.limit == 1500),
            "{e}"
        );
        assert!(EpubReader::open_with(f.path(), 1000, 10_000).is_ok());
    }

    #[test]
    fn an_entry_longer_than_it_declares_is_not_read_whole() {
        // Declares 10 bytes and holds 5000: `zip` stops it at 10.
        let big = vec![b'x'; 5000];
        let f = file(&epub_with(&[("big.bin", &big, 10)]));
        let mut r = EpubReader::open_with(f.path(), 1000, 10_000).unwrap();
        let e = r.read_bytes("big.bin").unwrap_err();
        assert!(e.to_string().contains("declared"), "{e}");
    }

    #[test]
    fn a_read_stops_at_the_entry_limit() {
        let big = vec![b'x'; 5000];
        let f = file(&epub_with(&[("big.bin", &big, 5000)]));
        let mut r = EpubReader::open_with(f.path(), 10_000, 100_000).unwrap();
        r.entry_limit = 100;
        let e = r.read_bytes("big.bin").unwrap_err();
        assert!(
            matches!(e, InspectError::EntryTooLarge(t) if t.limit == 100),
            "{e}"
        );
    }

    /// `xml`, its last element closed after white space that brings it to `len` bytes.
    fn padded(xml: &str, close: &str, len: usize) -> Vec<u8> {
        let open = xml.strip_suffix(close).unwrap();
        let mut out = open.as_bytes().to_vec();
        out.resize(len - close.len(), b' ');
        out.extend(close.as_bytes());
        out
    }

    /// A one-chapter book whose `container.xml` is `container`.
    fn book_with_container(container: &[u8]) -> tempfile::NamedTempFile {
        let whole = epub_with(&[]);
        let f = file(&whole);
        let mut r = EpubReader::open(f.path()).unwrap();
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for name in ["mimetype", "content.opf", "c.xhtml"] {
            entries.push((name.to_owned(), r.read_bytes(name).unwrap()));
        }
        entries.insert(1, ("META-INF/container.xml".to_owned(), container.to_vec()));
        let refs: Vec<(&str, &[u8], u64)> = entries
            .iter()
            .map(|(n, d)| (n.as_str(), &d[..], d.len() as u64))
            .collect();
        file(&crate::fixtures::stored_zip(&refs))
    }

    const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

    #[test]
    fn a_container_xml_past_1_mib_is_refused_before_it_is_parsed() {
        let at = padded(CONTAINER, "</container>", 1 << 20);
        let f = book_with_container(&at);
        assert_eq!(EpubReader::open(f.path()).unwrap().opf_path, "content.opf");
        let over = padded(CONTAINER, "</container>", (1 << 20) + 1);
        let f = book_with_container(&over);
        let e = EpubReader::open(f.path()).err().unwrap();
        assert_eq!(
            e.to_string(),
            "XML error: META-INF/container.xml is more than 1 MB"
        );
    }

    #[test]
    fn an_encryption_xml_past_1_mib_is_refused_before_it_is_parsed() {
        let xml =
            r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"></encryption>"#;
        let at = padded(xml, "</encryption>", 1 << 20);
        let f = file(&epub_with(&[(
            "META-INF/encryption.xml",
            &at,
            at.len() as u64,
        )]));
        assert!(EpubReader::open(f.path()).is_ok());
        let over = padded(xml, "</encryption>", (1 << 20) + 1);
        let f = file(&epub_with(&[(
            "META-INF/encryption.xml",
            &over,
            over.len() as u64,
        )]));
        let e = EpubReader::open(f.path()).err().unwrap();
        assert_eq!(
            e.to_string(),
            "XML error: META-INF/encryption.xml is more than 1 MB"
        );
    }

    #[test]
    fn a_book_inside_the_limits_reads_as_before() {
        let f = file(&epub_with(&[]));
        let mut r = EpubReader::open(f.path()).unwrap();
        assert_eq!(r.opf_path, "content.opf");
        assert!(r.read_string("c.xhtml").unwrap().contains("<p>Hi.</p>"));
        assert_eq!(r.read_bytes("mimetype").unwrap(), b"application/epub+zip");
    }
}
