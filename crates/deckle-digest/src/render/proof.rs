// SPDX-License-Identifier: GPL-3.0-or-later
//! One spine item of the actual EPUB, with only its local images.
use super::*;
use crate::next::edits::{Edits, Story};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Chapter {
    pub key: String,
    pub file: String,
    pub title: String,
}

#[derive(Serialize)]
pub struct Proof {
    pub desk: Vec<DeskRow>,
    pub snapshot: u64,
    pub face: Option<String>,
    pub front: Vec<String>,
    pub news: Vec<String>,
    pub photos: BTreeMap<String, usize>,
    pub file: String,
    pub chapters: Vec<Chapter>,
    pub stories: BTreeMap<String, Story>,
    pub xhtml: String,
    pub css: String,
    pub images: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub struct DeskRow {
    pub section: String,
    pub title: String,
    pub source: String,
    pub words: usize,
    pub coverage: Option<Box<crate::desk::Coverage>>,
}

pub fn compose(
    original: &Gathered,
    history: &[crate::newspaper::EarlierStory],
    edits: &Edits,
) -> Gathered {
    let mut g = original.clone();
    apply(&mut g, history, edits, &Default::default());
    g
}

pub fn apply(
    g: &mut Gathered,
    history: &[crate::newspaper::EarlierStory],
    edits: &Edits,
    desk: &crate::desk::Desk,
) {
    edits.apply(&mut g.edition, &mut g.news, &mut g.reading, desk, history);
    g.long_reads.retain(|lr| !edits.omitted("reading", &lr.id));
    g.reading_outcomes
        .retain(|(id, _)| !edits.omitted("reading", id));
    crate::newspaper::compose(&mut g.edition, history, edits);
    edits.layout.reorder(g);
    g.style_pictures();
}

pub fn render(
    snapshot: u64,
    original: &Gathered,
    history: &[crate::newspaper::EarlierStory],
    edits: &Edits,
    section: Option<&str>,
) -> Proof {
    let g = compose(original, history, edits);
    prepared(snapshot, &g, section)
}

pub fn prepared(snapshot: u64, g: &Gathered, section: Option<&str>) -> Proof {
    let mut desk = Vec::new();
    let mut photos = BTreeMap::new();
    let e = &g.edition;
    let plan = crate::front::front_plan(g);
    let print = crate::print::print_plan(g, &plan);
    let labels = crate::print::epub_labels(&print.book);
    let mut stories = BTreeMap::new();
    let mut chapters = Vec::new();
    for (i, s) in e.sections.iter().enumerate() {
        let file = section_file(i);
        chapters.push(Chapter {
            key: s.key.clone(),
            title: s.title.clone(),
            file: file.clone(),
        });
        for (j, a) in s.articles.iter().enumerate() {
            if a.extra.saved_id.is_none() && !g.news.contains(&i) {
                continue;
            }
            if g.news.contains(&i) {
                desk.push(DeskRow {
                    section: s.title.clone(),
                    title: a.title.clone(),
                    source: a.outlet.clone().unwrap_or_else(|| s.title.clone()),
                    words: crate::desk::words(a),
                    coverage: a.extra.coverage.clone(),
                });
            }
            let story = crate::next::layout::identity(&s.key, a);
            photos.insert(format!("{file}#a{}", j + 1), a.photos.len());
            stories.insert(format!("{file}#a{}", j + 1), story);
        }
    }
    let mut images = BTreeMap::new();
    let current = chapters
        .iter()
        .position(|s| Some(s.key.as_str()) == section);
    let (file, html) = if let Some(i) = current {
        let grids = e.sections[i]
            .puzzle
            .as_ref()
            .map(|p| crate::puzzle::picture::pictures(p, i))
            .unwrap_or_default();
        let page = section_page(e, i, &plan, &print, &labels, &grids);
        for (path, png) in grids.iter().filter_map(|grid| grid.image.as_ref()) {
            images.insert(
                path.clone(),
                format!("data:image/png;base64,{}", STANDARD.encode(png)),
            );
        }
        (section_file(i), page)
    } else {
        ("front.xhtml".into(), front_page(g, &plan, &print, &labels))
    };
    let xhtml = String::from_utf8(html).expect("EPUB pages are UTF-8");
    for (path, png) in &e.assets {
        if xhtml.contains(path) {
            images.insert(
                path.clone(),
                format!("data:image/png;base64,{}", STANDARD.encode(png)),
            );
        }
    }
    for (i, s) in e.sections.iter().enumerate() {
        for (j, a) in s.articles.iter().enumerate() {
            for (n, jpeg) in a.photos.iter().enumerate() {
                let path = photo_file(i, j, n);
                if xhtml.contains(&path) {
                    images.insert(
                        path,
                        format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)),
                    );
                }
            }
        }
    }
    Proof {
        desk,
        front: plan
            .lead
            .iter()
            .chain(&plan.tiles)
            .map(|&(s, a)| format!("{}#a{}", section_file(s), a + 1))
            .collect(),
        news: g.news.iter().map(|&i| e.sections[i].key.clone()).collect(),
        photos,
        snapshot,
        file,
        chapters,
        stories,
        xhtml,
        face: e.design.face.clone(),
        css: e.design.css(e.large_print),
        images,
    }
}
