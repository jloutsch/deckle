// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use regex::Regex;
use std::sync::LazyLock;
static CHAPTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:chapter|book|part)\s+(?:\d+|[ivxlcdm]+|one|two|three|four|five|six|seven|eight|nine|ten)\b|(?:prologue|epilogue)$)").unwrap()
});
static OCR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"�|[a-zA-Z]+[01][a-zA-Z]+|\b(?:tbe|tlie|rnade|witli|liis)\b").unwrap()
});
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:page\s+)?[–—-]?\s*\d{1,3}\s*[–—-]?$").unwrap());

fn join(a: &str, b: &str) -> bool {
    let dialogue = (a.matches('“').count() > a.matches('”').count()
        || a.matches('"').count() % 2 == 1)
        && !b.starts_with(['“', '"', '‘']);
    a.len() < 4096
        && !a.ends_with(['.', '?', '!', '”', '"', ':', '…', '’'])
        && (dialogue || b.starts_with(char::is_lowercase))
        && (a.contains(' ') || a.ends_with('-'))
}

fn clean(lines: Lines, proof: &mut Proof, running: usize, missing: bool) -> Vec<(String, String)> {
    let mut counts = BTreeMap::new();
    for (h, line) in &lines {
        if !h
            && line.len() < 70
            && line.len() > 3
            && line.chars().any(char::is_uppercase)
            && !line.chars().any(char::is_lowercase)
            && !CHAPTER.is_match(line)
        {
            *counts.entry(line.clone()).or_insert(0) += 1;
        }
    }
    let mut pages = vec![];
    let mut name = String::from("Opening");
    let mut paras: Vec<String> = vec![];
    let mut removed = running;
    let mut joined = 0;
    let mut flags = 0;
    let mut examples = vec![];
    let mut heads = 0;
    let flush = |name: &str, paras: &mut Vec<String>, pages: &mut Vec<(String, String)>| {
        if !paras.is_empty() {
            pages.push((
                name.to_owned(),
                paras
                    .drain(..)
                    .map(|s| format!("<p>{}</p>", esc(&s)))
                    .collect(),
            ))
        }
    };
    for (h, s) in lines {
        if h || (s.len() < 120 && CHAPTER.is_match(&s)) {
            heads += 1;
            if heads > 1 && paras.is_empty() {
                name.push_str(" · ");
                name.push_str(&s);
                continue;
            }
            flush(&name, &mut paras, &mut pages);
            name = s;
            continue;
        }
        if NUMBER.is_match(&s) || counts.get(&s).is_some_and(|n| *n >= 3) {
            removed += 1;
            if proof.changes.len() < 60 {
                proof
                    .changes
                    .push((s, "Removed running head or page number".into()))
            }
            continue;
        }
        for m in OCR.find_iter(&s) {
            flags += 1;
            if examples.len() < 6 && !examples.iter().any(|e| e == m.as_str()) {
                examples.push(m.as_str().to_owned())
            }
        }
        if let Some(a) = paras.last_mut()
            && join(a, &s)
        {
            let before = format!("{a}\n{s}");
            if a.ends_with('-') {
                a.pop();
            } else {
                a.push(' ')
            }
            a.push_str(&s);
            joined += 1;
            if proof.changes.len() < 60 {
                proof.changes.push((
                    before.chars().take(600).collect(),
                    a.chars().take(600).collect(),
                ))
            }
        } else {
            paras.push(s)
        }
    }
    flush(&name, &mut paras, &mut pages);
    let after: usize = 100 - (flags * 3).min(40);
    proof.score = Some((
        after.saturating_sub((joined * 4 + removed * 2).min(55) + if missing { 15 } else { 0 }),
        after,
    ));
    proof.notes = vec![
        format!("{joined} broken paragraphs or dialogue turns joined"),
        format!("{removed} running lines or folios removed"),
        format!("{} chapter links built", pages.len()),
        format!(
            "{flags} possible OCR errors left for review{}",
            if examples.is_empty() {
                String::new()
            } else {
                format!(" · {}", examples.join(", "))
            }
        ),
    ];
    if missing {
        proof.changes.insert(
            0,
            (
                "Missing chapter navigation".into(),
                pages
                    .iter()
                    .take(6)
                    .map(|p| p.0.clone())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        )
    }
    pages
}
pub(super) fn repair(path: &Path, running: usize, out: &Path) -> Result<Proof, String> {
    let (info, lines) = prose(path)?;
    let mut proof = Proof {
        title: format!("{} · Reading copy", info.title),
        ..Default::default()
    };
    let pages = clean(lines, &mut proof, running, info.toc.is_empty());
    if pages.is_empty() {
        return Err("No prose found to repair.".into());
    }
    let (name, body) = &pages[0];
    let opening = html_escape::decode_html_entities(&body.replace("</p>", "\n").replace("<p>", ""))
        .into_owned();
    proof.opening = format!("{name}\n{opening}").chars().take(480).collect();
    for (name, body) in &pages {
        proof.words += body.split_whitespace().count();
        if proof.chapters.len() < 50 {
            proof.chapters.push((name.clone(), String::new()))
        }
    }
    let authors = info
        .creators
        .into_iter()
        .map(|a| a.name)
        .collect::<Vec<_>>()
        .join(", ");
    edition(out, &proof, &authors, &info.language, pages, vec![])?;
    Ok(proof)
}
#[test]
fn reflow_and_review() {
    let mut p = Proof::default();
    let pages = clean(
        [
            "CHAPTER I",
            "THE SEA",
            "1",
            "“Look at the",
            "l0ng horizon,” she said.",
            "THE SEA",
            "2",
            "The storm re-",
            "turned.",
            "THE SEA",
            "CHAPTER II",
            "Morning came.",
        ]
        .into_iter()
        .map(|s| (false, s.to_owned()))
        .collect(),
        &mut p,
        0,
        true,
    );
    assert_eq!(pages.len(), 2);
    assert_eq!(
        pages[0].1,
        "<p>“Look at the l0ng horizon,” she said.</p><p>The storm returned.</p>"
    );
    assert_eq!(p.score.unwrap().1, 97);
}
