// SPDX-License-Identifier: GPL-3.0-or-later
//! Build the guide forward once, from the selected text only.
use super::{Part, Run, esc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Guide {
    #[serde(default)]
    pub ai: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<usize>,
    #[serde(default)]
    pub fallback: bool,
    pub recap: String,
    pub cards: Vec<Card>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Card {
    pub(super) name: String,
    pub(super) part: usize,
    pub(super) quote: String,
}

impl Guide {
    pub fn html(&self, previous: Option<super::NaiveDate>) -> String {
        let mut out = String::new();
        if !self.recap.is_empty() {
            out.push_str(&format!(
                "<p class=\"serial-recap\"><strong>Previously{}{}</strong> · <em>{}</em></p>",
                previous
                    .map(|date| format!(" · {}", date.format("%-d %b %Y")))
                    .unwrap_or_default(),
                if self.ai {
                    " · AI-selected excerpts"
                } else {
                    ""
                },
                esc(&self.recap)
            ));
        }
        if !self.cards.is_empty() {
            out.push_str("<p class=\"serial-cast\"><strong>Characters so far</strong></p>");
            for card in &self.cards {
                out.push_str(&format!(
                    "<p class=\"serial-card\"><strong>{}</strong> · Part {}<br/><em>{}</em></p>",
                    esc(&card.name),
                    card.part,
                    esc(&card.quote)
                ));
            }
        }
        out
    }
}

// Keep titles and initials with their names. A long or incomplete sentence
// isn't a useful recap even if it contains many high-scoring words.
pub(super) fn sentences(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if !".!?。！？".contains(c) {
            continue;
        }
        let end = i + c.len_utf8();
        let tail = &text[end..];
        if tail.starts_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        let sentence = text[start..end].trim();
        let last = sentence.split_whitespace().last().unwrap_or("");
        if c == '.'
            && (matches!(
                last,
                "Dr." | "Mr." | "Mrs." | "Ms." | "Prof." | "St." | "Rev." | "Capt."
            ) || last.chars().count() == 2 && last.starts_with(char::is_alphabetic))
        {
            continue;
        }
        start = end;
        let clean = sentence.trim_start_matches(['“', '”', '"', '—', ' ', '’', '‘']);
        if (16..=210).contains(&clean.chars().count())
            && clean.starts_with(char::is_uppercase)
            && !clean.contains(".—")
            && !clean.ends_with("...")
        {
            out.push(clean);
        }
    }
    out
}

pub(super) fn recap(parts: &[Part]) -> String {
    let candidates = parts
        .iter()
        .flat_map(|p| &p.paragraphs)
        .flat_map(|s| sentences(s))
        .take(4096)
        .collect::<Vec<_>>();
    let mut counts = HashMap::new();
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphabetic())
            .filter(|s| s.len() > 4)
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    for s in &candidates {
        for w in words(s) {
            *counts.entry(w).or_insert(0usize) += 1;
        }
    }
    let mut chosen = vec![];
    for group in candidates.chunks(candidates.len().div_ceil(2).max(1)) {
        if let Some(s) = group.iter().max_by_key(|s| {
            let tokens = words(s);
            let named = s
                .split_whitespace()
                .skip(1)
                .any(|w| w.len() > 2 && w.starts_with(char::is_uppercase));
            tokens.iter().map(|w| counts[w].min(6)).sum::<usize>() * 100 / (tokens.len() + 4)
                + if named { 80 } else { 0 }
        }) {
            chosen.push(*s);
        }
    }
    chosen.dedup();
    chosen.join(" … ")
}

pub(super) fn bare(name: &str) -> &str {
    let Some((title, rest)) = name.split_once(' ') else {
        return name;
    };
    if matches!(
        title,
        "Mr."
            | "Dr."
            | "Mrs."
            | "Miss"
            | "Ms."
            | "Professor"
            | "Sir"
            | "Count"
            | "Captain"
            | "Lord"
            | "Lady"
    ) {
        rest
    } else {
        name
    }
}

pub(super) fn aliases(a: &str, b: &str) -> bool {
    let x = bare(a);
    let y = bare(b);
    if x == y {
        return a == b
            || a == x
            || b == y
            || !matches!(
                (a.split_whitespace().next(), b.split_whitespace().next()),
                (Some("Mr."), Some("Mrs." | "Miss")) | (Some("Mrs." | "Miss"), Some("Mr."))
            );
    }
    // Honorific + surname can expand to the same honorific + full name.
    let same_title = a.split_whitespace().next() == b.split_whitespace().next();
    same_title
        && a != x
        && b != y
        && (x.ends_with(&format!(" {y}")) || y.ends_with(&format!(" {x}")))
}

pub(super) fn characters(
    part: &Part,
    number: usize,
    counts: &mut std::collections::BTreeSet<String>,
) -> Vec<Card> {
    let mut pid = 0;
    let runs = part
        .paragraphs
        .iter()
        .map(|s| {
            let run = deckle_kfx::text::Run {
                pid,
                text: s.clone(),
            };
            pid += s.chars().count() as i64 + 1;
            run
        })
        .collect::<Vec<_>>();
    let text = part.paragraphs.join(" ");
    let lines = part
        .paragraphs
        .iter()
        .flat_map(|s| sentences(s))
        .collect::<Vec<_>>();
    static TITLE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\bCount \p{Lu}\p{Ll}+\b").unwrap());
    counts.extend(TITLE.find_iter(&text).map(|m| m.as_str().to_owned()));
    let mut found = vec![];
    for c in deckle_xray::extract::heuristic(&runs, "en")
        .into_iter()
        .filter(|c| c.kind == deckle_xray::asc::EntityKind::Person)
    {
        let mut name = c.label;
        if name == "Count" {
            if counts.len() == 1 {
                name = counts.first().unwrap().clone();
            } else {
                continue;
            }
        }
        let quote = lines
            .iter()
            .filter(|s| s.contains(&name))
            .min_by_key(|s| s.len())
            .map(|s| s.to_string())
            .unwrap_or(c.quote);
        if !quote.is_empty() {
            found.push(Card {
                name: crate::print::shorten(&name, 80),
                part: number,
                quote: crate::print::shorten(&quote, 200),
            });
        }
    }
    found
}

pub(super) fn rebuild(run: &mut Run) {
    let mut counts = std::collections::BTreeSet::new();
    for p in &mut run.parts {
        if run.recap && p.guide.ai {
            p.guide.cards.clear();
        } else {
            p.guide = Guide::default();
        }
    }
    let mut cards = Vec::<Card>::new();
    // Keep name evidence after its quote ages out. Two distinct expansions
    // of the same title and surname make that shorthand ambiguous.
    let mut names = HashMap::<String, Option<String>>::new();
    let mut start = 0;
    while start < run.parts.len() {
        let end = start + run.parts[start..].partition_point(|p| p.date == run.parts[start].date);
        if end == run.parts.len() {
            break;
        }
        let prior = &run.parts[start..end];
        if run.cards {
            let text = prior
                .iter()
                .flat_map(|p| &p.paragraphs)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            let mut pool = vec![];
            for (i, p) in prior.iter().enumerate() {
                pool.extend(characters(p, start + i + 1, &mut counts));
            }
            for c in &pool {
                let words: Vec<_> = c.name.split_whitespace().collect();
                if words.len() >= 3 && bare(&c.name) != c.name {
                    let short = format!("{} {}", words[0], words.last().unwrap());
                    let name = names.entry(short).or_insert_with(|| Some(c.name.clone()));
                    if name.as_ref() != Some(&c.name) {
                        *name = None;
                    }
                }
            }
            for c in &mut pool {
                if let Some(Some(full)) = names.get(&c.name) {
                    c.name.clone_from(full);
                }
            }
            pool.extend(cards);
            // Current issue text must never influence the choice or label.
            pool.retain(|c| end + 1 - c.part <= 5);
            pool.sort_by_cached_key(|c| {
                std::cmp::Reverse((c.part > start, text.matches(bare(&c.name)).count(), c.part))
            });
            cards = vec![];
            for candidate in pool {
                if let Some(old) = cards.iter_mut().find(|c| aliases(&c.name, &candidate.name)) {
                    if candidate.name.len() > old.name.len() {
                        old.name = candidate.name;
                    }
                } else if cards.len() < 3 {
                    cards.push(candidate);
                }
            }
        }
        if run.recap && !run.parts[end].guide.ai {
            run.parts[end].guide.recap = recap(prior);
        }
        run.parts[end].guide.cards.clone_from(&cards);
        start = end;
    }
}
