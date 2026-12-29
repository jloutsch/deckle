// SPDX-License-Identifier: GPL-3.0-or-later
//! Private reader annotations. Always date the act of pinning, not just its source.
use super::{Config, NaiveDate, Part, atlas::excerpt, checked_end, load};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Passage,
    Object,
    Character,
    Event,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Read {
        query: String,
    },
    Pin {
        term: String,
        part: usize,
        paragraph: usize,
        category: Kind,
    },
    Note {
        id: u64,
        text: String,
    },
    Thread {
        a: u64,
        b: u64,
        linked: bool,
    },
    Remove {
        id: u64,
    },
}

#[derive(Serialize, Deserialize)]
pub(super) struct Change {
    date: NaiveDate,
    id: u64,
    action: Action,
}

#[derive(Serialize)]
struct Hit {
    date: NaiveDate,
    part: usize,
    paragraph: usize,
    source: String,
    quote: String,
}

#[derive(Serialize)]
struct Pin {
    id: u64,
    added: NaiveDate,
    term: String,
    category: Kind,
    hit: Hit,
    note: String,
}

#[derive(Serialize, Default)]
pub struct Board {
    revision: u64,
    pins: Vec<Pin>,
    threads: Vec<(u64, u64)>,
    hits: Vec<Hit>,
    more: bool,
}

fn pattern(term: &str) -> Result<Regex, String> {
    if !(2..=80).contains(&term.chars().count())
        || term != term.trim()
        || term.contains(char::is_control)
    {
        return Err("Choose a short phrase from the story.".into());
    }
    let bound = |c: char| if c.is_alphanumeric() { r"\b" } else { "" };
    RegexBuilder::new(&format!(
        "{}{}{}",
        bound(term.chars().next().unwrap()),
        regex::escape(term),
        bound(term.chars().last().unwrap())
    ))
    .case_insensitive(true)
    .build()
    .map_err(|_| "Invalid search phrase.".into())
}

fn hit(parts: &[Part], part: usize, paragraph: usize, re: &Regex) -> Option<Hit> {
    let p = parts.get(part.checked_sub(1)?)?;
    let text = p.paragraphs.get(paragraph)?;
    let m = re.find(text)?;
    Some(Hit {
        date: p.date,
        part,
        paragraph,
        source: if p.source.is_empty() {
            p.heading.clone()
        } else {
            p.source.clone()
        },
        quote: excerpt(text, m.start(), m.end()),
    })
}

impl Board {
    fn has(&self, id: u64) -> bool {
        self.pins.iter().any(|p| p.id == id)
    }
    fn apply(&mut self, parts: &[Part], change: &Change) -> Result<(), String> {
        match &change.action {
            Action::Read { .. } => return Err("Unexpected evidence action.".into()),
            Action::Pin {
                term,
                part,
                paragraph,
                category,
            } => {
                let hit = hit(parts, *part, *paragraph, &pattern(term)?)
                    .filter(|h| h.date <= change.date)
                    .ok_or("Choose a passage from a read issue.")?;
                self.pins.push(Pin {
                    id: change.id,
                    added: change.date,
                    term: term.clone(),
                    category: *category,
                    hit,
                    note: String::new(),
                });
            }
            Action::Note { id, text } => {
                if text.chars().count() > 2000 {
                    return Err("Keep the theory under 2,001 characters.".into());
                }
                if let Some(p) = self.pins.iter_mut().find(|p| p.id == *id) {
                    p.note = text.clone();
                }
            }
            Action::Thread { a, b, linked } => {
                let pair = (*a.min(b), *a.max(b));
                self.threads.retain(|t| *t != pair);
                if *linked && self.has(*a) && self.has(*b) {
                    self.threads.push(pair);
                }
            }
            Action::Remove { id } => {
                self.pins.retain(|p| p.id != *id);
                self.threads.retain(|(a, b)| a != id && b != id);
            }
        }
        Ok(())
    }
}

pub fn board(
    cfg: &Config,
    revision: u64,
    through: NaiveDate,
    action: Action,
) -> Result<Board, String> {
    let mut run = load(cfg)?;
    let parts = &run.parts[..checked_end(&run, revision, through)?];
    let mut out = Board {
        revision,
        ..Default::default()
    };
    for change in run.evidence.iter().filter(|c| c.date <= through) {
        out.apply(parts, change)?;
    }
    if let Action::Read { query } = action {
        if !query.is_empty() {
            let re = pattern(&query)?;
            'parts: for (i, p) in parts.iter().enumerate().rev() {
                for j in 0..p.paragraphs.len() {
                    if let Some(h) = hit(parts, i + 1, j, &re) {
                        if out.hits.len() == 200 {
                            out.more = true;
                            break 'parts;
                        }
                        out.hits.push(h);
                    }
                }
            }
        }
        return Ok(out);
    }
    if run.read_through != Some(through) {
        return Err("Return to your bookmark to edit the board.".into());
    }
    match &action {
        Action::Pin {
            term,
            part,
            paragraph,
            ..
        } => {
            if out.pins.iter().any(|p| {
                p.hit.part == *part
                    && p.hit.paragraph == *paragraph
                    && p.term.to_lowercase() == term.to_lowercase()
            }) {
                return Err("This passage is already pinned.".into());
            }
        }

        Action::Thread { a, b, .. } if a == b || !out.has(*a) || !out.has(*b) => {
            return Err("Choose two different pins.".into());
        }
        Action::Note { id, .. } | Action::Remove { id } if !out.has(*id) => {
            return Err("Choose an existing pin.".into());
        }
        _ => {}
    }
    let id = revision.checked_add(1).ok_or("Invalid serial revision")?;
    let change = Change {
        date: through,
        id,
        action,
    };
    out.apply(parts, &change)?;
    run.evidence.push(change);
    out.revision = run.save(cfg, revision)?.revision;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{Selection, bookmark, prepare_mode, stop};
    use super::*;
    #[test]
    fn dracula_evidence_replays_only_the_clues_and_theories_known_then() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = Config {
            press_path: Some(tmp.path().join("press.json")),
            ..Default::default()
        };
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/serial/Dracula.epub");
        let day = |m, n| NaiveDate::from_ymd_opt(2001, m, n).unwrap();
        let prepare = |sel| prepare_mode(&cfg, &source, day(5, 3), 0, true, sel).unwrap();
        let preview = prepare(None);
        let saved = prepare(Some(Selection {
            revision: 0,
            fingerprint: preview.fingerprint,
            first: 0,
            dates: preview.parts.iter().map(|p| p.date).collect(),
            previous: false,
            recap: false,
            cards: false,
        }));

        let early = day(5, 4);
        let late = day(7, 6);
        let read = |query: &str| Action::Read {
            query: query.into(),
        };
        let note = |id, text: &str| Action::Note {
            id,
            text: text.into(),
        };
        let pin = |term: &str, h: &Hit| Action::Pin {
            term: term.into(),
            part: h.part,
            paragraph: h.paragraph,
            category: Kind::Object,
        };
        let call = |r, d, a| board(&cfg, r, d, a);
        assert!(call(saved.revision, early, read("")).is_err());
        let mut r = bookmark(&cfg, saved.revision, Some(early))
            .unwrap()
            .revision;
        assert!(call(r, late, read("boxes")).is_err());
        assert!(call(r, early, read("boxes")).unwrap().hits.is_empty());
        let matches = call(r, early, read("CRUCIFIX")).unwrap();
        let first = &matches.hits[0];
        assert_eq!(first.part, 2);
        assert!(call(r, early, pin("boxes", first)).is_err());
        let result = call(r, early, pin("crucifix", first)).unwrap();
        let a = result.pins[0].id;
        assert!(call(r, early, read("")).is_err());
        let before = call(result.revision, early, note(a, "A warning?")).unwrap();
        r = bookmark(&cfg, before.revision, Some(late))
            .unwrap()
            .revision;
        assert!(call(r, early, note(a, "Backdated")).is_err());
        assert!(call(r, day(5, 6), read("")).is_err());
        assert!(call(r, late, Action::Remove { id: 9999 }).is_err());
        assert!(
            call(
                r,
                late,
                Action::Thread {
                    a,
                    b: a,
                    linked: true
                }
            )
            .is_err()
        );
        let refs = call(r, late, read("crucifix")).unwrap();
        assert!(refs.hits.len() > matches.hits.len());
        let book = load(&cfg).unwrap();
        for h in &refs.hits {
            let p = &book.parts[h.part - 1];
            assert!(
                h.date == p.date && h.date <= late && p.paragraphs[h.paragraph].contains(&h.quote)
            );
        }
        let old = call(r, late, read("mirror")).unwrap();
        let later = call(r, late, pin("mirror", &old.hits[0])).unwrap();
        let b = later.pins[1].id;
        assert!(later.pins[1].hit.date < late);
        let linked = call(later.revision, late, Action::Thread { a, b, linked: true }).unwrap();
        let changed = call(linked.revision, late, note(a, "Private July theory")).unwrap();
        let again = call(changed.revision, late, read("")).unwrap();
        assert_eq!(again.threads, [(a, b)]);
        assert_eq!(again.pins[0].note, "Private July theory");
        assert!(
            !serde_json::to_string(&super::super::current(&cfg).unwrap())
                .unwrap()
                .contains("Private July theory")
        );
        let mut rewind = call(again.revision, early, read("")).unwrap();
        rewind.revision = before.revision;
        assert_eq!(
            serde_json::to_value(rewind).unwrap(),
            serde_json::to_value(before).unwrap()
        );
        let cut = call(
            again.revision,
            late,
            Action::Thread {
                a: b,
                b: a,
                linked: false,
            },
        )
        .unwrap();
        assert!(cut.threads.is_empty());
        let relink = call(cut.revision, late, Action::Thread { a, b, linked: true }).unwrap();
        let removed = call(relink.revision, late, Action::Remove { id: b }).unwrap();
        assert_eq!(removed.pins.len(), 1);
        assert!(removed.threads.is_empty());
        let rolled = bookmark(&cfg, removed.revision, Some(early)).unwrap();
        assert_eq!(
            call(rolled.revision, early, read("")).unwrap().pins[0].note,
            "A warning?"
        );
        stop(&cfg, rolled.revision).unwrap();
        assert!(load(&cfg).unwrap().evidence.is_empty());
    }
}
