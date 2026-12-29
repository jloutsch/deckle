// SPDX-License-Identifier: GPL-3.0-or-later
//! An [`Edition`] → the EPUB's files: front page, one XHTML per section, nav, NCX, OPF.
pub mod proof;

use crate::config::Photos;
use crate::front::FrontPlan;
use crate::print::{FRONT_LABEL, PrintPlan};
use crate::puzzle::picture::GridPicture;
use crate::{Edition, Gathered, esc, long_date};

/// `(path inside the EPUB, bytes)`. `mimetype` and `META-INF/container.xml` included.
pub type Files = Vec<(String, Vec<u8>)>;

pub(crate) const STYLE: &str = r#"body { font-family: serif; margin: 0 4%; }
h1, h2, h3 { font-family: serif; }
.masthead { text-align: center; border-bottom: 3px double black; margin-bottom: 0.6em; }
.issue { font-size: 0.75em; text-transform: uppercase; letter-spacing: 0.1em; margin: 0; }
.paper { font-size: 2.4em; margin: 0.2em 0 0.1em 0; }
.dateline { font-style: italic; margin: 0 0 0.4em 0; }
.weather { text-align: center; font-weight: bold; border-bottom: 1px solid black; padding-bottom: 0.4em; }
.section-head { text-align: center; border-top: 3px double black; border-bottom: 1px solid black;
  text-transform: uppercase; letter-spacing: 0.12em; font-size: 1.4em; padding: 0.2em 0; margin-bottom: 0.2em; }
.kicker { text-align: center; font-style: italic; font-size: 0.85em; margin-top: 0; }
.unavailable { text-align: center; font-style: italic; }
h2.headline { font-size: 1.2em; margin: 1.2em 0 0.1em 0; }
.meta { font-size: 0.8em; font-style: italic; margin: 0 0 0.5em 0; }
.rule { border-top: 1px solid black; margin: 1em 25%; }
p { text-indent: 0; margin: 0 0 0.5em 0; }
.link { font-size: 0.8em; }
.big { font-size: 2.2em; font-weight: bold; margin: 0.1em 0; }
.lo { font-size: 0.6em; font-weight: normal; }
table.strip { width: 100%; border-collapse: collapse; border-top: 1px solid black; border-bottom: 1px solid black; }
table.strip td { width: 20%; text-align: center; vertical-align: top; padding: 0.3em 0.1em; font-size: 0.85em; }
table.strip img { width: 2.2em; height: 2.2em; }
.wday { font-weight: bold; letter-spacing: 0.08em; }
.word { font-style: italic; }
table.day { width: 100%; border-collapse: collapse; }
table.day td { border-bottom: 1px solid black; padding: 0.2em 0.2em; vertical-align: top; }
td.when { white-space: nowrap; font-weight: bold; width: 5.5em; }
.rain { font-weight: bold; margin-top: 0.4em; }
.credit { font-size: 0.7em; text-transform: uppercase; letter-spacing: 0.08em; text-align: center; margin-top: 1.2em; }
td.num { text-align: right; }
td.day { font-weight: bold; }
.balls { font-size: 1.3em; font-weight: bold; }
.ball { border: 1px solid black; padding: 0 0.25em; }
.special { background-color: black; color: white; }
.label { font-size: 0.75em; font-weight: normal; text-transform: uppercase; }
.event .year { font-weight: bold; }
.small { font-size: 0.85em; }
.mag-cover { text-align: center; }
.mag-cover .section-head { font-size: 2.4em; }
.mag-cover .headline { font-size: 1.9em; font-style: italic; }
.mag-feature .headline { font-size: 2.1em; line-height: 1.1; }
.mag-column .section-head { font-style: italic; }
.figure { text-align: center; margin: 0.6em 0 0.8em 0; }
.figure img { width: 100%; }
.figure img.pen-column { width: 50%; }
.figure img.pen-inset { width: 33%; }
p img { max-width: 100%; }
.caption { display: block; font-size: 0.8em; font-style: italic; text-align: left; margin-top: 0.2em; }
h3.subhead { font-size: 1.05em; margin: 1em 0 0.3em 0; }
blockquote { margin: 0.6em 1.2em; font-style: italic; }
.bar { border: 1px solid black; height: 0.5em; width: 60%; }
.bar > div { background-color: black; height: 100%; }
.nudge { font-style: italic; }
.nudge i { font-style: normal; font-weight: bold; }
.shelf-book { font-weight: bold; margin-bottom: 0.2em; }
.source { font-size: 0.8em; font-style: italic; margin-top: 0.8em; }
.note { font-style: italic; }
.earlier { border-left: 2px solid black; padding-left: 0.7em; font-style: italic; margin: 0.5em 0 0.8em; }
.feature { border-top: 3px double black; margin-top: 1em; padding-top: 0.45em; }
.feature h2 { border: none; margin: 0.15em 0; font-size: 1.35em; }
.feature .label { font-weight: bold; letter-spacing: 0.08em; }
.feature img { display: block; max-width: 100%; max-height: 15em; margin: 0.5em auto; }
table.cols { width: 100%; border-collapse: collapse; margin: 0.6em 0; }
table.cols td { width: 50%; vertical-align: top; padding: 0.4em 0.5em; border-top: 1px solid black; }
table.cols .label { font-variant: small-caps; text-transform: none; letter-spacing: 0.06em; margin: 0 0 0.1em 0; }
h2.lead { font-size: 1.6em; margin: 0.6em 0 0.1em 0; }
h2.lead a, .feature h2 a, table.cols a { text-decoration: none; color: inherit; }
table.cols a { font-weight: bold; }
.feature h2, .feature .label { page-break-after: avoid; }
.jump a, ul.index a { color: inherit; }
ul.index { list-style-type: none; padding-left: 0; }
ul.index li { border-bottom: 1px solid black; padding: 0.3em 0; }
table.grid { border-collapse: collapse; margin: 0.6em auto; }
table.grid td { width: 2em; height: 2em; border: 1px solid black; padding: 0; vertical-align: top;
  text-align: center; font-weight: bold; }
table.grid td.b { background-color: black; }
table.grid span.n { display: block; font-size: 0.5em; font-weight: normal; text-align: left;
  line-height: 1; padding: 0.1em 0 0 0.15em; }
div.mini { text-align: center; margin: 0.6em 0 0.8em 0; }
div.mini img { width: 75%; }
div.mini.small img { width: 40%; }
div.mini.search img { width: 85%; }
div.mini.search.small img { width: 50%; }
p.words { text-align: center; line-height: 1.6; }
table.grid.small td { width: 1.1em; height: 1.1em; font-size: 0.85em; vertical-align: middle; }
table.grid.search td { width: 1.6em; height: 1.6em; text-align: center; vertical-align: middle; font-weight: bold; }
table.grid.search.small td { width: 1.1em; height: 1.1em; font-weight: normal; }
p.clue { margin: 0 0 0.25em 0; }
p.ladder { text-align: center; font-weight: bold; letter-spacing: 0.05em; }
p.score { font-weight: bold; }
p.back { font-size: 0.8em; margin: 0.8em 0 1.2em 0; }
p.in-section { font-size: 0.8em; text-transform: uppercase; letter-spacing: 0.1em; margin: 0.6em 0 0.2em 0; }
ul.toc { margin: 0 0 1em 0; padding-left: 1.2em; }
.skybox { text-align: center; font-size: 0.75em; letter-spacing: 0.08em; border-bottom: 1px solid black;
  padding-bottom: 0.3em; margin: 0 0 0.4em 0; }
.folio { font-size: 0.75em; text-transform: uppercase; letter-spacing: 0.1em; border-bottom: 1px solid black;
  padding-bottom: 0.2em; margin: 0 0 0.4em 0; }
p.jump { text-align: right; font-weight: bold; font-style: italic; margin-top: 0.3em; }
p.jumphead { font-size: 1.1em; margin: 1.2em 0 0.1em 0; }
p.jumptitle { font-style: italic; margin: 0 0 0.3em 0; }
p.pull { text-align: center; font-style: italic; font-size: 1.25em; border-top: 1px solid black;
  border-bottom: 1px solid black; padding: 0.3em 0; margin: 0.6em 8%; }
p.refer { font-style: italic; margin: 1em 0 0.5em 0; }
"#;

/// Large print (many papers §6), after [`STYLE`]: no text below body size (the crossword's
/// clue numbers stay small inside their squares), heads 1.1×, heavier rules, and the strip as
/// a list. A Kindle sets the size itself (Aa); this makes the paper read well when it's big.
pub(crate) const LARGE_STYLE: &str = r#"
.issue, .kicker, .meta, .link, .lo, .credit, .label, .small, .caption, .source, .skybox, .folio,
p.back, p.in-section, table.strip td, table.grid.small td { font-size: 1em; }
.paper { font-size: 2.64em; }
.section-head { font-size: 1.54em; border-top-width: 4px; border-bottom-width: 2px; }
h2.headline { font-size: 1.32em; }
h2.lead { font-size: 1.76em; }
h3.subhead { font-size: 1.16em; }
.big { font-size: 2.42em; }
.weather, .rule, table.strip, table.day td, table.cols td, ul.index li { border-width: 2px; }
ul.strip-list { list-style-type: none; padding-left: 0; border-top: 2px solid black;
  border-bottom: 2px solid black; margin: 0.4em 0; }
ul.strip-list li.day { padding: 0.25em 0; border-bottom: 1px solid black; }
ul.strip-list img { width: 1.6em; height: 1.6em; vertical-align: middle; }
"#;

// The serial uses an initial even when news openings are plain. Only paragraphs
// marked by story_opening receive the style.
fn edition_css(e: &crate::Edition) -> String {
    let mut design = e.design.clone();
    if design.opening == crate::design::Opening::Plain
        && e.sections.iter().any(|s| s.key == "serial")
    {
        design.opening = crate::design::Opening::Dropcap;
    }
    design.css(e.large_print)
}

/// The edition's stylesheet: [`STYLE`], then [`LARGE_STYLE`] for a large-print paper.
pub(crate) fn stylesheet(large_print: bool) -> String {
    match large_print {
        true => format!("{STYLE}{LARGE_STYLE}"),
        false => STYLE.to_owned(),
    }
}

/// The smallest `font-size: Nem` in effect across `css`, a later rule for a selector winning
/// over an earlier one; selectors in `except` aren't counted (tests).
#[cfg(test)]
pub(crate) fn min_font_em(css: &str, except: &[&str]) -> f64 {
    use std::collections::BTreeMap;
    let mut sizes: BTreeMap<String, f64> = BTreeMap::new();
    for rule in css.split('}') {
        let Some((selectors, body)) = rule.split_once('{') else {
            continue;
        };
        let Some(size) = body.split(';').find_map(|d| {
            let (k, v) = d.split_once(':')?;
            (k.trim() == "font-size").then(|| v.trim().strip_suffix("em")?.parse::<f64>().ok())?
        }) else {
            continue;
        };
        for sel in selectors.split(',') {
            sizes.insert(sel.split_whitespace().collect::<Vec<_>>().join(" "), size);
        }
    }
    sizes
        .into_iter()
        .filter(|(sel, _)| !except.contains(&sel.as_str()))
        .map(|(_, s)| s)
        .fold(f64::INFINITY, f64::min)
}

pub(crate) fn page(title: &str, body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"en\" lang=\"en\">\n\
         <head><meta charset=\"utf-8\"/><title>{}</title>\
         <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/></head>\n<body>\n{body}\n</body>\n</html>\n",
        esc(title)
    )
    .into_bytes()
}

fn section_file(i: usize) -> String {
    format!("s{}.xhtml", i + 1)
}

/// Photo `n` of article `j` in section `i`, relative to the OPF.
fn photo_file(i: usize, j: usize, n: usize) -> String {
    format!("images/s{}a{}p{}.jpg", i + 1, j + 1, n + 1)
}

/// A story body with its photo tokens pointing at its photos' files.
fn with_photos(body: &str, i: usize, j: usize, photos: usize) -> String {
    let mut story = body.to_owned();
    for n in 0..photos {
        story = story.replace(&crate::sources::feeds::photo_token(n), &photo_file(i, j, n));
    }
    story
}

/// `body` with `pull` set after its top-level paragraph `pull.after` (print layout §2.4).
fn with_pull(body: &str, pull: Option<&crate::print::Pull>) -> String {
    let Some(p) = pull else {
        return body.to_owned();
    };
    match crate::print::paragraph_ends(body).get(p.after) {
        Some(&at) => format!(
            "{}\n<p class=\"pull\">{}</p>{}",
            &body[..at],
            esc(&p.text),
            &body[at..]
        ),
        None => body.to_owned(),
    }
}

fn earlier(body: &mut String, article: &crate::Article) {
    for line in article.extra.desk_lines() {
        body.push_str(&format!(
            "<p class=\"earlier\">{}</p>\n",
            esc(&line).replace('\n', "<br/>")
        ))
    }
    if let Some(line) = &article.extra.earlier {
        body.push_str(&format!("<p class=\"earlier\">{}</p>\n", esc(line)));
    }
}

fn front_page(
    g: &Gathered,
    plan: &FrontPlan,
    print: &PrintPlan,
    labels: &[Option<String>],
) -> Vec<u8> {
    let e = &g.edition;
    let mut ears = format!("No. {}", e.number());
    let sunday = crate::newspaper::sunday(e.date);
    if !e.place.is_empty() {
        ears.push_str(&format!(" · {}", e.place));
    }
    let mut body = String::new();
    if !print.skybox.is_empty() {
        let teasers: Vec<String> = print
            .skybox
            .iter()
            .map(|t| {
                let label = labels[t.section]
                    .as_ref()
                    .map(|l| format!(" {l}"))
                    .unwrap_or_default();
                format!(
                    "<a href=\"{}\">{}{}</a>",
                    section_file(t.section),
                    esc(&t.title),
                    esc(&label)
                )
            })
            .collect();
        body.push_str(&format!(
            "<p class=\"skybox\">{}</p>\n",
            teasers.join(" · ")
        ));
    }
    body.push_str(&format!(
        "<div class=\"masthead\"><p class=\"issue\"><span class=\"ears\">{}</span>{}</p><h1 class=\"paper\">{}</h1>\
         <p class=\"dateline\">{}</p></div>\n",
        esc(&ears),
        if sunday { " · Sunday edition" } else { "" },
        esc(&e.paper),
        esc(&long_date(e.date))
    ));
    if let Some(w) = &e.weather_line {
        body.push_str(&format!("<p class=\"weather\">{}</p>\n", esc(w)));
    }
    let meta_of = |s: usize, a: usize| {
        let art = &e.sections[s].articles[a];
        let meta = match &art.meta {
            Some(m) => format!("{} · {m}", e.sections[s].title),
            None => e.sections[s].title.clone(),
        };
        format!("<span class=\"meta\">{}</span>", esc(&meta))
    };
    // A tile sits under its section's label already, so its meta leaves the section name out;
    // it starts with the section's page label instead.
    let tile_meta = |s: usize, a: usize| {
        let parts: Vec<&str> = labels[s]
            .as_deref()
            .into_iter()
            .chain(e.sections[s].articles[a].meta.as_deref())
            .collect();
        match parts.is_empty() {
            true => String::new(),
            false => format!(
                "<br/><span class=\"meta\">{}</span>",
                esc(&parts.join(" · "))
            ),
        }
    };
    let link = |s: usize, a: usize| {
        format!(
            "<a href=\"{}#a{}\">{}</a>",
            section_file(s),
            a + 1,
            esc(&e.sections[s].articles[a].title)
        )
    };
    if let Some((s, a)) = plan.lead {
        body.push_str(&format!(
            "<h2 class=\"lead\" id=\"t{s}-{a}\">{}</h2>\n<p>{}</p>\n",
            link(s, a),
            meta_of(s, a)
        ));
        let art = &e.sections[s].articles[a];
        earlier(&mut body, art);
        let opening = |text: &str| {
            with_photos(
                &crate::print::story_opening(text, &e.sections[s].key, e.design.opening),
                s,
                a,
                art.photos.len(),
            )
        };
        match &print.jump {
            Some(j) if (j.section, j.article) == (s, a) => {
                body.push_str(&opening(&j.opening));
                let label = labels[s].as_deref().unwrap_or(&e.sections[s].title);
                body.push_str(&format!(
                    "\n<p class=\"jump\" id=\"jump\"><a href=\"{}#a{}\">Continued on {}: {} \u{203a}</a></p>\n",
                    section_file(s),
                    a + 1,
                    esc(label),
                    esc(&j.slug)
                ));
            }
            _ if print.whole == Some((s, a)) => {
                body.push_str(&opening(&art.body));
                body.push('\n');
            }
            _ => {
                if let Some(t) = &art.teaser {
                    body.push_str(&format!("<p>{}</p>\n", esc(t)));
                }
            }
        }
    }
    use crate::next::layout::Size;
    let mut tiles = plan.tiles.as_slice();
    while let Some(&(s, a)) = tiles.first() {
        let index = plan.tiles.len() - tiles.len();
        if let Some(minutes) = plan.minutes(index, &e.sections[s].articles[a]) {
            let section = &e.sections[s];
            let article = &section.articles[a];
            let label = if sunday { "Sunday reading" } else { "In depth" };
            body.push_str(&format!(
                "<div class=\"feature\"><p class=\"label\">{label} · {} · {minutes} min read</p>\n\
             <h2 id=\"t{s}-{a}\">{}</h2>\n",
                esc(&section.title),
                link(s, a)
            ));
            if !article.photos.is_empty() {
                let alt = article
                    .extra
                    .photos
                    .first()
                    .and_then(|p| p.alt.as_deref())
                    .unwrap_or("");
                body.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\"/>\n",
                    photo_file(s, a, 0),
                    esc(alt)
                ));
            }
            if let Some(deck) = &article.teaser {
                body.push_str(&format!(
                    "<p>{}</p>\n",
                    esc(&crate::print::shorten(deck, 180))
                ));
            }
            if let Some(source) = &article.meta {
                body.push_str(&format!("<p class=\"meta\">{}</p>\n", esc(source)));
            }
            body.push_str("</div>\n");
            tiles = &tiles[1..];
            continue;
        }
        let count = tiles
            .iter()
            .take_while(|&&(s, a)| e.sections[s].articles[a].extra.size != Size::Feature)
            .count();
        body.push_str("<table class=\"cols\">\n");
        let columns = e.design.count(e.large_print);
        for row in tiles[..count].chunks(columns) {
            body.push_str("<tr>");
            for &(s, a) in row {
                let art = &e.sections[s].articles[a];
                let mut detail = if art.extra.size == Size::Headline {
                    String::new()
                } else {
                    tile_meta(s, a)
                };
                if matches!(art.extra.size, Size::Standard | Size::Brief)
                    && let Some(deck) = &art.teaser
                {
                    let length = if art.extra.size == Size::Brief {
                        80
                    } else {
                        180
                    };
                    detail.push_str(&format!(
                        "<p>{}</p>",
                        esc(&crate::print::shorten(deck, length))
                    ));
                }
                body.push_str(&format!(
                    "<td><p class=\"label\">{}</p><a id=\"t{s}-{a}\" href=\"{}#a{}\">{}</a>{detail}</td>",
                    esc(&e.sections[s].title), section_file(s), a+1, esc(&art.title)
                ));
            }
            for _ in row.len()..columns {
                body.push_str("<td></td>");
            }
            body.push_str("</tr>\n");
        }
        body.push_str("</table>\n");
        tiles = &tiles[count..];
    }
    body.push_str("<h2>Inside today</h2>\n<ul class=\"index\">\n");
    for (i, s) in e.sections.iter().enumerate() {
        let count = match (s.articles.len(), &s.unavailable) {
            (0, Some(u)) if u == crate::sources::feeds::NO_NEW_STORIES => {
                "no new stories".to_owned()
            }
            (0, Some(_)) => "unavailable".to_owned(),
            (1, _) => "1 item".to_owned(),
            (n, _) => format!("{n} items"),
        };
        let count = match &labels[i] {
            Some(l) => format!("{l} · {count}"),
            None => count,
        };
        body.push_str(&format!(
            "<li><a href=\"{}\">{}</a> <span class=\"meta\">{}</span></li>\n",
            section_file(i),
            esc(&s.title),
            esc(&count)
        ));
    }
    body.push_str("</ul>\n");
    page(&e.full_title(), &body)
}

fn section_page(
    e: &Edition,
    i: usize,
    plan: &FrontPlan,
    print: &PrintPlan,
    labels: &[Option<String>],
    grids: &[GridPicture],
) -> Vec<u8> {
    let s = &e.sections[i];
    let mut body = String::new();
    // the folio: where a page's would be, since a section starts on a fresh screen (§5.2)
    if let Some(l) = &labels[i] {
        body.push_str(&format!(
            "<p class=\"folio\"><b>{}</b> · {} · {} · {}</p>\n",
            esc(l),
            esc(&s.title),
            esc(&e.paper),
            e.date.format("%a, %b %-d")
        ));
    }
    body.push_str(&format!(
        "<h1 class=\"section-head\" id=\"top\">{}</h1>\n",
        esc(&s.title)
    ));
    if let Some(k) = &s.kicker {
        body.push_str(&format!("<p class=\"kicker\">{}</p>\n", esc(k)));
    }
    if !s.brief.is_empty() {
        body.push_str("<p class=\"meta\">AI-written section brief</p>\n");
        for line in &s.brief {
            body.push_str(&format!("<p>{}</p>\n", esc(line)));
        }
    }
    let nudge = crate::sources::nudges::is_nudge(&s.key);
    if s.articles.len() >= 2 && !nudge {
        body.push_str("<p class=\"in-section\">In this section</p>\n<ul class=\"toc\">\n");
        for (j, a) in s.articles.iter().enumerate() {
            body.push_str(&format!(
                "<li><a href=\"#a{}\">{}</a></li>\n",
                j + 1,
                esc(&a.title)
            ));
        }
        body.push_str("</ul>\n");
    }
    for (j, a) in s.articles.iter().enumerate() {
        if j > 0 {
            use crate::design::Separator;
            body.push_str(match e.design.separator {
                Separator::Line => "<div class=\"rule\"></div>\n",
                Separator::Ornament => "<p class=\"ornament\">•  •  •</p>\n",
                Separator::Space => "<div class=\"story-space\"></div>\n",
            });
        }
        // the lead printed whole on the front page is a refer here (§5.4)
        if print.whole == Some((i, j)) {
            body.push_str(&format!(
                "<p class=\"refer\" id=\"a{}\"><a href=\"front.xhtml#t{i}-{j}\">{}</a> — on {FRONT_LABEL}</p>\n",
                j + 1,
                esc(&a.title)
            ));
            continue;
        }
        let jump = print
            .jump
            .as_ref()
            .filter(|x| (x.section, x.article) == (i, j));
        let content = if s.key == "magazine:cover" {
            let (picture, lines) = crate::next::magazine::cover_parts(&a.body);
            body.push_str(&with_photos(picture, i, j, a.photos.len()));
            lines
        } else {
            &a.body
        };
        match jump {
            Some(x) => body.push_str(&format!(
                "<p class=\"jumphead\" id=\"a{}\"><b>{}</b> · <a href=\"front.xhtml#jump\">Continued from {FRONT_LABEL}</a></p>\n\
                 <p class=\"jumptitle\">{}</p>\n",
                j + 1,
                esc(&x.slug),
                esc(&a.title)
            )),
            None => body.push_str(&format!(
                "<h2 class=\"headline\" id=\"a{}\">{}</h2>\n",
                j + 1,
                esc(&a.title)
            )),
        }
        if let Some(m) = &a.meta {
            body.push_str(&format!("<p class=\"meta\">{}</p>\n", esc(m)));
        }
        earlier(&mut body, a);
        let mut story = with_pull(
            jump.map_or(content, |x| x.rest.as_str()),
            print.pulls.get(&(i, j)),
        );
        for g in grids {
            story = story.replace(&g.table, &g.html);
        }
        let story = if jump.is_none() {
            crate::print::story_opening(&story, &s.key, e.design.opening)
        } else {
            story.as_str().into()
        };
        body.push_str(&with_photos(&story, i, j, a.photos.len()));
        body.push('\n');
        // a nudge's page has one link, the tap that accepts it (interests design §7)
        if nudge {
            continue;
        }
        let front = if plan.contains(i, j) {
            format!("front.xhtml#t{i}-{j}")
        } else {
            "front.xhtml".to_string()
        };
        body.push_str(&format!(
            "<p class=\"back\"><a href=\"#top\">\u{21a9} {}</a> · <a href=\"{front}\">\u{21a9} Front page</a></p>\n",
            esc(&s.title)
        ));
    }
    if let Some(u) = &s.unavailable {
        body.push_str(&format!("<p class=\"unavailable\">{}</p>\n", esc(u)));
    }
    if let Some(kind) = s
        .key
        .strip_prefix("magazine:")
        .and_then(|k| k.split(':').next())
    {
        body = format!(r#"<div class="mag-{}">{body}</div>"#, esc(kind));
    }
    page(&s.title, &body)
}

fn nav(e: &Edition) -> Vec<u8> {
    let mut ol = String::from("<li><a href=\"front.xhtml\">Front page</a></li>\n");
    for (i, s) in e.sections.iter().enumerate() {
        ol.push_str(&format!(
            "<li><a href=\"{}\">{}</a>",
            section_file(i),
            esc(&s.title)
        ));
        if !s.articles.is_empty() {
            ol.push_str("<ol>");
            for (j, a) in s.articles.iter().enumerate() {
                ol.push_str(&format!(
                    "<li><a href=\"{}#a{}\">{}</a></li>",
                    section_file(i),
                    j + 1,
                    esc(&a.title)
                ));
            }
            ol.push_str("</ol>");
        }
        ol.push_str("</li>\n");
    }
    page(
        "Contents",
        &format!("<nav epub:type=\"toc\" id=\"toc\"><h1>Contents</h1><ol>\n{ol}</ol></nav>"),
    )
}

fn ncx(e: &Edition, uid: &str) -> Vec<u8> {
    let mut order = 0;
    let mut next = || {
        order += 1;
        order
    };
    let point = |id: String, n: u32, label: &str, src: &str, inner: &str| {
        format!(
            "<navPoint id=\"{id}\" playOrder=\"{n}\"><navLabel><text>{}</text></navLabel>\
             <content src=\"{src}\"/>{inner}</navPoint>\n",
            esc(label)
        )
    };
    let mut map = point("front".into(), next(), "Front page", "front.xhtml", "");
    for (i, s) in e.sections.iter().enumerate() {
        let n = next();
        let mut inner = String::new();
        for (j, a) in s.articles.iter().enumerate() {
            inner.push_str(&point(
                format!("s{}a{}", i + 1, j + 1),
                next(),
                &a.title,
                &format!("{}#a{}", section_file(i), j + 1),
                "",
            ));
        }
        map.push_str(&point(
            format!("s{}", i + 1),
            n,
            &s.title,
            &section_file(i),
            &inner,
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n\
         <head><meta name=\"dtb:uid\" content=\"{}\"/><meta name=\"dtb:depth\" content=\"2\"/></head>\n\
         <docTitle><text>{}</text></docTitle>\n<navMap>\n{map}</navMap>\n</ncx>\n",
        esc(uid),
        esc(&e.full_title())
    )
    .into_bytes()
}

fn opf(e: &Edition, uid: &str, grids: &[Vec<GridPicture>]) -> Vec<u8> {
    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n\
         <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n\
         <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n\
         <item id=\"cover-image\" href=\"cover.jpg\" media-type=\"image/jpeg\" properties=\"cover-image\"/>\n\
         <item id=\"front\" href=\"front.xhtml\" media-type=\"application/xhtml+xml\"/>\n",
    );
    if e.design.embed() {
        manifest.push_str("<item id=\"title-font\" href=\"title.ttf\" media-type=\"font/ttf\"/>\n");
    }
    let mut spine = String::from("<itemref idref=\"front\"/>\n");
    for (i, s) in e.sections.iter().enumerate() {
        for (j, a) in s.articles.iter().enumerate() {
            for n in 0..a.photos.len() {
                manifest.push_str(&format!(
                    "<item id=\"p{}-{}-{}\" href=\"{}\" media-type=\"image/jpeg\"/>\n",
                    i + 1,
                    j + 1,
                    n + 1,
                    photo_file(i, j, n)
                ));
            }
        }
    }
    for (n, (href, _)) in e.assets.iter().enumerate() {
        manifest.push_str(&format!(
            "<item id=\"x{}\" href=\"{}\" media-type=\"image/png\"/>\n",
            n + 1,
            esc(href)
        ));
    }
    let images = grids.iter().flatten().filter_map(|p| p.image.as_ref());
    for (n, (href, _)) in images.enumerate() {
        manifest.push_str(&format!(
            "<item id=\"g{}\" href=\"{}\" media-type=\"image/png\"/>\n",
            n + 1,
            esc(href)
        ));
    }
    for i in 0..e.sections.len() {
        manifest.push_str(&format!(
            "<item id=\"s{n}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>\n",
            section_file(i),
            n = i + 1
        ));
        spine.push_str(&format!("<itemref idref=\"s{}\"/>\n", i + 1));
    }
    spine.push_str("<itemref idref=\"nav\" linear=\"no\"/>\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\" xml:lang=\"en\">\n\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
         <dc:identifier id=\"uid\">{uid}</dc:identifier>\n\
         <dc:title>{title}</dc:title>\n\
         <dc:creator id=\"creator\">{author}</dc:creator>\n\
         <meta refines=\"#creator\" property=\"file-as\">{author}</meta>\n\
         <dc:language>en</dc:language>\n\
         <dc:publisher>{author}</dc:publisher>\n\
         <dc:date>{date}</dc:date>\n\
         <meta property=\"dcterms:modified\">{date}T00:00:00Z</meta>\n\
         <meta name=\"cover\" content=\"cover-image\"/>\n\
         </metadata>\n<manifest>\n{manifest}</manifest>\n<spine toc=\"ncx\">\n{spine}</spine>\n</package>\n",
        uid = esc(uid),
        title = esc(&e.full_title()),
        author = crate::AUTHOR,
        date = e.date,
    )
    .into_bytes()
}

/// A fetched photo as it goes in an EPUB with `photos`.
pub fn page_photo(jpeg: &[u8], photos: Photos) -> Vec<u8> {
    match photos {
        Photos::Gray => crate::article::gray_jpeg(jpeg),
        Photos::Color => jpeg.to_vec(),
    }
}

/// Every file of the edition's EPUB. `cover` is the JPEG from [`crate::cover::render`].
pub fn render(g: &Gathered, cover: Vec<u8>) -> Files {
    render_as(g, cover, Photos::Gray)
}

/// [`render`] with the photos grayscale for e-ink, or as they were fetched.
pub fn render_as(g: &Gathered, cover: Vec<u8>, photos: Photos) -> Files {
    let e = &g.edition;
    let plan = crate::front::front_plan(g);
    let print = crate::print::print_plan(g, &plan);
    let labels = crate::print::epub_labels(&print.book);
    // the mini's grids as pictures: a Kindle sets a table as a stretched, zoomable box
    let grids: Vec<Vec<GridPicture>> = e
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            s.puzzle
                .as_ref()
                .map(|p| crate::puzzle::picture::pictures(p, i))
                .unwrap_or_default()
        })
        .collect();
    let uid = format!("urn:deckle:digest:{}", e.date);
    let mut files: Files = vec![
        ("mimetype".into(), b"application/epub+zip".to_vec()),
        (
            "META-INF/container.xml".into(),
            b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
              <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
              <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\
              </rootfiles></container>\n"
                .to_vec(),
        ),
        ("OEBPS/content.opf".into(), opf(e, &uid, &grids)),
        ("OEBPS/toc.ncx".into(), ncx(e, &uid)),
        ("OEBPS/nav.xhtml".into(), nav(e)),
        ("OEBPS/style.css".into(), edition_css(e).into_bytes()),
        ("OEBPS/cover.jpg".into(), cover),
        ("OEBPS/front.xhtml".into(), front_page(g, &plan, &print, &labels)),
    ];
    if e.design.embed() {
        files.push(("OEBPS/title.ttf".into(), e.masthead.bytes().to_vec()));
    }
    for (href, png) in &e.assets {
        files.push((format!("OEBPS/{href}"), png.clone()));
    }
    for (href, png) in grids.iter().flatten().filter_map(|p| p.image.as_ref()) {
        files.push((format!("OEBPS/{href}"), png.clone()));
    }
    for (i, pictures) in grids.iter().enumerate() {
        files.push((
            format!("OEBPS/{}", section_file(i)),
            section_page(e, i, &plan, &print, &labels, pictures),
        ));
        for (j, a) in e.sections[i].articles.iter().enumerate() {
            for (n, jpeg) in a.photos.iter().enumerate() {
                files.push((
                    format!("OEBPS/{}", photo_file(i, j, n)),
                    page_photo(jpeg, photos),
                ));
            }
        }
    }
    files
}

#[cfg(test)]
mod large_print_tests {
    use super::{LARGE_STYLE, STYLE, min_font_em, stylesheet};

    #[test]
    fn large_print_has_nothing_under_body_size() {
        // The regular paper has small print; the crossword's clue numbers stay small anywhere.
        assert!(min_font_em(STYLE, &[]) < 1.0);
        assert!(min_font_em(&stylesheet(true), &["table.grid span.n"]) >= 1.0);
        assert_eq!(stylesheet(false), STYLE);
        assert!(stylesheet(true).ends_with(LARGE_STYLE));
    }
}
