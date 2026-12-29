// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading copies. Exports consume the exact proof, without re-fetching the web or
//! accepting paths from an untrusted document.
mod rabbit;
mod surgeon;
use crate::{esc, render};
use deckle_core::{
    bind,
    epub::EpubReader,
    inspect::{BookInfo, inspect},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "lowercase")]
pub enum Design {
    Rabbit {
        topic: String,
        depth: usize,
        minutes: usize,
    },
    Surgeon,
    Omnibus {
        title: String,
        sans: bool,
    },
}
#[derive(Default, Serialize)]
pub struct Proof {
    pub id: String,
    pub title: String,
    pub chapters: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub changes: Vec<(String, String)>,
    pub samples: Vec<(String, String)>,
    #[serde(skip)]
    pub opening: String,
    pub score: Option<(usize, usize)>,
    pub words: usize,
}

struct Copy {
    id: String,
    created: Instant,
    file: tempfile::NamedTempFile,
}
static COPIES: Mutex<VecDeque<Copy>> = Mutex::new(VecDeque::new());
fn keep() -> Result<std::sync::MutexGuard<'static, VecDeque<Copy>>, String> {
    let mut q = COPIES.lock().map_err(|_| "Preview unavailable")?;
    q.retain(|c| c.created.elapsed().as_secs() < 1800);
    Ok(q)
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn save(id: String, to: String) -> Result<(), String> {
    let dest = Path::new(&to);
    if !dest
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("epub"))
        || dest.exists()
    {
        return Err("Choose a new .epub filename.".into());
    }
    let mut src = keep()?
        .iter()
        .find(|c| c.id == id)
        .ok_or("Preview expired. Build it again.")?
        .file
        .reopen()
        .map_err(err)?;
    let parent = dest.parent().ok_or("Missing destination folder")?;
    std::fs::create_dir_all(parent).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    std::io::copy(&mut src, &mut tmp).map_err(err)?;
    tmp.persist_noclobber(dest).map_err(err)?;
    keep()?.retain(|c| c.id != id);
    Ok(())
}
pub fn preview(design: Design, paths: Vec<PathBuf>, running: usize) -> Result<Proof, String> {
    let file = tempfile::Builder::new()
        .suffix(".epub")
        .tempfile()
        .map_err(err)?;
    let out = file.path();
    let mut proof = match design {
        Design::Rabbit {
            topic,
            minutes,
            depth,
        } if paths.is_empty() => rabbit::build(&topic, minutes, depth, out)?,
        Design::Surgeon if paths.len() == 1 => surgeon::repair(&paths[0], running, out)?,
        Design::Omnibus { title, sans }
            if (2..=20).contains(&paths.len())
                && !title.trim().is_empty()
                && title.len() <= 512 =>
        {
            omnibus(paths, title, sans, out)?
        }
        _ => return Err("Check your title and book selection (up to 20 volumes).".into()),
    };
    inspect(out).map_err(err)?;
    proof.id = uuid::Uuid::new_v4().to_string();
    let mut q = keep()?;
    if q.len() >= 6 {
        q.pop_front();
    }
    q.push_back(Copy {
        id: proof.id.clone(),
        created: Instant::now(),
        file,
    });
    Ok(proof)
}

type Lines = Vec<(bool, String)>;
fn prose(path: &Path) -> Result<(BookInfo, Lines), String> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose an EPUB.".into());
    }
    let info = inspect(path).map_err(err)?;
    if info.fixed_layout {
        return Err("Choose a reflowable book with selectable text.".into());
    }
    let mut book = EpubReader::open(path).map_err(err)?;
    let mut lines = Vec::new();
    let mut size = 0;
    for href in &info.spine {
        let name = book.resolve(href);
        let text = book.read_string(&name).map_err(err)?;
        size += text.len();
        if size > 32 * 1024 * 1024 {
            return Err("Book text exceeds 32 MiB.".into());
        }
        let doc = deckle_limits::parse_xml(
            &text,
            roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
        .map_err(err)?;
        for n in doc.descendants().filter(|n| {
            matches!(
                n.tag_name().name(),
                "p" | "h1" | "h2" | "h3" | "h4" | "li" | "div" | "blockquote" | "pre"
            )
        }) {
            if n.ancestors().any(|a| a.has_tag_name("nav"))
                || n.descendants().skip(1).any(|a| {
                    matches!(
                        a.tag_name().name(),
                        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "li" | "blockquote" | "pre"
                    )
                })
            {
                continue;
            }
            let mut buf = String::new();
            for a in n.descendants() {
                if a.is_text() {
                    let raw = a.text().unwrap_or_default();
                    if n.has_tag_name("pre") {
                        buf.push_str(raw)
                    } else {
                        buf.push_str(&raw.replace('\n', " "))
                    }
                } else if a.has_tag_name("br") {
                    buf.push('\n')
                }
            }
            for line in buf.split('\n') {
                let s = line.split_whitespace().collect::<Vec<_>>().join(" ");
                if !s.is_empty() {
                    lines.push((n.tag_name().name().starts_with('h'), s))
                }
            }
        }
    }
    if lines.is_empty() {
        return Err("No readable paragraphs. Image-only books need OCR first.".into());
    }
    Ok((info, lines))
}

fn thumbnail(bytes: &[u8]) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let image = crate::article::decode_upright(bytes)
        .ok()?
        .thumbnail(420, 270)
        .to_rgb8();
    let mut buf = vec![];
    image
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut buf, 82,
        ))
        .ok()?;
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(buf)))
}

fn omnibus(paths: Vec<PathBuf>, title: String, sans: bool, out: &Path) -> Result<Proof, String> {
    let mut proof = Proof {
        title,
        ..Default::default()
    };
    let mut parts = vec![];
    let mut extra = bind::Omnibus {
        sans,
        endings: vec![],
        people: BTreeMap::new(),
    };
    let mut total = 0;
    for (i, path) in paths.into_iter().enumerate() {
        total += std::fs::metadata(&path).map_err(err)?.len();
        if total > 256 * 1024 * 1024 {
            return Err("Choose up to 256 MiB of books.".into());
        }
        let (info, lines) = prose(&path)?;
        let cover = info.cover_href.as_ref().and_then(|href| {
            let mut book = EpubReader::open(&path).ok()?;
            thumbnail(&book.read_bytes(&book.resolve(href)).ok()?)
        });
        let sample = if i == 0 {
            String::new()
        } else {
            extra.endings[i - 1].clone()
        };
        proof.samples.push((cover.unwrap_or_default(), sample));
        let mut pos = 0;
        let runs = lines
            .iter()
            .filter(|(h, _)| !*h)
            .map(|(_, s)| {
                proof.words += s.split_whitespace().count();
                let pid = pos;
                pos += s.chars().count() as i64 + 1;
                deckle_kfx::text::Run {
                    pid,
                    text: s.clone(),
                }
            })
            .collect::<Vec<_>>();
        for person in deckle_xray::extract::heuristic(&runs, &info.language)
            .into_iter()
            .filter(|p| p.kind == deckle_xray::asc::EntityKind::Person)
            .take(100)
        {
            if !matches!(
                person.label.as_str(),
                "Inspector"
                    | "Colonel"
                    | "Captain"
                    | "Sir"
                    | "Lady"
                    | "Professor"
                    | "Doctor"
                    | "Lord"
            ) && !person.label.ends_with(" St")
            {
                extra.people.entry(person.label).or_default().push(i);
            }
        }
        let ending = lines
            .iter()
            .take_while(|(_, s)| {
                !s.to_ascii_lowercase()
                    .contains("end of the project gutenberg")
            })
            .filter(|(h, s)| !*h && s.len() > 28)
            .last()
            .map(|(_, s)| s)
            .or_else(|| lines.last().map(|(_, s)| s))
            .unwrap();
        let excerpt = if ending.chars().count() > 350 {
            format!(
                "…{}",
                ending
                    .chars()
                    .rev()
                    .take(345)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            )
        } else {
            ending.clone()
        };
        let excerpt = if excerpt.starts_with('…')
            && let Some((_, end)) = excerpt.split_once(". ")
            && end.len() > 120
        {
            end.to_string()
        } else {
            excerpt
        };
        extra.endings.push(excerpt);
        proof.chapters.push((
            info.title,
            format!(
                "{} contents entries · {}",
                info.toc.len(),
                if info.cover_href.is_some() {
                    "Original cover"
                } else {
                    "Type-only title page"
                }
            ),
        ));
        parts.push(bind::Part {
            epub: path,
            title: None,
        });
    }
    let report = bind::assemble(
        &parts,
        &bind::BindOptions {
            title: proof.title.clone(),
            author: None,
        },
        out,
        Some(&extra),
    )
    .map_err(err)?;
    if extra.people.is_empty() {
        proof
            .notes
            .push("No recurring characters detected. The index was omitted.".into());
    } else {
        proof.notes.push(format!(
            "{} likely characters · {}",
            extra.people.len(),
            extra
                .people
                .keys()
                .take(14)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    proof.notes.extend(report.warnings);
    Ok(proof)
}

fn edition(
    out: &Path,
    proof: &Proof,
    author: &str,
    lang: &str,
    pages: Vec<(String, String)>,
    plates: Vec<Vec<u8>>,
) -> Result<(), String> {
    let mut files:render::Files=vec![
 ("mimetype".into(),b"application/epub+zip".to_vec()),
 ("META-INF/container.xml".into(),br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec()),
 ("style.css".into(),b"img{max-width:100%}body{font:1em/1.5 serif;margin:5%}h1{border-top:4px double;padding-top:.5em}li{margin:.65em 0}aside{border-left:3px solid;padding-left:1em}small{letter-spacing:.1em}nav a{text-decoration:none}strong{font-variant:small-caps}".to_vec())];
    let mut manifest = String::new();
    if let Some(jpeg) = bind::edition_cover(&proof.title, author) {
        manifest.push_str(r#"<item id="jacket" href="jacket.jpg" media-type="image/jpeg" properties="cover-image"/>"#);
        files.push(("jacket.jpg".into(), jpeg));
    }
    for (i, bytes) in plates.into_iter().enumerate() {
        files.push((format!("plate{i}.jpg"), bytes));
        manifest.push_str(&format!(
            r#"<item id="plate{i}" href="plate{i}.jpg" media-type="image/jpeg"/>"#
        ));
    }
    let mut links = String::new();
    let mut spine = String::new();
    for (i, (name, body)) in pages.into_iter().enumerate() {
        manifest.push_str(&format!(
            r#"<item id="p{i}" href="p{i}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
        links.push_str(&format!(
            r#"<li><a href="p{i}.xhtml">{}</a></li>"#,
            esc(&name)
        ));
        spine.push_str(&format!(r#"<itemref idref="p{i}"/>"#));
        let page = render::page(&name, &format!("<h1>{}</h1>{body}", esc(&name)));
        files.push((format!("p{i}.xhtml"), page));
    }
    let title = esc(&proof.title);
    files.push(("nav.xhtml".into(),render::page(&proof.title,&format!(r#"<small>DECKLE EDITIONS</small><h1>{title}</h1><p>{}</p><nav epub:type="toc"><h2>Contents</h2><ol>{links}</ol></nav>"#,esc(author)))));
    let uid = uuid::Uuid::new_v4();
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    files.push(("content.opf".into(),format!(r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:{uid}</dc:identifier><dc:title>{title}</dc:title><dc:creator>{}</dc:creator><dc:language>{}</dc:language><meta property="dcterms:modified">{modified}</meta></metadata><manifest><item id="nav" properties="nav" href="nav.xhtml" media-type="application/xhtml+xml"/><item id="css" href="style.css" media-type="text/css"/>{manifest}</manifest><spine><itemref idref="nav"/>{spine}</spine></package>"#,esc(author),esc(if lang.is_empty(){"en"}else{lang})).into_bytes()));
    if !lang.is_empty() && lang != "en" {
        for (name, bytes) in &mut files {
            if name.ends_with(".xhtml") {
                let html = std::str::from_utf8(bytes).map_err(err)?;
                *bytes = html
                    .replacen("lang=\"en\"", &format!("lang=\"{}\"", esc(lang)), 2)
                    .into_bytes();
            }
        }
    }
    crate::epub::write(out, &files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_is_a_snapshot_and_cannot_replace_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let mini =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mini/deckle-mini.epub");
        let path = dir.path().join("input.epub");
        std::fs::copy(&mini, &path).unwrap();
        let proof = preview(Design::Surgeon, vec![path.clone()], 0).unwrap();
        assert!(save(proof.id.clone(), path.display().to_string()).is_err());
        assert_eq!(std::fs::read(&mini).unwrap(), std::fs::read(&path).unwrap());
        std::fs::write(&path, b"changed after preview").unwrap();
        let dest = dir.path().join("output.epub");
        save(proof.id.clone(), dest.display().to_string()).unwrap();
        assert!(inspect(&dest).unwrap().title.contains("Reading copy"));
        assert!(
            save(
                proof.id,
                dir.path().join("extra.epub").display().to_string()
            )
            .is_err()
        );
    }
    #[test]
    fn omnibus_keeps_covers_and_only_quotes_prior_text() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("omnibus.epub");
        let p = omnibus(
            vec![
                root.join("mini/deckle-mini.epub"),
                root.join("serial/Dracula.epub"),
            ],
            "Test & proof".into(),
            true,
            &dest,
        )
        .unwrap();
        assert_eq!(p.chapters.len(), 2);
        let info = inspect(&dest).unwrap();
        assert_eq!(info.title, "Test & proof");
        let mut reader = EpubReader::open(&dest).unwrap();
        let first = reader.read_string("OEBPS/volume0.xhtml").unwrap();
        let second = reader.read_string("OEBPS/volume1.xhtml").unwrap();
        assert!(first.contains("p01/cover.png") && !first.contains("Where we left off"));
        assert!(
            second.contains("Where we left off") && second.contains("From Deckle Mini Fixture")
        );
        assert!(
            reader
                .read_string("OEBPS/p01/c0.xhtml")
                .unwrap()
                .contains("sans-serif!important")
        );
        assert!(
            reader
                .read_string("OEBPS/index.xhtml")
                .unwrap()
                .contains("volume1.xhtml")
        );
    }
}
