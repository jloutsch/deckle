// SPDX-License-Identifier: GPL-3.0-or-later
//! Batch bind: several EPUBs into one book (docs/superpowers/specs/2026-10-23-batch-bind-design.md).
//!
//! Each part keeps its own files, styles and links: everything under its OPF folder is copied
//! into `OEBPS/pNN/` with the same relative paths, so nothing inside a part needs rewriting. The
//! new package has every part's manifest (ids prefixed), their spines one after another, and a
//! contents page with one entry per part and that part's own contents nested under it.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::epub::{EpubReader, join, percent_decode};
use crate::inspect::{NO_TITLE_WARNING, inspect};

/// One part of the bound book.
#[derive(Clone, Debug)]
pub struct Part {
    pub epub: PathBuf,
    /// The part's entry in the contents; its own title when `None`.
    pub title: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BindOptions {
    pub title: String,
    /// The author; when `None`, the one author every part shares, if they share one.
    pub author: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BindReport {
    pub title: String,
    pub author: Option<String>,
    /// The contents entry of each part, in order.
    pub parts: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum BindError {
    #[error("nothing to bind: give at least two files")]
    TooFew,
    #[error("{0}: {1}")]
    Part(String, String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One manifest item of a part.
struct Item {
    id: String,
    href: String,
    media_type: String,
    properties: String,
}

/// A spine entry: the item's id and whether it's in the linear reading order.
type ItemRef = (String, bool);

fn manifest_and_spine(opf: &str) -> Result<(Vec<Item>, Vec<ItemRef>), String> {
    let doc = deckle_limits::parse_xml(opf, Default::default()).map_err(|e| e.to_string())?;
    let attr = |n: roxmltree::Node, name: &str| {
        n.attributes()
            .find(|a| a.name() == name)
            .map(|a| a.value().to_owned())
            .unwrap_or_default()
    };
    let items = doc
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .map(|n| Item {
            id: attr(n, "id"),
            href: attr(n, "href"),
            media_type: attr(n, "media-type"),
            properties: attr(n, "properties"),
        })
        .collect();
    let spine = doc
        .descendants()
        .filter(|n| n.has_tag_name("itemref"))
        .map(|n| (attr(n, "idref"), attr(n, "linear") != "no"))
        .collect();
    Ok((items, spine))
}

/// Files a part's `META-INF/encryption.xml` obfuscates (fonts, keyed to that book's identifier):
/// they'd be garbage under the new one, so they're left out.
fn obfuscated(reader: &mut EpubReader) -> HashSet<String> {
    let Ok(xml) = reader.read_string("META-INF/encryption.xml") else {
        return HashSet::new();
    };
    let Ok(doc) = deckle_limits::parse_xml(&xml, Default::default()) else {
        return HashSet::new();
    };
    doc.descendants()
        .filter(|n| n.has_tag_name("CipherReference"))
        .filter_map(|n| n.attribute("URI"))
        .map(percent_decode)
        .collect()
}

/// Nested `<ol>` lists from (depth from 0, item html), in order.
fn nest(items: &[(u8, String)]) -> String {
    let mut out = String::from("<ol>");
    let mut depth = 0u8;
    for (i, (d, html)) in items.iter().enumerate() {
        if *d > depth && i > 0 {
            while depth < *d {
                out.push_str("<ol>");
                depth += 1;
            }
        } else {
            if i > 0 {
                out.push_str("</li>");
            }
            while depth > *d {
                out.push_str("</ol></li>");
                depth -= 1;
            }
        }
        out.push_str("<li>");
        out.push_str(html);
    }
    out.push_str("</li>");
    while depth > 0 {
        out.push_str("</ol></li>");
        depth -= 1;
    }
    out.push_str("</ol>");
    out
}

/// Binds `parts`, in order, into one EPUB at `out`.
pub fn bind(parts: &[Part], opts: &BindOptions, out: &Path) -> Result<BindReport, BindError> {
    assemble(parts, opts, out, None)
}

/// Optional series apparatus. All text comes from the volumes in reading order.
pub struct Omnibus {
    pub sans: bool,
    pub endings: Vec<String>,
    pub people: std::collections::BTreeMap<String, Vec<usize>>,
}

fn leaf(title: &str, body: &str, css: &str) -> Vec<u8> {
    format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>{}</title><style>{css}</style></head><body>{body}</body></html>"#,escape(title)).into_bytes()
}

/// Give generated editions an identifiable cover on the reader's home screen.
pub fn edition_cover(title: &str, author: &str) -> Option<Vec<u8>> {
    let text = deckle_cover::CoverText {
        title: title.chars().take(160).collect(),
        authors: vec![author.chars().take(100).collect()],
        series: None,
    };
    deckle_cover::render(&text, deckle_cover::Template::choose(title, &text))
        .ok()
        .map(|c| c.jpeg)
}

pub fn assemble(
    parts: &[Part],
    opts: &BindOptions,
    out: &Path,
    series: Option<&Omnibus>,
) -> Result<BindReport, BindError> {
    let font = if series.is_some_and(|s| s.sans) {
        "sans-serif"
    } else {
        "serif"
    };
    let css = format!(
        "body,body p,body h1,body h2,body h3,body span{{font-family:{font}!important}}body p{{line-height:1.5!important}}h1{{border-top:3px double;padding-top:.6em}}img{{max-width:100%;max-height:60vh}}"
    );
    if parts.len() < 2 {
        return Err(BindError::TooFew);
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut contents: Vec<(u8, String)> = Vec::new();
    let mut report = BindReport::default();
    let mut authors: Vec<Vec<String>> = Vec::new();
    let mut language = String::new();
    for (n, part) in parts.iter().enumerate() {
        let name = part.epub.display().to_string();
        let fail = |e: String| BindError::Part(name.clone(), e);
        let info = inspect(&part.epub).map_err(|e| fail(e.to_string()))?;
        let mut reader = EpubReader::open(&part.epub).map_err(|e| fail(e.to_string()))?;
        let opf = reader
            .read_string(&reader.opf_path.clone())
            .map_err(|e| fail(e.to_string()))?;
        let (items, itemrefs) = manifest_and_spine(&opf).map_err(fail)?;
        let skip = obfuscated(&mut reader);
        let prefix = format!("p{:02}/", n + 1);
        let id = |i: &str| format!("p{:02}-{i}", n + 1);
        if language.is_empty() {
            language = info.language.clone();
        }
        authors.push(info.creators.iter().map(|c| c.name.clone()).collect());

        // The part's own files, its nav and NCX aside (the bound book has one contents).
        let mut kept: HashSet<String> = HashSet::new();
        for item in &items {
            let is_nav = item.properties.split_whitespace().any(|p| p == "nav");
            if is_nav || item.media_type == "application/x-dtbncx+xml" || item.href.is_empty() {
                continue;
            }
            let zip_name = reader.resolve(&item.href);
            if skip.contains(&zip_name) {
                report.warnings.push(format!(
                    "{}: left out an obfuscated font ({}); its text uses the reader's font",
                    info.title, item.href
                ));
                continue;
            }
            let Ok(mut bytes) = reader.read_bytes(&zip_name) else {
                report
                    .warnings
                    .push(format!("{}: {} is missing", info.title, item.href));
                continue;
            };
            let rel = join(
                "",
                &percent_decode(item.href.split('#').next().unwrap_or("")),
            );
            if series.is_some()
                && item.media_type == "application/xhtml+xml"
                && let Ok(doc) = std::str::from_utf8(&bytes)
                && let Some(pos) = doc.rfind("</head>")
            {
                bytes.splice(pos..pos, format!("<style>{css}</style>").bytes());
            }
            files.push((format!("OEBPS/{prefix}{rel}"), bytes));
            kept.insert(item.id.clone());
            // Cover-image and nav properties belong to the part, not to the bound book.
            let props: Vec<&str> = item
                .properties
                .split_whitespace()
                .filter(|p| *p != "cover-image" && *p != "nav")
                .collect();
            manifest.push_str(&format!(
                "<item id=\"{}\" href=\"{}{}\" media-type=\"{}\"{}/>",
                escape(&id(&item.id)),
                prefix,
                escape(&item.href),
                escape(&item.media_type),
                if props.is_empty() {
                    String::new()
                } else {
                    format!(" properties=\"{}\"", props.join(" "))
                }
            ));
        }
        if series.is_some() {
            spine.push_str(&format!(r#"<itemref idref="volume{n}"/>"#));
        }
        let mut first: Option<String> = None;
        for (idref, linear) in &itemrefs {
            if !kept.contains(idref) {
                continue;
            }
            if first.is_none() {
                first = items
                    .iter()
                    .find(|i| &i.id == idref)
                    .map(|i| format!("{prefix}{}", i.href));
            }
            spine.push_str(&format!(
                "<itemref idref=\"{}\"{}/>",
                escape(&id(idref)),
                if *linear { "" } else { " linear=\"no\"" }
            ));
        }
        let Some(first) = first else {
            return Err(fail("it has no pages".into()));
        };
        let title = part.title.clone().unwrap_or_else(|| {
            if info.warnings.iter().any(|w| w == NO_TITLE_WARNING) {
                part.epub
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            } else {
                info.title.clone()
            }
        });
        let first = if let Some(extra) = series {
            let mut body = format!("<small>BOOK {}</small><h1>{}</h1>", n + 1, escape(&title));
            if let Some(href) = info.cover_href.as_ref()
                && items
                    .iter()
                    .any(|i| &i.href == href && kept.contains(&i.id))
            {
                body.push_str(&format!(
                    r#"<img src="{prefix}{}" alt="Volume cover"/>"#,
                    escape(href)
                ));
            }
            if n > 0
                && let Some(last) = extra.endings.get(n - 1).filter(|t| !t.is_empty())
            {
                body.push_str(&format!(
                    "<h2>Where we left off</h2><p>From {}</p><blockquote>{}</blockquote>",
                    escape(&report.parts[n - 1]),
                    escape(last)
                ));
            }
            body.push_str(&format!(
                r#"<p><a href="{}">Begin reading</a></p>"#,
                escape(&first)
            ));
            manifest.push_str(&format!(r#"<item id="volume{n}" href="volume{n}.xhtml" media-type="application/xhtml+xml"/>"#));
            files.push((format!("OEBPS/volume{n}.xhtml"), leaf(&title, &body, &css)));
            format!("volume{n}.xhtml")
        } else {
            first
        };
        contents.push((
            0,
            format!("<a href=\"{}\">{}</a>", escape(&first), escape(&title)),
        ));
        // The part's own contents under it, one level deep below its title. A single entry
        // that just repeats the part (an article's one heading) adds nothing.
        let own: Vec<_> = info.toc.iter().filter(|t| t.depth <= 1).collect();
        if own.len() > 1 || series.is_some() {
            for t in own {
                contents.push((
                    1 + t.depth,
                    format!(
                        "<a href=\"{prefix}{}\">{}</a>",
                        escape(&t.href),
                        escape(&t.title)
                    ),
                ));
            }
        }
        report.parts.push(title);
    }

    if let Some(extra) = series
        && !extra.people.is_empty()
    {
        let mut body = String::from(
            "<h1>Character index</h1><p>Likely names by volume, detected from the text.</p>",
        );
        for (name, books) in &extra.people {
            body.push_str(&format!("<p><strong>{}</strong> · ", escape(name)));
            for &n in books {
                if n < parts.len() {
                    body.push_str(&format!(r#"<a href="volume{n}.xhtml">Book {}</a> "#, n + 1));
                }
            }
            body.push_str("</p>");
        }
        files.push((
            "OEBPS/index.xhtml".into(),
            leaf("Character index", &body, &css),
        ));
        manifest.push_str(
            r#"<item id="people" href="index.xhtml" media-type="application/xhtml+xml"/>"#,
        );
        spine.push_str(r#"<itemref idref="people"/>"#);
        contents.push((0, r#"<a href="index.xhtml">Character index</a>"#.into()));
    }
    let author = opts.author.clone().or_else(|| {
        let first = authors.first()?.clone();
        (!first.is_empty() && authors.iter().all(|a| *a == first)).then(|| first.join(", "))
    });
    if series.is_some()
        && let Some(jpeg) = edition_cover(&opts.title, author.as_deref().unwrap_or_default())
    {
        manifest.push_str(r#"<item id="jacket" href="jacket.jpg" media-type="image/jpeg" properties="cover-image"/>"#);
        files.push(("OEBPS/jacket.jpg".into(), jpeg));
    }
    let language = if language.is_empty() {
        "en".into()
    } else {
        language
    };
    let identifier = {
        let mut h = Sha256::new();
        h.update(opts.title.as_bytes());
        if series.is_some() {
            for (_, bytes) in &files {
                h.update(bytes);
            }
        }
        for p in &report.parts {
            h.update(b"|");
            h.update(p.as_bytes());
        }
        let hex: String = h.finalize()[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("urn:deckle:bind:{hex}")
    };
    let nav = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" \
         xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\" lang=\"{lang}\"><head>\
         <title>Contents</title></head><body><nav epub:type=\"toc\" id=\"toc\"><h1>Contents</h1>{}\
         </nav></body></html>\n",
        nest(&contents),
        lang = escape(&language)
    );
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\" xml:lang=\"{lang}\">\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"uid\">{identifier}</dc:identifier>\
         <dc:title>{title}</dc:title>{creator}\
         <dc:language>{lang}</dc:language>\
         <meta property=\"dcterms:modified\">2000-01-01T00:00:00Z</meta>\
         </metadata><manifest>\
         <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\
         {manifest}</manifest><spine>{spine}</spine></package>",
        lang = escape(&language),
        title = escape(&opts.title),
        creator = author
            .as_deref()
            .map(|a| format!("<dc:creator>{}</dc:creator>", escape(a)))
            .unwrap_or_default(),
    );

    let out_file = std::fs::File::create(out)?;
    let mut zip = zip::ZipWriter::new(out_file);
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let err = |e: zip::result::ZipError| BindError::Io(std::io::Error::other(e));
    zip.start_file("mimetype", stored).map_err(err)?;
    zip.write_all(b"application/epub+zip")?;
    zip.start_file("META-INF/container.xml", deflated)
        .map_err(err)?;
    zip.write_all(
        b"<?xml version=\"1.0\"?>\n<container version=\"1.0\" \
          xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile \
          full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\
          </rootfiles></container>\n",
    )?;
    zip.start_file("OEBPS/content.opf", deflated).map_err(err)?;
    zip.write_all(opf.as_bytes())?;
    zip.start_file("OEBPS/nav.xhtml", deflated).map_err(err)?;
    zip.write_all(nav.as_bytes())?;
    let mut written: HashSet<String> = HashSet::new();
    for (name, bytes) in &files {
        if !written.insert(name.clone()) {
            continue;
        }
        zip.start_file(name.as_str(), deflated).map_err(err)?;
        zip.write_all(bytes)?;
    }
    zip.finish().map_err(err)?;

    report.title = opts.title.clone();
    report.author = author;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::nest;

    #[test]
    fn contents_nest_parts_and_their_chapters() {
        let items = [
            (0, "a".to_owned()),
            (1, "a1".to_owned()),
            (1, "a2".to_owned()),
            (0, "b".to_owned()),
        ];
        assert_eq!(
            nest(&items),
            "<ol><li>a<ol><li>a1</li><li>a2</li></ol></li><li>b</li></ol>"
        );
    }
}
