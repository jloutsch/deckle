// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Config, Path, esc, load, today};
use crate::render::page;
use chrono::NaiveDate;
use std::fmt::Write;

#[derive(serde::Deserialize, Clone, Copy)]
pub struct CatchUp {
    pub first: NaiveDate,
    pub last: NaiveDate,
}

impl CatchUp {
    fn indices(
        self,
        parts: &[super::Part],
        as_of: NaiveDate,
    ) -> Result<std::ops::Range<usize>, String> {
        let start = parts.partition_point(|p| p.date < self.first);
        let end = parts.partition_point(|p| p.date <= self.last);
        if self.last > as_of
            || start >= end
            || parts[start].date != self.first
            || parts[end - 1].date != self.last
        {
            return Err("Choose a range of released issues.".into());
        }
        Ok(start..end)
    }
}

pub fn collect(cfg: &Config, revision: u64, path: &Path) -> Result<(), String> {
    export(cfg, revision, path, None)
}

pub fn export(
    cfg: &Config,
    revision: u64,
    path: &Path,
    catch_up: Option<CatchUp>,
) -> Result<(), String> {
    let run = load(cfg)?;
    if run.revision != revision {
        return Err("The serial changed. Reopen The Serial.".into());
    }
    let last = run.parts.last().ok_or("No serial scheduled.")?.date;
    let (range, edition) = match catch_up {
        Some(span) => {
            let name = if (span.last - span.first).num_days() == 6 {
                "The Week You Missed"
            } else {
                "Catch-up edition"
            };
            (span.indices(&run.parts, today())?, name)
        }
        None if last > today() => return Err("The collection opens on the final date.".into()),
        None => (0..run.parts.len(), "Collected edition"),
    };
    let offset = range.start;
    let parts = &run.parts[range];
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose an .epub file.".into());
    }
    let first = parts[0].date;
    let last = parts[parts.len() - 1].date;
    let count = run.parts.len();
    let span = format!(
        "{} – {}",
        first.format("%-d %b %Y"),
        last.format("%-d %b %Y")
    );
    let cover = crate::cover::serial(
        &run.title,
        &run.author,
        &cfg.title,
        &span,
        parts.len(),
        catch_up.map(|_| edition),
    )?;
    let paper = esc(&cfg.title);
    let title = esc(&run.title);
    let author = esc(&run.author);
    let uid = uuid::Uuid::new_v4();
    let mut files=vec![
        ("mimetype".into(),b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".into(),br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec()),
        ("OEBPS/cover.jpg".into(),cover),
        ("OEBPS/cover.xhtml".into(),page(&run.title,&format!("<img src=\"cover.jpg\" alt=\"{edition}\" />"))),
        ("OEBPS/style.css".into(),br#"body {font-family:serif;line-height:1.48;margin:5%}img{width:100%;max-height:95vh}h1,header,footer{text-align:center}header,footer{padding:1em 0;border-block:4px double}h1{line-height:1.12}li{margin:.65em 0}a{color:inherit}p+p{text-indent:1.3em}p{margin:0}h1+p:first-letter{font-size:2em;font-weight:bold}footer{margin-top:3em}aside{border-block:1px solid;padding:1em 0;margin:1.5em 0;font-size:.92em}aside p+p{text-indent:0;margin-top:.7em}.serial-card{margin-left:1em}.serial-cast{font-variant:small-caps}.day{list-style:none;margin:1em 0}.day span{display:block;border-bottom:1px solid;font-weight:bold}.day ol{list-style:none;padding-left:1em}.day li{margin:.3em 0}"#.to_vec())
    ];
    let mut nav = format!(
        "<header>{paper} · {span}</header><h1>{title}</h1><header>{author} · {edition}</header><nav epub:type=\"toc\"><h2>Contents</h2><ol>"
    );
    let mut manifest = String::new();
    let mut spine = String::new();
    for (i, part) in parts.iter().enumerate() {
        let n = offset + i + 1;
        let heading = if part.source.is_empty() {
            esc(&part.heading)
        } else {
            format!("{} · {}", esc(&part.source), esc(&part.heading))
        };
        let date = part.date.format("%-d %B %Y");
        if catch_up.is_some() {
            if i == 0 || parts[i - 1].date != part.date {
                write!(nav, r#"<li class="day"><span>{date}</span><ol>"#).unwrap();
            }
            write!(
                nav,
                r#"<li><a href="part{n}.xhtml">Part {n} · {heading}</a></li>"#
            )
            .unwrap();
            if parts.get(i + 1).is_none_or(|next| next.date != part.date) {
                nav.push_str("</ol></li>");
            }
        } else {
            write!(
                nav,
                "<li><a href=\"part{n}.xhtml\">{heading} · {date}</a></li>"
            )
            .unwrap();
        }
        write!(
            manifest,
            "<item id=\"p{n}\" href=\"part{n}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        )
        .unwrap();
        write!(spine, "<itemref idref=\"p{n}\"/>").unwrap();
        let mut body = format!("<header>Part {n} of {count} · {date}</header><h1>{heading}</h1>");
        if catch_up.is_some() {
            let guide = super::reminder(&run, n - 1);
            if !guide.is_empty() {
                write!(body, "<aside>{guide}</aside>").unwrap();
            }
        }
        for line in &part.paragraphs {
            write!(body, "<p>{}</p>", esc(line)).unwrap();
        }
        if catch_up.is_some() && i + 1 == parts.len() {
            write!(body,"<footer><strong>Caught up through {date}</strong><br/>{paper} · The Serial</footer>").unwrap();
        } else if n == count {
            write!(
                body,
                "<footer><strong>The End</strong><br/>Collected from {paper}<br/>{span}</footer>"
            )
            .unwrap();
        }
        files.push((format!("OEBPS/part{n}.xhtml"), page(&part.heading, &body)));
    }
    nav.push_str("</ol></nav>");
    files.push(("OEBPS/nav.xhtml".into(), page("Contents", &nav)));
    let suffix = if catch_up.is_some() {
        format!(" · {span}")
    } else {
        String::new()
    };
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="uid">urn:uuid:{uid}</dc:identifier><dc:title>{title} — {edition}{suffix}</dc:title>
<dc:creator>{author}</dc:creator><dc:language>en</dc:language><dc:publisher>{paper}</dc:publisher>
<meta property="dcterms:modified">{last}T00:00:00Z</meta><meta name="cover" content="jacket"/></metadata>
<manifest><item id="jacket" href="cover.jpg" properties="cover-image" media-type="image/jpeg"/>
<item id="cover" href="cover.xhtml" media-type="application/xhtml+xml"/>
<item id="style" href="style.css" media-type="text/css"/>
<item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>{manifest}</manifest>
<spine><itemref idref="cover"/><itemref idref="nav"/>{spine}</spine></package>"#
    );
    files.push(("OEBPS/content.opf".into(), opf.into_bytes()));
    let dir = path.parent().ok_or("Choose a destination folder.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    crate::epub::write(temp.path(), &files)?;
    temp.persist_noclobber(path)
        .map_err(|e| format!("Choose a new filename. {}", e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{EpubReader, Selection, bookmark, current, prepare_mode};
    use super::*;

    #[test]
    fn a_missed_week_of_dracula_keeps_whole_issues_and_the_readers_place() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = Config {
            press_path: Some(tmp.path().join("press.json")),
            title: "News & Letters".into(),
            ..Default::default()
        };
        let source =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/serial/Dracula.epub");
        let start = "2001-05-03".parse().unwrap();
        let prepare = |selection| prepare_mode(&cfg, &source, start, 0, true, selection).unwrap();
        let preview = prepare(None);
        let saved = prepare(Some(Selection {
            revision: 0,
            fingerprint: preview.fingerprint,
            first: 0,
            dates: preview.parts.iter().map(|p| p.date).collect(),
            previous: false,
            recap: true,
            cards: true,
        }));
        let day = |day| NaiveDate::from_ymd_opt(2001, 9, day).unwrap();
        assert!(bookmark(&cfg, saved.revision, Some(day(21))).is_err());
        let marked = bookmark(&cfg, saved.revision, Some(day(18))).unwrap();
        let week = CatchUp {
            first: day(19),
            last: day(25),
        };
        let run = load(&cfg).unwrap();
        assert_eq!(week.indices(&run.parts, day(25)).unwrap(), 105..120);
        assert!(week.indices(&run.parts, day(24)).is_err());
        let path = tmp.path().join("week.epub");
        let save = |rev, span| export(&cfg, rev, &path, Some(span));
        assert!(save(saved.revision, week).is_err());
        assert!(
            save(
                marked.revision,
                CatchUp {
                    first: day(25),
                    last: day(19)
                }
            )
            .is_err()
        );
        assert!(
            save(
                marked.revision,
                CatchUp {
                    first: day(21),
                    ..week
                }
            )
            .is_err()
        );
        assert!(!path.exists());
        save(marked.revision, week).unwrap();
        assert!(save(marked.revision, week).is_err());
        let info = deckle_core::inspect::inspect(&path).unwrap();
        assert_eq!(info.spine.len(), 17);
        assert!(info.title.contains("The Week You Missed"));
        let mut book = EpubReader::open(&path).unwrap();
        let nav = book.read_string("OEBPS/nav.xhtml").unwrap();
        assert_eq!(nav.matches("<a href=").count(), 15);
        assert_eq!(nav.matches("class=\"day\"").count(), 6);
        assert!(!nav.contains("21 September"));
        let mut guides = 0;
        for n in 106..=120 {
            let name = format!("part{n}.xhtml");
            assert!(nav.contains(&name));
            let xml = book.read_string(&format!("OEBPS/{name}")).unwrap();
            deckle_limits::parse_xml(&xml, Default::default()).unwrap();
            let part = &run.parts[n - 1];
            for paragraph in &part.paragraphs {
                assert!(xml.contains(&esc(paragraph)));
            }
            let first = part.date != run.parts[n - 2].date;
            assert_eq!(xml.contains("Previously"), first);
            assert_eq!(xml.contains("Characters so far"), first);
            if first {
                guides += 1;
                assert!(xml.contains(&esc(&part.guide.recap)));
            }
            if n == 106 {
                assert!(xml.contains("18 Sep 2001"));
            }
            assert_eq!(xml.contains("Caught up through"), n == 120);
        }
        assert_eq!(guides, 6);
        assert!(book.read_string("OEBPS/part105.xhtml").is_err());
        assert!(book.read_string("OEBPS/part121.xhtml").is_err());
        let after = current(&cfg).unwrap();
        assert_eq!(after.read_through, Some(day(18)));
        assert_eq!(marked.fingerprint, after.fingerprint);
        assert!(bookmark(&cfg, 1, None).is_err());
        let advanced = bookmark(&cfg, after.revision, Some(day(25))).unwrap();
        assert_eq!(advanced.read_through, Some(day(25)));
        assert!(
            bookmark(&cfg, advanced.revision, None)
                .unwrap()
                .read_through
                .is_none()
        );
    }
}
