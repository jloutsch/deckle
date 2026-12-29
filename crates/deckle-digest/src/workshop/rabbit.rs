// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::fetch;
use deckle_core::epub::percent_decode;
use std::collections::HashSet;
const BASE: &str = "https://en.wikipedia.org/wiki/";

struct Article {
    image: Option<String>,
    title: String,
    source: String,
    paragraphs: Vec<String>,
    links: Vec<String>,
    parent: usize,
}
fn valid(topic: &str) -> bool {
    !topic.is_empty()
        && topic.len() < 180
        && !topic.contains([':', '/', '\\', '?', '#'])
        && topic.chars().any(char::is_alphabetic)
}
fn source(topic: &str) -> String {
    let mut url = url::Url::parse(BASE).unwrap();
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .push(&topic.replace(' ', "_"));
    url.into()
}
fn parse(html: &str, topic: &str, parent: usize) -> Result<Article, String> {
    let doc = dom_query::Document::from(&*crate::shallow::shallow(html));
    if !doc.select("#disambigbox, #noarticletext").is_empty() {
        return Err("Try a more specific Wikipedia article title.".into());
    }
    let image = doc
        .select("img[src]")
        .iter()
        .find_map(|n| candidate(&n.attr("src")?));
    doc.select("sup, style, script, table, .hatnote, .navbox, .mw-editsection, .reflist, .metadata, .noprint").remove();
    let mut title = doc.select("h1").first().text().trim().to_owned();
    if !valid(&title) {
        title = topic.into()
    }
    let mut links = vec![];
    let mut paragraphs = vec![];
    for p in doc.select(".mw-parser-output p, section > p").iter() {
        let txt = p.text().split_whitespace().collect::<Vec<_>>().join(" ");
        if txt.len() < 60 || txt.len() > 6000 {
            continue;
        }
        if paragraphs.len() < 5 {
            for a in p.select("a[href]").iter() {
                let href = a.attr("href").unwrap_or_default();
                let Some(key) = href
                    .strip_prefix(BASE)
                    .or_else(|| href.strip_prefix("/wiki/"))
                    .or_else(|| href.strip_prefix("./"))
                else {
                    continue;
                };
                let label = percent_decode(key.split('#').next().unwrap_or("")).replace('_', " ");
                if valid(&label) && label != title && !links.contains(&label) {
                    links.push(label)
                }
            }
        }
        paragraphs.push(txt);
        if paragraphs.len() >= 100 {
            break;
        }
    }
    if paragraphs.is_empty() {
        return Err(format!(
            "No readable article for {topic}. Try its English Wikipedia title."
        ));
    }
    links.sort_by_key(|l| !l.to_lowercase().contains(&title.to_lowercase()));
    Ok(Article {
        title,
        image,
        source: source(topic),
        paragraphs,
        links,
        parent,
    })
}

pub(super) fn build(
    topic: &str,
    minutes: usize,
    depth: usize,
    out: &Path,
) -> Result<Proof, String> {
    let agent = fetch::agent_with(
        concat!(
            "Deckle/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/CasaVargas/deckle)"
        ),
        12,
        true,
    );
    explore(
        topic,
        minutes,
        depth,
        out,
        |key| photo(&agent, key),
        |s| {
            let mut key = s.to_owned();
            for _ in 0..3 {
                let r = agent
                    .get(&source(&key))
                    .config()
                    .max_redirects(0)
                    .build()
                    .call()
                    .map_err(|e| format!("Wikipedia · {e}. Check the article title."))?;
                if r.status().is_redirection() {
                    let loc = r
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .ok_or("Missing article location")?;
                    key = percent_decode(
                        loc.strip_prefix(BASE)
                            .or_else(|| loc.strip_prefix("/wiki/"))
                            .ok_or("External redirect refused")?,
                    );
                    if !valid(&key) {
                        return Err("Unsupported article title".into());
                    }
                    continue;
                }
                return String::from_utf8(fetch::read(Ok(r))?).map_err(err);
            }
            Err("Too many Wikipedia redirects.".into())
        },
    )
}
fn explore(
    topic: &str,
    minutes: usize,
    depth: usize,
    out: &Path,
    mut illustrate: impl FnMut(&str) -> Option<(String, Vec<u8>)>,
    mut get: impl FnMut(&str) -> Result<String, String>,
) -> Result<Proof, String> {
    let topic = topic.trim();
    if !valid(topic) || !(1..=3).contains(&depth) || !(5..=60).contains(&minutes) {
        return Err("Use a Wikipedia topic, 1–3 levels and 5–60 minutes.".into());
    }
    let topic = topic.chars().next().unwrap().to_uppercase().to_string()
        + &topic[topic.chars().next().unwrap().len_utf8()..];
    let mut articles = vec![parse(&get(&topic)?, &topic, 0)?];
    let mut seen = HashSet::from([topic.to_lowercase(), articles[0].title.to_lowercase()]);
    let mut attempts = 0;
    let mut frontier = vec![0];
    let mut failed = 0;
    for level in 0..depth {
        let mut next = vec![];
        for &parent in &frontier {
            let mut count = 0;
            for key in articles[parent].links.clone() {
                if attempts >= 12 || articles.len() >= 9 || count >= if level == 0 { 3 } else { 1 }
                {
                    break;
                }
                if !seen.insert(key.to_lowercase()) {
                    continue;
                }
                attempts += 1;
                let Ok(article) = get(&key).and_then(|s| parse(&s, &key, parent)) else {
                    failed += 1;
                    continue;
                };
                if articles.iter().any(|a| a.title == article.title) {
                    continue;
                }
                seen.insert(article.title.to_lowercase());
                next.push(articles.len());
                articles.push(article);
                count += 1;
            }
        }
        frontier = next;
    }
    let mut proof = Proof {
        title: format!("{} · The Rabbit Hole", articles[0].title),
        ..Default::default()
    };
    let mut pages = vec![];
    let mut sources = String::from(
        r#"<p>Excerpts from English Wikipedia by the contributors to each linked article. Follow each article’s history for authors. Paragraphs selected and rearranged, citations and formatting removed. Text shared under <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>.</p>"#,
    );
    let mut glossary = String::new();
    let mut dates = BTreeMap::new();
    let year = regex::Regex::new(r"\b(1\d{3}|20[0-2]\d)\b").unwrap();
    let mut taken = HashSet::new();
    let mut remaining = minutes * 220;
    let mut plates = vec![];
    let mut illustrated = HashSet::new();
    let mut route = String::from("<p>Follow the branches or read straight through.</p>");
    let link = |i: usize| {
        format!(
            r#"<a href="p{}.xhtml">{}</a>"#,
            i + 1,
            esc(&articles[i].title)
        )
    };
    for (i, a) in articles.iter().enumerate() {
        let mut body = String::new();
        let mut photo = String::new();
        if i < 4
            && let Some(key) = &a.image
            && illustrated.insert(key)
            && let Some((credit, bytes)) = illustrate(key)
        {
            let num = plates.len();
            photo = thumbnail(&bytes).unwrap_or_default();
            plates.push(bytes);
            body.push_str(&format!(r#"<figure><img src="plate{num}.jpg" alt="{}"/><figcaption><a href="{}">Public domain · Wikimedia Commons</a></figcaption></figure>"#,esc(&percent_decode(key.rsplit('/').next().unwrap_or_default()).replace('_'," ")),esc(&credit)));
        }
        let mut sample = String::new();
        let budget = remaining / (articles.len() - i);
        let mut words = 0;
        for p in &a.paragraphs {
            let n = p.split_whitespace().count();
            if n + words > budget && words > 0 {
                break;
            }
            if n > remaining || !taken.insert(p.to_lowercase()) {
                continue;
            }
            if words == 0 {
                sample = p
                    .split_inclusive(". ")
                    .next()
                    .unwrap_or(p)
                    .chars()
                    .take(260)
                    .collect();
                if !sample.trim().ends_with('.') {
                    sample.push('…')
                }
            }
            words += n;
            body.push_str(&format!("<p>{}</p>", esc(p)));
            for sentence in p.split_inclusive(". ") {
                if let Some(y) = year.find(sentence)
                    && sentence.len() < 360
                    && sentence.len() > 32
                {
                    dates
                        .entry(y.as_str().to_owned())
                        .or_insert_with(|| format!("{} · {}", esc(sentence), link(i)));
                }
            }
        }
        if words == 0 {
            return Err(
                "Too little distinct text. Try a longer budget or a shallower route.".into(),
            );
        }
        proof.samples.push((photo, sample));
        remaining -= words;
        proof.words += words;
        let branch = if i == 0 {
            "Starting point".into()
        } else {
            format!("From {}", articles[a.parent].title)
        };
        proof
            .chapters
            .push((a.title.clone(), format!("{branch} · {words} words")));
        let mut level = 0;
        let mut parent = i;
        while parent > 0 {
            level += 1;
            parent = articles[parent].parent;
        }
        route.push_str(&format!(
            r#"<aside style="margin-left:{}em"><small>{:02} · {}</small><p>{}</p></aside>"#,
            level * 2,
            i + 1,
            esc(&branch),
            link(i)
        ));
        let related = (0..articles.len())
            .filter(|&j| {
                j != i
                    && (j == a.parent
                        || articles[j].parent == i
                        || a.links.contains(&articles[j].title))
            })
            .map(link)
            .collect::<Vec<_>>();
        if !related.is_empty() {
            body.push_str(&format!(
                "<aside><strong>Follow the thread</strong><p>{}</p></aside>",
                related.join(" · ")
            ))
        }
        pages.push((a.title.clone(), body));
        glossary.push_str(&format!(
            "<p><strong>{}</strong> · {}</p>",
            link(i),
            esc(a.paragraphs[0]
                .split_inclusive(". ")
                .next()
                .unwrap_or_default())
        ));
        sources.push_str(&format!(
            r#"<p><a href="{}">{}</a> · Wikipedia contributors</p>"#,
            esc(&a.source),
            esc(&a.title)
        ));
    }
    route.insert_str(
        0,
        &format!(
            r#"<img src="plate{}.jpg" alt="Reading map. Chapter links follow below."/>"#,
            plates.len()
        ),
    );
    pages.insert(0, ("Reading map".into(), route));
    if dates.len() >= 2 {
        pages.push((
            "Dates in the text".into(),
            dates
                .into_iter()
                .take(30)
                .map(|(y, s)| format!("<p><strong>{y}</strong> · {s}</p>"))
                .collect(),
        ));
        proof.notes.push("Linked timeline".into());
    }
    pages.push(("Glossary".into(), glossary));
    pages.push(("Sources & license".into(), sources));
    proof
        .notes
        .push("Reading map · Glossary · Wikipedia credits · CC BY-SA 4.0".into());
    if failed > 0 {
        proof
            .notes
            .push(format!("{failed} unavailable links skipped"))
    }
    if !plates.is_empty() {
        proof.notes.insert(
            0,
            format!(
                "{} public-domain illustrations from Wikimedia Commons",
                plates.len()
            ),
        );
    }
    plates.push(diagram(&articles)?);
    edition(out, &proof, "Wikipedia contributors", "en", pages, plates)?;
    Ok(proof)
}
// Return the Commons path, never fetch arbitrary URLs from article markup.
fn candidate(src: &str) -> Option<String> {
    let src = src.trim_start_matches("https:").strip_prefix("//")?;
    let (_, path) = src.split_once("/wikipedia/commons/")?;
    let mut pieces = path.trim_start_matches("thumb/").split('/');
    let (a, b, file) = (
        pieces.next()?,
        pieces.next()?,
        pieces.next()?.split('?').next()?,
    );
    if a.len() != 1
        || b.len() != 2
        || !a.chars().chain(b.chars()).all(|c| c.is_ascii_hexdigit())
        || !file.to_lowercase().ends_with(".jpg")
        || file.contains(['#', '\\'])
    {
        return None;
    }
    Some(format!("{a}/{b}/{file}"))
}

fn public_domain(html: &str) -> bool {
    let doc = dom_query::Document::from(&*crate::shallow::shallow(html));
    let licenses = doc
        .select(".licensetpl_short")
        .iter()
        .map(|n| n.text().trim().to_string())
        .collect::<Vec<_>>();
    licenses.iter().any(|v| v == "Public domain")
        && licenses
            .iter()
            .all(|v| matches!(v.as_str(), "Public domain" | "PDM"))
}

fn photo(agent: &ureq::Agent, key: &str) -> Option<(String, Vec<u8>)> {
    let file = key.rsplit('/').next()?;
    let credit = format!("https://commons.wikimedia.org/wiki/File:{file}");
    let download = |url: &str| {
        let r = agent
            .get(url)
            .config()
            .max_redirects(0)
            .build()
            .call()
            .ok()?;
        if !r.status().is_success() {
            return None;
        }
        fetch::read(Ok(r)).ok()
    };
    let html = String::from_utf8(download(&credit)?).ok()?;
    if !public_domain(&html) {
        return None;
    }
    let bytes = download(&format!(
        "https://upload.wikimedia.org/wikipedia/commons/{key}"
    ))?;
    Some((credit, crate::article::master_photo(&bytes)?))
}

// An inline SVG here makes Kindle Previewer 4 refuse Enhanced Typesetting.
// Keep the diagram separate from the accessible, linked reading order.
fn diagram(articles: &[Article]) -> Result<Vec<u8>, String> {
    use crate::cover::{Canvas, width_of};
    let font =
        ab_glyph::FontRef::try_from_slice(include_bytes!("../../fonts/OldStandard-Regular.ttf"))
            .map_err(err)?;
    let mut canvas = Canvas::new(1160, articles.len() as u32 * 100);
    let mut xs = vec![48.0; articles.len()];
    for (i, a) in articles.iter().enumerate() {
        let y = i as f32 * 100.0 + 50.;
        if i != 0 {
            let px = xs[a.parent];
            xs[i] = px + 78.;
            canvas.line((px, a.parent as f32 * 100. + 82.), (px, y), 3., 80);
            canvas.line((px, y), (xs[i], y), 3., 80);
        }
        let x = xs[i];
        canvas.fill(x - 32., y - 32., x + 32., y + 32., 0);
        canvas.text(&font, 47., x - 11., y + 14., &(i + 1).to_string(), 255);
        let mut label = a.title.chars().take(48).collect::<String>();
        if label.len() < a.title.len() {
            label.push('…');
        }
        let size = (46. * (1095. - x) / width_of(&font, 46., &label)).min(46.);
        canvas.text(&font, size, x + 52., y + size * 0.32, &label, 0);
    }
    let mut bytes = vec![];
    canvas
        .img
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut bytes, 92,
        ))
        .map_err(err)?;
    Ok(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_disambiguation_link_does_not_make_a_disambiguation_page() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("research.epub");
        let mut seen = vec![];
        let proof=explore("Titanic",5,1,&path,|_|None,|topic|{
 seen.push(topic.to_owned());
 Ok(format!(r#"<h1>{topic}</h1><div class="hatnote"><a class="mw-disambig">Other meanings</a></div><section><p>In 1912 this {topic} example has enough text for a paragraph with a link to <a href="./Iceberg">an iceberg</a> and an <a href="https://example.org">outside link</a>.</p><p>In 1913 another sentence with sufficient words appeared in both source articles.</p></section>"#))
 }).unwrap();
        assert_eq!(seen, ["Titanic", "Iceberg"]);
        assert_eq!(proof.chapters.len(), 2);
        let mut reader = EpubReader::open(&path).unwrap();
        let nav = reader.read_string("nav.xhtml").unwrap();
        assert!(nav.contains("Sources &amp; license") && nav.contains("Dates in the text"));
        let map = reader.read_string("p0.xhtml").unwrap();
        assert!(map.contains("plate0.jpg") && !map.contains("<svg"));
        assert!(
            reader
                .read_bytes("plate0.jpg")
                .unwrap()
                .starts_with(&[255, 216])
        );
        assert!(!reader.read_string("p2.xhtml").unwrap().contains("In 1913"));
        assert!(reader.read_string("p5.xhtml").unwrap().contains("CC BY-SA"));
        assert!(inspect(&path).unwrap().spine.len() >= 6);
    }
    #[test]
    fn reject_unknown_licenses_and_arbitrary_article_urls() {
        assert!(!valid("https://example.org"));
        assert!(!valid("../test"));
        assert!(public_domain(
            "<span class='licensetpl_short'>Public domain</span>"
        ));
        assert!(!public_domain(
            "<span class='licensetpl_short'>CC BY</span>"
        ));
        assert_eq!(
            candidate(
                "//thumb.wikimedia.org/wikipedia/commons/thumb/6/6d/photo.jpg/330px-photo.jpg"
            )
            .as_deref(),
            Some("6/6d/photo.jpg")
        );
    }
}
