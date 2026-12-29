// SPDX-License-Identifier: GPL-3.0-or-later
//! Non-destructive reflowable collector's editions. Preserve source XHTML and spine links.
mod jacket;
use crate::esc;
use base64::{Engine, engine::general_purpose::STANDARD};
use deckle_core::{epub::EpubReader, inspect::inspect};
use regex::Regex;
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write, ops::Range, path::Path, sync::LazyLock};
use zip::{ZipWriter, write::SimpleFileOptions};

const PLATES: [&[u8]; 3] = [
    include_bytes!("directors_cut/plate0.jpg"),
    include_bytes!("directors_cut/plate1.jpg"),
    include_bytes!("directors_cut/plate2.jpg"),
];
const DISPLAY: &[u8] = include_bytes!("../fonts/PirataOne-Regular.ttf");
const ROMAN: &[u8] = include_bytes!("../fonts/OldStandard-Regular.ttf");
const ITALIC: &[u8] = include_bytes!("../fonts/OldStandard-Italic.ttf");
const CSS: &str = include_str!("directors_cut/press.css");
const RULE: &str = r#"<div class="dc-rule">✦　❦　✦</div>"#;
const NOTE: &str = "Bram Stoker published Dracula in 1897. Its witnesses keep their records in shorthand, letters, telegrams and even a phonograph diary. Each document carries its own limits. As you read, watch the dates and ask who could have known what, and when.\n\nThe illustrations in this edition are modern interpretations. Stoker’s text follows the supplied edition.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub imprint: String,
    pub green: bool,
    pub plate: u8,
    pub illustrated: bool,
    pub initials: bool,
    pub introduction: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Proof {
    pub fingerprint: String,
    pub chapters: usize,
    pub jacket: String,
    pub source_cover: String,
    pub title_leaf: String,
    pub introduction: String,
    pub opening: String,
    pub original: String,
    pub css: String,
}

fn xml(s: &str) -> Result<roxmltree::Document<'_>, String> {
    deckle_limits::parse_xml(
        s,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Invalid EPUB markup: {e}"))
}
fn content(n: Node) -> String {
    n.descendants()
        .filter(|x| x.is_text())
        .filter_map(|x| x.text())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn insert(pos: usize, s: String) -> (Range<usize>, String) {
    (pos..pos, s)
}
fn edit(s: &str, mut changes: Vec<(Range<usize>, String)>) -> Result<String, String> {
    changes.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    for (r, text) in changes {
        out.push_str(s.get(at..r.start).ok_or("Overlapping chapter markup")?);
        out.push_str(&text);
        at = r.end;
    }
    out.push_str(&s[at..]);
    xml(&out)?;
    Ok(out)
}
fn close(s: &str, node: Node) -> Result<usize, String> {
    let r = node.range();
    s[r.clone()]
        .rfind("</")
        .map(|i| r.start + i)
        .ok_or_else(|| "Missing closing tag".into())
}
fn data(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}
fn plate(i: usize) -> String {
    format!("plate{i}.jpg")
}
fn page(title: &str, body: &str) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en"><head><title>{}</title><link rel="stylesheet" type="text/css" href="press.css"/></head><body>{body}</body></html>"#,
        esc(title)
    )
}

#[derive(Default)]
struct Sample {
    count: usize,
    dracula: bool,
    original: String,
    opening: String,
}
fn decorate(
    s: &str,
    prefix: &str,
    d: &Design,
    sample: &mut Sample,
) -> Result<Option<String>, String> {
    static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(chapter\b|part\s+[0-9IVX]+\b|book\s+[0-9IVX]+\b|[IVXLCDM]+\.?$|[0-9]+\.?$)",
        )
        .unwrap()
    });
    let doc = xml(s)?;
    let mut edits = vec![];
    for h in doc
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "h1" | "h2" | "h3"))
    {
        let heading = content(h);
        if !NUMBERED.is_match(&heading)
            && !h.ancestors().any(|a| {
                a.attributes().any(|attr| {
                    attr.name() == "type" && attr.value().split_whitespace().any(|v| v == "chapter")
                })
            })
        {
            continue;
        }
        let Some(p) = h
            .next_siblings()
            .skip(1)
            .take_while(|n| !matches!(n.tag_name().name(), "h1" | "h2" | "h3"))
            .find(|n| n.has_tag_name("p") && content(*n).chars().count() > 70)
        else {
            continue;
        };
        // The first four journals travel into the mountains and castle.
        // Keep the maritime vignette for Whitby and the later voyage.
        let index = if sample.dracula {
            match sample.count + 1 {
                1 | 16 | 19 | 22 | 26 | 27 => 2,
                5..=8 | 11 | 13 | 17 | 24 | 25 => 1,
                _ => 0,
            }
        } else {
            [2, 0, 1][sample.count % 3]
        };
        let art = if d.illustrated {
            format!(r#"<img src="{prefix}{}" alt=""/>"#, plate(index))
        } else {
            String::new()
        };
        let start = format!(r#"<div class="dc-head">{art}"#);
        let finish = format!("{RULE}</div>");
        edits.push(insert(h.range().start, start.clone()));
        edits.push(insert(h.range().end, finish.clone()));
        if d.initials {
            if let Some(class) = p.attribute_node("class") {
                edits.push(insert(class.range_value().end, " dc-initial".into()));
            } else {
                edits.push(insert(
                    p.range().start + 1 + p.tag_name().name().len(),
                    r#" class="dc-initial""#.into(),
                ));
            }
        }
        if sample.count == 0 {
            // Only quoted text enters the sandbox. Do not copy source scripts, styles or URLs.
            let heading_html = h
                .children()
                .map(|n| match n.tag_name().name() {
                    "br" => "<br/>".into(),
                    "small" => format!("<small>{}</small>", esc(&content(n))),
                    _ => esc(&content(n)),
                })
                .collect::<String>();
            let head = format!("<h2>{heading_html}</h2>");
            let lead = esc(&content(p).chars().take(950).collect::<String>());
            let between = h
                .next_siblings()
                .skip(1)
                .take_while(|n| *n != p)
                .filter(|n| n.has_tag_name("p"))
                .take(3)
                .map(|n| {
                    format!(
                        "<p style=\"text-align:center\"><i>{}</i></p>",
                        esc(&content(n))
                    )
                })
                .collect::<String>();
            sample.original = format!("{head}{between}<p>{lead}</p>");
            let class = if d.initials { "dc-initial" } else { "" };
            sample.opening =
                format!(r#"{start}{head}{finish}{between}<p class="{class}">{lead}</p>"#).replace(
                    &format!("{prefix}{}", plate(index)),
                    &data("image/jpeg", PLATES[index]),
                );
        }
        sample.count += 1;
    }
    if edits.is_empty() {
        return Ok(None);
    }
    let head = doc
        .descendants()
        .find(|n| n.has_tag_name("head"))
        .ok_or("Missing chapter head")?;
    edits.push(insert(
        close(s, head)?,
        format!(r#"<link rel="stylesheet" type="text/css" href="{prefix}press.css"/>"#),
    ));
    Ok(Some(edit(s, edits)?))
}

type Files = BTreeMap<String, Vec<u8>>;
fn package(s: &str, files: &Files, intro: bool, uid: &str) -> Result<String, String> {
    let doc = xml(s)?;
    let root = doc.root_element();
    let element = |name: &str| {
        root.children()
            .find(|n| n.has_tag_name(name))
            .ok_or("Missing EPUB package section")
    };
    let metadata = element("metadata")?;
    let manifest = element("manifest")?;
    let spine = element("spine")?;
    let modern = root
        .attribute("version")
        .is_some_and(|v| v.starts_with('3'));
    let mut edits = vec![];
    let mut items = String::new();
    for name in files.keys() {
        let (id, ext) = name.split_once('.').unwrap();
        let mime = match ext {
            "jpg" => "image/jpeg",
            "css" => "text/css",
            "ttf" if modern => "font/ttf",
            "ttf" => "application/vnd.ms-opentype",
            "svg" => "image/svg+xml",
            _ => "application/xhtml+xml",
        };
        let prop = if modern && name == "binding.jpg" {
            r#" properties="cover-image""#
        } else {
            ""
        };
        items.push_str(&format!(
            r#"<item id="dcpress-{id}" href="dcpress/{name}" media-type="{mime}"{prop}/>"#
        ));
    }
    for n in doc.descendants().filter(|n| n.is_element()) {
        if n.attribute("id")
            .is_some_and(|id| id.starts_with("dcpress-"))
        {
            return Err("This book is already a Director’s Cut.".into());
        }
        if n.has_tag_name("meta") && n.attribute("name") == Some("cover") {
            edits.push((n.range(), String::new()));
        }
        if let Some(prop) = n
            .attribute_node("properties")
            .filter(|a| a.value().split_whitespace().any(|v| v == "cover-image"))
        {
            let rest = prop
                .value()
                .split_whitespace()
                .filter(|v| *v != "cover-image")
                .collect::<Vec<_>>()
                .join(" ");
            if rest.is_empty() {
                edits.push((prop.range(), String::new()));
            } else {
                edits.push((prop.range_value(), esc(&rest)));
            }
        }
        if n.has_tag_name("reference")
            && n.attribute("type") == Some("cover")
            && let Some(href) = n.attribute_node("href")
        {
            edits.push((href.range_value(), "dcpress/jacket.xhtml".into()));
        }
    }
    let identifier = root
        .attribute_node("unique-identifier")
        .ok_or("Missing book identifier")?;
    edits.push((identifier.range_value(), "dcpress-id".into()));
    edits.push(insert(close(s,metadata)?,format!(r#"<dc:identifier xmlns:dc="http://purl.org/dc/elements/1.1/" id="dcpress-id">{uid}</dc:identifier><meta name="cover" content="dcpress-binding"/>"#)));
    edits.push(insert(close(s, manifest)?, items));
    let first = spine
        .children()
        .find(|n| n.has_tag_name("itemref"))
        .ok_or("Empty spine")?;
    let mut front = String::from(
        r#"<itemref idref="dcpress-jacket"/><itemref idref="dcpress-endpaper"/><itemref idref="dcpress-title"/>"#,
    );
    if intro {
        front.push_str(r#"<itemref idref="dcpress-preface"/>"#)
    }
    // Gutenberg uses a separate cover wrapper. Keep it as an archival leaf.
    let rear = if first.attribute("idref") == Some("coverpage-wrapper") {
        edits.push((first.range(), front));
        &s[first.range()]
    } else {
        edits.push(insert(first.range().start, front));
        ""
    };
    edits.push(insert(
        close(s, spine)?,
        format!(r#"{rear}<itemref idref="dcpress-credits"/><itemref idref="dcpress-rear"/>"#),
    ));
    edit(s, edits)
}

fn assets(title: &str, author: &str, d: &Design, note: &str) -> Result<Files, String> {
    let mut files = Files::new();
    let name = esc(title);
    let by = esc(author);
    let imprint = esc(&d.imprint);
    let art = plate(d.plate as usize);
    let title_html = format!(
        r#"<div class="dc-leaf"><p>THE DIRECTOR’S CUT</p><h1>{name}</h1><h2>{by}</h2>{RULE}<img src="{art}" alt=""/><p>{imprint}</p></div>"#
    );
    files.insert("binding.jpg".into(), jacket::render(title, author, d)?);
    files.insert("jacket.xhtml".into(),page("Cover",&format!(r#"<div style="text-align:center"><img src="binding.jpg" style="max-width:100%;max-height:90vh" alt="{name} · {by}"/></div>"#)).into_bytes());
    files.insert(
        "title.xhtml".into(),
        page("Title page", &title_html).into_bytes(),
    );
    if !note.is_empty() {
        files.insert(
            "preface.xhtml".into(),
            page(
                "Editor’s note",
                &format!(
                    r#"<div class="dc-note"><h1>Editor’s note</h1>{RULE}<p>{}</p></div>"#,
                    esc(note)
                ),
            )
            .into_bytes(),
        );
    }
    files.insert(
        "damask.svg".into(),
        include_str!("directors_cut/endpaper.svg")
            .replace("#430a17", if d.green { "#0c2a24" } else { "#430a17" })
            .into_bytes(),
    );
    for leaf in ["endpaper", "rear"] {
        files.insert(
            format!("{leaf}.xhtml"),
            page(
                "Endpaper",
                r#"<div><img src="damask.svg" style="width:100%" alt=""/></div>"#,
            )
            .into_bytes(),
        );
    }
    let licenses = [
        include_str!("../fonts/PirataOne-OFL.txt"),
        include_str!("../fonts/OldStandard-OFL.txt"),
    ]
    .join("\n");
    let colophon = format!(
        r#"<div class="dc-note"><h1>Colophon</h1>{RULE}<p>Victorian Gothic · The Director’s Cut</p><p>{imprint}</p><p>Set in Old Standard and Pirata One. The decorative plates were generated with AI for Deckle. The binding, endpapers and editorial additions belong to this edition.</p><h2>Font licenses</h2><p>{}</p></div>"#,
        esc(&licenses)
    );
    files.insert(
        "credits.xhtml".into(),
        page("Colophon", &colophon).into_bytes(),
    );
    for (i, bytes) in PLATES.iter().enumerate() {
        if d.illustrated || i == d.plate as usize {
            files.insert(plate(i), bytes.to_vec());
        }
    }
    for (name, bytes) in [
        ("roman.ttf", ROMAN),
        ("display.ttf", DISPLAY),
        ("italic.ttf", ITALIC),
        ("press.css", CSS.as_bytes()),
    ] {
        files.insert(name.into(), bytes.to_vec());
    }
    Ok(files)
}

fn fingerprint(path: &Path, d: &Design) -> Result<String, String> {
    let mut h = Sha256::new();
    h.update(serde_json::to_vec(d).map_err(|e| e.to_string())?);
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose an EPUB file.".into());
    }
    let mut buf = [0u8; 32768];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn write_book(
    reader: &mut EpubReader,
    changes: &mut Files,
    destination: &Path,
) -> Result<(), String> {
    if destination.exists()
        || !destination
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose a new .epub filename. Existing books are never replaced.".into());
    }
    let folder = destination.parent().ok_or("Missing output folder")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(temp.as_file_mut());
    let fail = |e: zip::result::ZipError| e.to_string();
    writer
        .start_file(
            "mimetype",
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(fail)?;
    writer
        .write_all(b"application/epub+zip")
        .map_err(|e| e.to_string())?;
    for i in 0..reader.zip.len() {
        let f = reader.zip.by_index(i).map_err(fail)?;
        let name = f.name().map_err(fail)?;
        if name != "mimetype" && !changes.contains_key(name.as_ref()) {
            writer.raw_copy_file(f).map_err(fail)?;
        }
    }
    for (path, bytes) in changes.iter() {
        let method = if path.ends_with(".jpg") {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        writer
            .start_file(
                path,
                SimpleFileOptions::default().compression_method(method),
            )
            .map_err(fail)?;
        writer.write_all(bytes).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(fail)?;
    inspect(temp.path()).map_err(|e| e.to_string())?;
    temp.persist_noclobber(destination)
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

pub fn create(path: &str, design: Design, save: Option<(&str, &str)>) -> Result<Proof, String> {
    let path = Path::new(path);
    let d = &design;
    if d.plate > 2
        || d.imprint.chars().count() > 60
        || d.introduction
            .as_ref()
            .is_some_and(|s| s.chars().count() > 4000)
    {
        return Err("Invalid edition settings.".into());
    }
    if !path
        .extension()
        .is_some_and(|p| p.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose a reflowable EPUB.".into());
    }
    let hash = fingerprint(path, d)?;
    if save.is_some_and(|(_, expected)| expected != hash) {
        return Err("The book or design changed. Preview it again.".into());
    }
    let info = inspect(path).map_err(|e| e.to_string())?;
    if info.fixed_layout {
        return Err("Fixed-layout books cannot be restyled.".into());
    }
    let mut reader = EpubReader::open(path).map_err(|e| e.to_string())?;
    let base = reader.opf_dir.clone();
    let dir = format!("{base}dcpress/");
    if reader.names().iter().any(|s| {
        s.starts_with(&dir) || s == "META-INF/encryption.xml" || s == "META-INF/signatures.xml"
    }) {
        return Err(
            "Choose an unsigned, unencrypted EPUB without an existing Director’s Cut.".into(),
        );
    }
    let author = info
        .creators
        .iter()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let dracula = info.title.eq_ignore_ascii_case("Dracula") && author.contains("Stoker");
    let note = d
        .introduction
        .as_deref()
        .unwrap_or(if dracula { NOTE } else { "" });
    let mut sample = Sample {
        dracula,
        ..Sample::default()
    };
    let mut changes = Files::new();
    for href in &info.spine {
        let name = reader.resolve(href);
        if changes.contains_key(&name) || !name.ends_with("html") && !name.ends_with(".htm") {
            continue;
        }
        let s = reader.read_string(&name).map_err(|e| e.to_string())?;
        let prefix = format!("{}{}", "../".repeat(name.matches('/').count()), dir);
        if let Some(out) = decorate(&s, &prefix, d, &mut sample)? {
            changes.insert(name, out.into_bytes());
        }
    }
    if sample.count == 0 {
        return Err("No supported chapter headings with prose found.".into());
    }
    let files = assets(&info.title, &author, d, note)?;
    let opf = reader.opf_path.clone();
    let mut raw = reader.read_string(&opf).map_err(|e| e.to_string())?;
    let uid = format!("urn:sha256:{hash}");
    // EPUB 3 books may also carry a legacy NCX. Its identifier must agree with the OPF.
    for item in xml(&raw)?.descendants().filter(|n| n.has_tag_name("item")) {
        let Some(href) = item.attribute("href") else {
            continue;
        };
        let ncx = item.attribute("media-type") == Some("application/x-dtbncx+xml");
        let nav = item
            .attribute("properties")
            .is_some_and(|s| s.split_whitespace().any(|p| p == "nav"));
        if !ncx && !nav {
            continue;
        }
        let name = reader.resolve(href);
        let source = match changes.get(&name) {
            Some(v) => String::from_utf8(v.clone()).map_err(|e| e.to_string())?,
            None => reader.read_string(&name).map_err(|e| e.to_string())?,
        };
        let mut edits = vec![];
        for n in xml(&source)?.descendants() {
            if ncx
                && n.has_tag_name("meta")
                && n.attribute("name") == Some("dtb:uid")
                && let Some(a) = n.attribute_node("content")
            {
                edits.push((a.range_value(), uid.clone()));
            }
            // EPUBCheck disallows aria-label here. Give the toc a real heading instead.
            if nav
                && n.has_tag_name("nav")
                && n.attribute("role") == Some("doc-toc")
                && let Some(a) = n.attribute_node("aria-label")
                && let Some(list) = n
                    .children()
                    .find(Node::is_element)
                    .filter(|v| v.has_tag_name("ol"))
            {
                edits.push((a.range(), String::new()));
                edits.push(insert(
                    list.range().start,
                    format!("<h2>{}</h2>", esc(a.value())),
                ));
            }
        }
        if !edits.is_empty() {
            changes.insert(name, edit(&source, edits)?.into_bytes());
        }
    }
    raw = package(&raw, &files, !note.is_empty(), &uid)?;
    changes.insert(opf, raw.into_bytes());
    let mut proof = Proof {
        fingerprint: hash,
        chapters: sample.count,
        original: sample.original,
        opening: sample.opening,
        introduction: note.into(),
        title_leaf: String::new(),
        jacket: String::new(),
        source_cover: String::new(),
        css: String::new(),
    };
    if let Some((to, _)) = save {
        proof.opening.clear();
        proof.original.clear();
        changes.extend(files.into_iter().map(|(k, v)| (format!("{dir}{k}"), v)));
        if fingerprint(path, d)? != proof.fingerprint {
            return Err("Book changed during export.".into());
        }
        write_book(&mut reader, &mut changes, Path::new(to))?;
    } else {
        if let Some(href) = info.cover_href
            && let Ok(bytes) = reader.read_bytes(&reader.resolve(&href))
            && let Ok(img) = deckle_core::image_cap::load(&bytes)
        {
            let mut buf = Vec::new();
            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90)
                .encode_image(&img.thumbnail(850, 1200).to_rgb8())
                .is_ok()
            {
                proof.source_cover = data("image/jpeg", &buf);
            }
        }
        proof.jacket = data("image/jpeg", &files["binding.jpg"]);
        let title = std::str::from_utf8(&files["title.xhtml"]).unwrap();
        proof.title_leaf = title
            .split_once("<body>")
            .unwrap()
            .1
            .split_once("</body>")
            .unwrap()
            .0
            .replace(
                &format!("src=\"{}\"", plate(d.plate as usize)),
                &format!("src=\"{}\"", data("image/jpeg", PLATES[d.plate as usize])),
            );
        proof.css = CSS
            .replace("display.ttf", &data("font/ttf", DISPLAY))
            .replace("roman.ttf", &data("font/ttf", ROMAN))
            .replace("italic.ttf", &data("font/ttf", ITALIC));
    }
    Ok(proof)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design() -> Design {
        Design {
            imprint: "Deckle & Co.".into(),
            green: false,
            plate: 0,
            illustrated: true,
            initials: true,
            introduction: None,
        }
    }

    fn passages(s: &str) -> Vec<String> {
        let doc = xml(s).unwrap();
        let mut out = Vec::new();
        for n in doc.descendants() {
            if n.is_text()
                && !n
                    .ancestors()
                    .any(|a| a.attribute("class") == Some("dc-rule"))
            {
                out.push(n.text().unwrap().to_owned());
            }
            if n.attribute("src")
                .is_some_and(|src| src.contains("dcpress/plate"))
            {
                continue;
            }
            for attr in ["id", "href", "src", "alt"] {
                if let Some(value) = n.attribute(attr).filter(|v| !v.contains("dcpress/")) {
                    out.push(format!("{attr}={value}"));
                }
            }
        }
        out
    }

    #[test]
    fn dracula_preserves_every_chapter() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/serial/Dracula.epub"
        );
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Exports/edition.epub");
        let to = dest.to_str().unwrap();
        let proof = create(path, design(), None).unwrap();
        assert_eq!(proof.chapters, 27);
        assert!(proof.introduction.contains("1897"));
        assert!(proof.source_cover.starts_with("data:image/jpeg;"));
        assert!(proof.title_leaf.contains("Deckle &amp; Co."));
        let mut changed = design();
        changed.green = true;
        assert!(create(path, changed, Some((to, &proof.fingerprint))).is_err());
        assert!(!dest.exists());
        let copy = dir.path().join("changed.epub");
        std::fs::write(&copy, b"changed input").unwrap();
        assert!(
            create(
                copy.to_str().unwrap(),
                design(),
                Some((to, &proof.fingerprint))
            )
            .unwrap_err()
            .contains("changed")
        );
        create(path, design(), Some((to, &proof.fingerprint))).unwrap();
        assert!(create(to, design(), None).is_err());
        let mut before = EpubReader::open(Path::new(path)).unwrap();
        let mut after = EpubReader::open(&dest).unwrap();
        assert!(write_book(&mut before, &mut Files::new(), &dest).is_err());
        let mut chapters = 0;
        for href in inspect(Path::new(path)).unwrap().spine {
            let name = before.resolve(&href);
            let raw = before.read_string(&name).unwrap();
            let new = after.read_string(&name).unwrap();
            if name.ends_with("/toc.xhtml") {
                assert!(new.contains("<h2>Table of Contents</h2>"));
                continue;
            }
            if new.contains("dc-head") {
                chapters += new.matches("dc-head").count();
                assert_eq!(
                    new.matches("dc-initial").count(),
                    new.matches("dc-head").count()
                );
                assert_eq!(passages(&raw), passages(&new), "{name}");
            } else {
                assert_eq!(raw, new)
            }
        }
        assert_eq!(chapters, 27);
        assert!(
            after
                .read_string("OEBPS/toc.ncx")
                .unwrap()
                .contains(&proof.fingerprint)
        );
        assert_eq!(
            fingerprint(Path::new(path), &design()).unwrap(),
            proof.fingerprint
        );
    }

    #[test]
    fn undecorated_proof_contains_only_safe_text() {
        let d = Design {
            green: true,
            illustrated: false,
            initials: false,
            ..design()
        };
        let mut proof = Sample::default();
        let raw = format!(
            "<html><head></head><body><h2>Chapter 1</h2><p onclick='x()'><script>evil()</script>&lt;img&gt;{}</p></body></html>",
            "words ".repeat(20)
        );
        let new = decorate(&raw, "dcpress/", &d, &mut proof).unwrap().unwrap();
        assert!(!new.contains("dc-initial") && !new.contains("<img"));
        assert!(proof.opening.contains("&lt;img&gt;"));
        assert!(!proof.opening.contains("onclick") && !proof.opening.contains("<script"));
    }
}
