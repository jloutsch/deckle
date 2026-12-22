// SPDX-License-Identifier: GPL-3.0-or-later
//! A map of the final PDF pass. Page indexes here are physical, zero based.
use super::*;
use std::collections::HashSet;

#[derive(Serialize)]
pub struct Review {
    pub pages: Vec<Page>,
    pub checks: Vec<Check>,
}

#[derive(Serialize)]
pub struct Page {
    pub label: String,
    pub section: Option<String>,
}

#[derive(Serialize)]
pub struct Check {
    pub kind: Kind,
    pub page: usize,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piece: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<usize>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Unavailable,
    Empty,
    Repeat,
    Photo,
    PhotoAlt,
    PhotoCredit,
    PhotoSmall,
    Blank,
    Spill,
    Sparse,
    NoContent,
}

pub(super) fn inspect(
    g: &Gathered,
    lay: &Layout,
    doc: &Doc,
    labels: &[String],
    print: &PrintPlan,
) -> Review {
    let sections = &g.edition.sections;
    let at = |a: usize| lay.anchors[a].map_or(0, |(p, _)| p);
    let mut pages: Vec<_> = labels
        .iter()
        .map(|label| Page {
            label: label.clone(),
            section: None,
        })
        .collect();
    let mut checks = Vec::new();
    let mut warn = |kind, page, detail| {
        checks.push(Check {
            kind,
            page,
            detail,
            piece: None,
            photo: None,
        })
    };
    let mut photo_checks = Vec::new();
    // A lead can print on a different page from the article anchor.
    let mut image_pages = vec![None; doc.images.len()];
    for (page, ops) in lay.pages.iter().enumerate() {
        for op in ops {
            if let Op::Image { image, .. } = op
                && let Some(slot) = image_pages.get_mut(*image)
            {
                *slot = Some(page);
            }
        }
    }
    if sections
        .iter()
        .all(|s| s.articles.is_empty() && s.puzzle.is_none() && s.weather.is_none())
    {
        warn(Kind::NoContent, 0, String::new());
    }
    for (page, ops) in lay.pages.iter().enumerate() {
        if ops.is_empty() {
            warn(Kind::Blank, page, String::new());
        }
    }
    if at(doc.front_end) > 0 {
        warn(Kind::Spill, at(doc.front_end), String::new());
    }
    let mut titles = HashSet::new();
    let mut links = HashSet::new();
    // The first anchors are the sections, followed by each article in paper order.
    let mut story = sections.len();
    for (i, s) in sections.iter().enumerate() {
        let start = at(i);
        let end = if i + 1 < sections.len() {
            at(i + 1)
        } else {
            pages.len()
        };
        for p in pages.iter_mut().take(end).skip(start) {
            p.section = Some(s.title.clone());
        }
        // Only flag the final continuation, never a short standalone section or photo page.
        if end > start + 1 && sparse(&lay.pages[end - 1], lay.top + (lay.bottom - lay.top) * 0.2) {
            warn(Kind::Sparse, end - 1, s.title.clone());
        }
        if let Some(why) = &s.unavailable {
            warn(Kind::Unavailable, start, format!("{} — {why}", s.title));
        } else if s.articles.is_empty() && s.weather.is_none() && s.puzzle.is_none() {
            warn(Kind::Empty, start, s.title.clone());
        }
        for (j, a) in s.articles.iter().enumerate() {
            let page = if print.whole == Some((i, j)) {
                0
            } else {
                at(story)
            };
            story += 1;
            if g.news.contains(&i) && !crate::front::is_recurring_feature(&a.title) {
                let name = a
                    .title
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                let same_title = !name.is_empty() && !titles.insert(name);
                let same_link = a
                    .url
                    .as_deref()
                    .and_then(crate::desk::canonical)
                    .is_some_and(|link| !links.insert(link));
                if same_title || same_link {
                    warn(Kind::Repeat, page, a.title.clone());
                }
            }
            // The cover repeats the lead picture. Report it once, on its story.
            let magazine_id = s
                .key
                .strip_prefix("magazine:")
                .and_then(|k| k.split_once(':'))
                .map(|(_, id)| id);
            if crate::next::pen::original(a) || magazine_id.is_some() {
                for (n, (jpeg, meta)) in a.photos.iter().zip(&a.extra.photos).enumerate() {
                    let page = a
                        .extra
                        .source
                        .as_ref()
                        .map(|s| s.id.as_str())
                        .or(magazine_id)
                        .and_then(|id| doc.photo_ids.get(&format!("pen-{id}-{n}")))
                        .and_then(|&i| image_pages[i])
                        .unwrap_or(page);
                    let mut warn = |kind, page, detail| {
                        photo_checks.push(Check {
                            kind,
                            page,
                            detail,
                            photo: Some(n),
                            piece: magazine_id
                                .map(|id| format!("magazine:{id}"))
                                .or_else(|| a.extra.source.as_ref().map(|s| s.id.clone())),
                        })
                    };
                    let detail = format!("{} · {}", a.title, n + 1);
                    if meta.alt.is_none() {
                        warn(Kind::PhotoAlt, page, detail.clone());
                    }
                    if meta.credit.is_none() {
                        warn(Kind::PhotoCredit, page, detail.clone());
                    }
                    if image::ImageReader::with_format(
                        std::io::Cursor::new(jpeg),
                        image::ImageFormat::Jpeg,
                    )
                    .into_dimensions()
                    .is_ok_and(|(w, h)| w < 600 || h < 250)
                    {
                        warn(Kind::PhotoSmall, page, detail);
                    }
                }
            }
            if a.body.split("__DECKLE_PHOTO_").skip(1).any(|tail| {
                tail.split_once("__")
                    .and_then(|(n, _)| n.parse::<usize>().ok())
                    .and_then(|n| a.photos.get(n))
                    .is_none_or(|bytes| image::load_from_memory(bytes).is_err())
            }) {
                warn(Kind::Photo, page, a.title.clone());
            }
        }
    }
    checks.extend(photo_checks);
    Review { pages, checks }
}

fn sparse(ops: &[Op], threshold: f32) -> bool {
    ops.iter().any(|op| matches!(op, Op::Text { .. }))
        && ops.iter().all(|op| match op {
            Op::Image { .. } | Op::Rect { .. } => false,
            Op::Text { y, .. } => *y < threshold,
            Op::Line { y1, y2, .. } => y1.max(*y2) < threshold,
            _ => true,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_continuations_exclude_photos_and_blank_pages() {
        let text = Op::Text {
            x: 0.,
            y: 40.,
            face: Face::Regular,
            size: 12.,
            text: "End".into(),
        };
        assert!(sparse(std::slice::from_ref(&text), 100.));
        assert!(!sparse(std::slice::from_ref(&text), 35.));
        assert!(!sparse(&[], 100.));
        assert!(!sparse(
            &[
                text,
                Op::Image {
                    image: 0,
                    x: 0.,
                    y: 40.,
                    w: 10.,
                    h: 40.
                }
            ],
            100.
        ));
    }

    #[test]
    fn proof_matches_export_and_points_to_actual_pages() {
        let mut g = super::super::tests::paper();
        let sections = &mut g.edition.sections;
        sections[1].articles[0].title = sections[0].articles[0].title.clone();
        sections[1].articles[0]
            .body
            .push_str("<img src=\"__DECKLE_PHOTO_7__\"/>");
        sections.push(crate::Section {
            title: "Town".into(),
            unavailable: Some("Offline".into()),
            ..Default::default()
        });
        sections.push(crate::Section {
            title: "Sports".into(),
            ..Default::default()
        });
        let screen = Screen::A5;
        let (pdf, review) = super::super::review(&g, screen, screen.photos());
        assert_eq!(pdf, render(&g, screen, screen.photos()));
        assert_eq!(review.pages[0].label, "A1");
        for (kind, name) in [
            (Kind::Repeat, "World"),
            (Kind::Photo, "World"),
            (Kind::Unavailable, "Town"),
            (Kind::Empty, "Sports"),
        ] {
            let check = review.checks.iter().find(|c| c.kind == kind).unwrap();
            assert_eq!(review.pages[check.page].section.as_deref(), Some(name));
        }
    }
}
