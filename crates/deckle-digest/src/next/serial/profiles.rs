// SPDX-License-Identifier: GPL-3.0-or-later
//! A reader's cast, rebuilt from a closed prefix. No whole-book name index.
use super::{Config, NaiveDate, Part, guide};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

#[derive(Serialize)]
pub struct Profile {
    name: String,
    aliases: BTreeSet<String>,
    history: Vec<Mention>,
    // Each unordered edge lives on the alphabetically first profile.
    connections: BTreeMap<String, Vec<Citation>>,
}

#[derive(Serialize)]
struct Citation {
    date: NaiveDate,
    part: usize,
    source: String,
    quote: String,
}

#[derive(Serialize)]
struct Mention {
    date: NaiveDate,
    part: usize,
    source: String,
    quote: String,
    together: Vec<String>,
    fragment: bool,
}

pub fn profiles(cfg: &Config, revision: u64, through: NaiveDate) -> Result<Vec<Profile>, String> {
    build(&super::read_prefix(cfg, revision, through)?)
}

// X-Ray needs repeated mentions. Include explicit introductions on day one.
fn names(parts: &[Part]) -> BTreeSet<String> {
    static INTRO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"\b(?:Mrs?\.|Dr\.|Ms\.|Miss|Professor|Count|Lord|Lady|Sir|Captain) (?:\p{Lu}\p{Ll}+ ){0,1}\p{Lu}\p{Ll}+\b"
    ).unwrap()
    });
    static INTRODUCED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"\b(?:I said, [“"]|my (?:other )?friend,? )(\p{Lu}\p{Ll}+ \p{Lu}\p{Ll}+)\b"#)
            .unwrap()
    });
    const LIMIT: usize = 256;
    let mut counts = BTreeSet::new();
    let mut names = BTreeSet::new();
    for (i, part) in parts.iter().enumerate() {
        for card in guide::characters(part, i + 1, &mut counts) {
            if part.paragraphs.iter().any(|p| p.contains(&card.name)) {
                names.insert(card.name);
                if names.len() >= LIMIT {
                    return names;
                }
            }
        }
        for p in &part.paragraphs {
            for c in INTRODUCED.captures_iter(p) {
                // A speaker may correct a surname-first introduction in
                // the same paragraph. Keep the already established form.
                if let Some((a, b)) = c[1].split_once(' ') {
                    let reverse = format!("{b} {a}");
                    if p.contains(&reverse) && names.contains(&reverse) {
                        continue;
                    }
                }
                names.insert(c[1].to_owned());
                if names.len() >= LIMIT {
                    return names;
                }
            }
            for m in INTRO.find_iter(p) {
                names.insert(m.as_str().to_owned());
                if names.len() >= LIMIT {
                    return names;
                }
            }
        }
    }
    names
}

// A short form with two possible owners is not proof of either identity.
fn dictionary(names: BTreeSet<String>) -> BTreeMap<String, String> {
    let mut forms = BTreeMap::<String, BTreeSet<String>>::new();
    for name in &names {
        let bare = guide::bare(name);
        let mut full = name;
        if !bare.contains(' ') {
            // A surname on its own cannot distinguish two titled people.
            if name == bare
                && names
                    .iter()
                    .filter(|n| guide::bare(n) == bare && n.as_str() != bare)
                    .count()
                    > 1
            {
                continue;
            }

            let candidates: BTreeSet<_> = names
                .iter()
                .filter(|other| {
                    let b = guide::bare(other);
                    if !b.contains(' ') {
                        return false;
                    }
                    let same_title = bare == name
                        || (b == *other
                            && !matches!(
                                name.split_whitespace().next(),
                                Some("Mrs." | "Miss" | "Ms.")
                            ))
                        || name.split_whitespace().next() == other.split_whitespace().next();
                    same_title
                        && (b.starts_with(&format!("{bare} ")) || b.ends_with(&format!(" {bare}")))
                })
                .map(|n| guide::bare(n))
                .collect();
            if candidates.len() > 1 {
                continue;
            }
            if let Some(b) = candidates.first() {
                full = names.iter().find(|n| guide::bare(n) == *b).unwrap();
            }
        }
        let canonical = names
            .iter()
            .filter(|n| guide::bare(n) == guide::bare(full) && guide::aliases(n, full))
            .max_by_key(|n| n.len())
            .unwrap_or(full);
        let mut add = |form: &str| {
            forms
                .entry(form.to_owned())
                .or_default()
                .insert(canonical.clone());
        };
        add(name);
        if bare.contains(' ') || name.starts_with("Count ") {
            add(bare);
        }
        if name.starts_with("Count ") {
            add("the Count");
            add("The Count");
        }
    }
    forms
        .into_iter()
        .filter_map(|(form, owners)| {
            if owners.len() != 1 {
                return None;
            }
            let owner = owners.into_iter().next()?;
            Some((form, owner))
        })
        .collect()
}

fn build(parts: &[Part]) -> Result<Vec<Profile>, String> {
    let forms = dictionary(names(parts));
    if forms.is_empty() {
        return Ok(vec![]);
    }
    // Longer forms must win at the same position.
    let mut keys: Vec<_> = forms.keys().map(|n| regex::escape(n)).collect();
    keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let pattern = Regex::new(&format!(r"\b(?:{})\b", keys.join("|")))
        .map_err(|_| "Too many names to build profiles.")?;
    let mut cast = BTreeMap::<String, Profile>::new();
    for (index, part) in parts.iter().enumerate() {
        for p in &part.paragraphs {
            if !pattern.is_match(p) {
                continue;
            }
            let mut sentences = guide::sentences(p).into_iter().peekable();
            for m in pattern.find_iter(p) {
                let variant = m.as_str();
                let name = &forms[variant];
                if p[..m.start()].ends_with("Castle ") {
                    continue;
                }
                let who = cast.entry(name.clone()).or_insert_with(|| Profile {
                    name: name.clone(),
                    aliases: BTreeSet::new(),
                    history: Vec::new(),
                    connections: BTreeMap::new(),
                });
                if name != variant && !who.aliases.iter().any(|a| a.eq_ignore_ascii_case(variant)) {
                    who.aliases.insert(variant.into());
                }
                // The sentence slices borrow this paragraph. Walk them in
                // offset order so a second mention gets its own evidence.
                let offset = |s: &str| s.as_ptr() as usize - p.as_ptr() as usize;
                while sentences
                    .peek()
                    .is_some_and(|s| offset(s) + s.len() <= m.start())
                {
                    sentences.next();
                }
                let sentence = sentences
                    .peek()
                    .copied()
                    .filter(|s| offset(s) <= m.start() && m.end() <= offset(s) + s.len());
                let quote = sentence.unwrap_or_else(|| {
                    let start = p[..m.start()]
                        .char_indices()
                        .rev()
                        .nth(70)
                        .map_or(0, |(i, _)| i);
                    let end = p[m.end()..]
                        .char_indices()
                        .nth(110)
                        .map_or(p.len(), |(i, _)| m.end() + i);
                    let start = if start == 0 {
                        0
                    } else {
                        p[start..m.start()]
                            .find(' ')
                            .map_or(m.start(), |i| start + i + 1)
                    };
                    let end = if end == p.len() {
                        end
                    } else {
                        p[m.end()..end].rfind(' ').map_or(m.end(), |i| m.end() + i)
                    };
                    &p[start..end]
                });
                let mut together = Vec::new();
                if sentence.is_some() {
                    for hit in pattern.find_iter(quote) {
                        if p[..offset(quote) + hit.start()].ends_with("Castle ") {
                            continue;
                        }
                        let other = &forms[hit.as_str()];
                        if other != name && !together.contains(other) {
                            together.push(other.clone());
                        }
                    }
                }
                let mention = Mention {
                    date: part.date,
                    part: index + 1,
                    source: if part.source.is_empty() {
                        part.heading.clone()
                    } else {
                        part.source.clone()
                    },
                    quote: quote.into(),
                    together,
                    fragment: sentence.is_none(),
                };
                // Collect all pairs before selecting the daily profile highlight.
                for other in &mention.together {
                    if name >= other {
                        continue;
                    }
                    let evidence = who.connections.entry(other.clone()).or_default();
                    if evidence.last().is_none_or(|c| c.date != part.date) {
                        evidence.push(Citation {
                            date: part.date,
                            part: index + 1,
                            source: mention.source.clone(),
                            quote: mention.quote.clone(),
                        });
                    }
                }
                // One cited passage per issue. Prefer shared evidence.
                if let Some(old) = who.history.last_mut().filter(|x| x.date == part.date) {
                    let score = |m: &Mention| {
                        (
                            !m.fragment,
                            m.together.len(),
                            m.quote.contains(name),
                            m.quote.len() > 40,
                        )
                    };
                    if score(&mention) > score(old) {
                        *old = mention;
                    }
                } else {
                    who.history.push(mention);
                }
            }
        }
    }
    let mut profiles: Vec<_> = cast.into_values().collect();
    profiles.sort_by_key(|p| std::cmp::Reverse(p.history.len()));
    Ok(profiles)
}

#[cfg(test)]
mod tests {
    use super::super::{Run, Selection, bookmark, load, prepare_mode};
    use super::*;

    #[test]
    fn pairs_survive_daily_highlight_selection_and_count_each_issue_once() {
        let part = |day, text: &str| Part {
            date: NaiveDate::from_ymd_opt(2001, 5, day).unwrap(),
            paragraphs: vec![text.into()],
            ..Default::default()
        };
        let people = build(&[
            part(
                1,
                "Dr. Reed greeted Mr. Vale at the station. Dr. Reed greeted Mr. Vale once again.",
            ),
            part(
                1,
                "Dr. Reed met Lady North at noon. Dr. Reed approached Castle Dracula.",
            ),
            part(
                2,
                "Mr. Vale introduced Dr. Reed to Count Dracula. Lady North left at noon.",
            ),
            part(3, "Dr. Reed and Lady North"),
        ])
        .unwrap();
        let links: Vec<_> = people
            .iter()
            .flat_map(|p| p.connections.iter().map(|(n, c)| (&p.name, n, c)))
            .collect();
        assert_eq!(links.len(), 4);
        assert!(links.iter().all(|(a, b, _)| a < b));
        let reed = people.iter().find(|p| p.name == "Dr. Reed").unwrap();
        assert_eq!(reed.connections["Mr. Vale"].len(), 2);
        let north = &reed.connections["Lady North"];
        assert_eq!(north.len(), 1);
        assert_eq!(north[0].part, 2);
        assert_eq!(
            people
                .iter()
                .find(|p| p.name == "Count Dracula")
                .unwrap()
                .connections["Dr. Reed"][0]
                .part,
            3
        );
    }

    #[test]
    fn a_later_alias_and_a_future_character_cannot_change_a_rewind() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = Config {
            press_path: Some(tmp.path().join("press.json")),
            ..Default::default()
        };
        let day = |n| NaiveDate::from_ymd_opt(2001, 5, n).unwrap();
        let part = |n, line: &str| Part {
            date: day(n),
            paragraphs: vec![line.into()],
            ..Default::default()
        };
        let mut run = Run {
            parts: vec![
                part(1, "Mr. Vale arrived by the morning train."),
                part(1, "Dr. Reed welcomed Mr. Vale to her office."),
                part(3, "Mr. Peter Vale spoke to Lady Future about the secret."),
            ],
            ..Default::default()
        };
        let expected = serde_json::to_value(build(&run.parts[..2]).unwrap()).unwrap();
        run.parts
            .push(part(4, "Mr. David Vale called on Mrs. Vale."));
        run.save(&cfg, 0).unwrap();
        assert!(profiles(&cfg, 1, day(1)).is_err());
        bookmark(&cfg, 1, Some(day(1))).unwrap();
        assert!(profiles(&cfg, 2, day(3)).is_err());
        assert!(profiles(&cfg, 1, day(1)).is_err());
        let cast = profiles(&cfg, 2, day(1)).unwrap();
        assert_eq!(serde_json::to_value(&cast).unwrap(), expected);
        let vale = cast.iter().find(|c| c.name == "Mr. Vale").unwrap();
        assert_eq!(vale.history.len(), 1);
        assert_eq!(vale.history[0].part, 2);
        assert_eq!(vale.history[0].together, ["Dr. Reed"]);
        bookmark(&cfg, 2, Some(day(4))).unwrap();
        assert!(profiles(&cfg, 3, day(2)).is_err());
        assert_eq!(
            serde_json::to_value(profiles(&cfg, 3, day(1)).unwrap()).unwrap(),
            expected
        );
        let cast = profiles(&cfg, 3, day(4)).unwrap();
        assert!(cast.iter().any(|p| p.name == "Mrs. Vale"));
        assert!(cast.iter().all(|p| !p.aliases.contains("Mr. Vale")));
        bookmark(&cfg, 3, Some(day(1))).unwrap();
        assert!(profiles(&cfg, 3, day(4)).is_err());
    }

    #[test]
    fn dracula_profiles_grow_only_with_read_evidence() {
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
        let r = bookmark(&cfg, saved.revision, Some(day(9, 25)))
            .unwrap()
            .revision;
        let run = load(&cfg).unwrap();
        for (through, expected, count) in [
            (day(5, 5), "Mr. Hawkins", 1),
            (day(5, 7), "Peter Hawkins", 2),
            (day(5, 12), "Mr. Peter Hawkins", 3),
            (day(9, 25), "Mr. Peter Hawkins", 12),
        ] {
            let cast = profiles(&cfg, r, through).unwrap();
            assert!(!cast.iter().any(|p| p.name == "Harker Jonathan"));
            let people: Vec<_> = cast
                .iter()
                .filter(|p| p.name.ends_with("Hawkins"))
                .collect();
            assert_eq!(people.len(), 1, "{through}");
            assert_eq!(people[0].name, expected);
            assert_eq!(people[0].history.len(), count);
            if through == day(5, 5) {
                assert!(
                    !serde_json::to_string(&cast)
                        .unwrap()
                        .contains("Peter Hawkins")
                );
            }
            if through == day(9, 25) {
                assert!(cast.iter().any(|p| p.name == "Mrs. Harker"));
                assert!(
                    cast.iter()
                        .any(|p| p.name == "Mr. Jonathan Harker"
                            && !p.aliases.contains("Mrs. Harker"))
                );
            }
            let text = run
                .parts
                .iter()
                .take_while(|p| p.date <= through)
                .flat_map(|p| p.paragraphs.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("\n");
            for person in &cast {
                assert!(text.contains(&person.name), "{}", person.name);
                assert!(person.aliases.iter().all(|a| text.contains(a)));
                assert!(
                    person
                        .history
                        .windows(2)
                        .all(|pair| pair[0].date < pair[1].date)
                );
                for m in &person.history {
                    let p = &run.parts[m.part - 1];
                    assert!(m.date == p.date && m.date <= through);
                    assert!(p.paragraphs.iter().any(|line| line.contains(&m.quote)));
                    for name in &m.together {
                        let other = cast.iter().find(|p| p.name == *name).unwrap();
                        assert!(
                            m.quote.contains(name)
                                || other
                                    .aliases
                                    .iter()
                                    .any(|a| m.quote.to_lowercase().contains(&a.to_lowercase()))
                        );
                    }
                }
            }
        }
        assert!(profiles(&cfg, r, day(9, 26)).is_err());
        assert_eq!(load(&cfg).unwrap().revision, r);
        let opening = serde_json::to_value(profiles(&cfg, r, day(5, 3)).unwrap()).unwrap();
        let final_rev = bookmark(&cfg, r, Some(day(11, 6))).unwrap().revision;
        for (through, pairs, lucy) in [
            (day(5, 3), 0, 0),
            (day(5, 7), 1, 0),
            (day(5, 12), 3, 1),
            (day(9, 25), 22, 8),
            (day(11, 6), 37, 9),
        ] {
            let cast = profiles(&cfg, final_rev, through).unwrap();
            let mut total = 0;
            let mut neighbours = 0;
            for a in &cast {
                for (name, history) in &a.connections {
                    total += 1;
                    assert!(&a.name < name);
                    let b = cast.iter().find(|p| &p.name == name).unwrap();
                    if a.name == "Miss Lucy Westenra" || b.name == "Miss Lucy Westenra" {
                        neighbours += 1;
                    }
                    assert!(!history.is_empty());
                    assert!(history.windows(2).all(|w| w[0].date < w[1].date));
                    for c in history {
                        let part = &run.parts[c.part - 1];
                        assert!(part.date == c.date && c.date <= through);
                        assert!(part.paragraphs.iter().any(|p| p.contains(&c.quote)));
                        for person in [a, b] {
                            assert!(
                                c.quote.contains(&person.name)
                                    || person.aliases.iter().any(|alias| c
                                        .quote
                                        .to_lowercase()
                                        .contains(&alias.to_lowercase()))
                            );
                        }
                    }
                }
            }
            assert_eq!((total, neighbours), (pairs, lucy), "{through}");
        }
        assert_eq!(
            opening,
            serde_json::to_value(profiles(&cfg, final_rev, day(5, 3)).unwrap()).unwrap()
        );
    }
}
