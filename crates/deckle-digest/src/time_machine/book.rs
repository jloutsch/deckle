// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::{epub, esc, render};

pub(super) fn save(pages: &[Arc<Page>], path: &Path) -> Result<(), String> {
    if path.exists()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose a new .epub filename.".into());
    }
    let parent = path.parent().ok_or("Missing output folder")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let title = format!("The Time Machine · {}", pages[0].date);
    let mut files:render::Files=vec![
        ("mimetype".into(),b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".into(),br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec()),
        ("style.css".into(),b"body{font:1em/1.45 serif;margin:4%}h1{border-block:4px double;padding:.4em 0}img{width:100%}p{white-space:pre-wrap;overflow-wrap:anywhere}li{margin:1em 0}small{letter-spacing:.08em}".to_vec())
    ];
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut links = String::new();
    let mut digest = Sha256::new();
    for (i, p) in pages.iter().enumerate() {
        digest.update(&p.id);
        let label = esc(&format!("{} · {} · p. {}", p.title, p.date, p.page));
        let cover = if i == 0 {
            " properties=\"cover-image\""
        } else {
            ""
        };
        let jpeg = STANDARD
            .decode(
                p.image
                    .strip_prefix("data:image/jpeg;base64,")
                    .ok_or("Missing scan")?,
            )
            .map_err(|e| e.to_string())?;
        files.push((format!("scan{i}.jpg"), jpeg));
        manifest.push_str(&format!(r#"<item id="s{i}" href="scan{i}.jpg" media-type="image/jpeg"{cover}/><item id="p{i}" href="p{i}.xhtml" media-type="application/xhtml+xml"/>"#));
        spine.push_str(&format!(r#"<itemref idref="p{i}"/>"#));
        links.push_str(&format!(r#"<li><a href="p{i}.xhtml">{label}</a></li>"#));
        let mut body = format!(
            r#"<h1>{label}</h1><img src="scan{i}.jpg" alt="{label}"/><p><a href="{}">Library of Congress · Chronicling America</a></p>"#,
            esc(&p.source)
        );
        if !p.text.is_empty() {
            body.push_str(&format!("<h2>Machine transcription</h2><em>OCR may misread dates, numbers and columns. Check the original scan.</em><p>{}</p>",esc(&p.text)));
        }
        files.push((format!("p{i}.xhtml"), render::page(&label, &body)));
    }
    files.push(("nav.xhtml".into(),render::page(&title,&format!(r#"<small>DECKLE · NEWSPAPER ARCHIVE</small><h1>The Time Machine</h1><p>These pages show what was reported at press time. Early accounts may be inaccurate.</p><nav epub:type="toc"><h2>Selected pages</h2><ol>{links}</ol></nav>"#))));
    let uid = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    files.push(("content.opf".into(),format!(r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:sha256:{uid}</dc:identifier><dc:title>{title}</dc:title><dc:language>en</dc:language><dc:source>Library of Congress, Chronicling America</dc:source><meta property="dcterms:modified">{modified}</meta></metadata><manifest><item id="nav" properties="nav" href="nav.xhtml" media-type="application/xhtml+xml"/><item id="css" href="style.css" media-type="text/css"/>{manifest}</manifest><spine><itemref idref="nav"/>{spine}</spine></package>"#).into_bytes()));
    epub::write(temp.path(), &files)?;
    deckle_core::inspect::inspect(temp.path()).map_err(|e| e.to_string())?;
    temp.persist_noclobber(path)
        .map_err(|e| e.error.to_string())?;
    Ok(())
}
