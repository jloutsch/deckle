// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Datelike, NaiveDate, Part};
use regex::Regex;
use std::sync::LazyLock;

// Match only at a heading or paragraph boundary. A year in the book is
// historical context. The reader's calendar supplies the publication year.
fn detect(line: &str) -> Option<(u32, u32)> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?ix)^(?:[\p{L}.'’\s-]{1,48}[,;:—]\s*)?(?:\d{4}-(\d{2})-(\d{2})|(\d{1,2})(?:[-–]\d{1,2})?(?:st|nd|rd|th)?\s+([a-z]{3,9})|([a-z]{3,9})\.?\s+(\d{1,2})(?:st|nd|rd|th)?)(?:\s*,?\s*\d{4})?(?:$|[.,;:!—–-]|\s+[—–-]|\s+\d{1,2}(?:[:.]\d{2})?\s+[ap]\.)"
    ).unwrap()
    });
    let c = DATE.captures(line.trim_start_matches(['“', '"', '[', '(']))?;
    let (m, d) = if let (Some(m), Some(d)) = (c.get(1), c.get(2)) {
        (m.as_str().parse().ok()?, d.as_str().parse().ok()?)
    } else {
        let word = c.get(4).or_else(|| c.get(5))?.as_str().to_ascii_lowercase();
        let months = [
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ];
        let m = months.iter().position(|name| {
            **name == word || name[..3] == word || (*name == "september" && word == "sept")
        })?;
        (
            m as u32 + 1,
            c.get(3).or_else(|| c.get(6))?.as_str().parse().ok()?,
        )
    };
    NaiveDate::from_ymd_opt(2000, m, d).map(|_| (m, d))
}

pub(super) fn has_date(line: &str) -> bool {
    stamp(line, "").is_some()
}

fn document(line: &str) -> bool {
    static DOC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:letter(?:,| from | \(by hand\))|telegram(?:,| from )|log of |memorandum (?:by|left)|report from |note left by |[“”]?the .{1,35} gazette|(?:[\p{L}. ]{1,42})[’']s (?:journal|diary|memorandum)\b)").unwrap()
    });
    line.len() < 320 && DOC.is_match(line)
}

fn stamp(line: &str, caption: &str) -> Option<(u32, u32)> {
    let bare = line.trim_start_matches(['“', '"']);
    if bare.starts_with("Release date:") {
        return None;
    }
    if caption.to_ascii_lowercase().starts_with("log of ") {
        for prefix in ["On ", "Written "] {
            if let Some(rest) = bare.strip_prefix(prefix) {
                let mut tokens = rest.split_whitespace();
                return detect(&format!("{} {}", tokens.next()?, tokens.next()?));
            }
        }
    }
    if bare.to_ascii_lowercase().contains("gazette,") || bare.starts_with("CUTTING FROM ") {
        return detect(bare.split_once(',')?.1.trim_start_matches(['”', ' ', '"']));
    }
    detect(bare.strip_prefix("Later: the Morning of ").unwrap_or(bare))
}

fn caption(line: &str) -> &str {
    static CHAPTER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^chapter\s+[ivxlcdm0-9]+\s+").unwrap());
    let s = CHAPTER.find(line).map_or(line, |m| &line[m.end()..]);
    s.split("—continued")
        .next()
        .unwrap_or(s)
        .trim_end_matches('.')
}

pub(super) fn entries(
    lines: Vec<(bool, String)>,
    initial: String,
    parts: &mut Vec<Part>,
    start: NaiveDate,
) -> Result<(), String> {
    let mut heading = initial;
    let mut pending = Vec::<String>::new();
    let mut marker = None;
    let mut fresh = true;
    for (is_heading, line) in lines {
        if is_heading || document(&line) {
            if !pending.is_empty()
                && let Some(last) = parts.last_mut()
            {
                last.paragraphs.append(&mut pending);
            }
            heading = caption(&line).to_owned();
            marker = stamp(&heading, &heading);
            fresh = true;
            if !is_heading {
                pending.push(line);
            }
            continue;
        }
        let found = stamp(&line, &heading);
        // Short editorial notes between the document caption and dateline
        // travel with the document, even after chronological sorting.
        if fresh
            && marker.is_none()
            && found.is_none()
            && (line.starts_with('(') || (heading.starts_with("LOG OF ") && line.contains(" to ")))
            && line.len() < 220
        {
            pending.push(line);
            continue;
        }
        if fresh || found.is_some() {
            if parts.len() >= 1500 {
                return Err("Choose a shorter diary.".into());
            }
            if heading.starts_with("LOG OF ")
                && let Some(route) = pending.iter().find(|s| s.contains(" to "))
            {
                heading.push_str(&format!(" · {route}"));
            }
            let label = if heading.starts_with("LOG OF ")
                && (line.starts_with("On ") || line.starts_with("Written "))
            {
                line.split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_end_matches(',')
                    .to_string()
            } else if found.is_some() {
                let dateline = line
                    .split(['—', '–'])
                    .next()
                    .unwrap_or(&line)
                    .trim_start_matches(['“', '"']);
                if dateline.len() > 70 {
                    crate::print::shorten(dateline, 48)
                } else {
                    dateline.to_owned()
                }
            } else {
                crate::print::shorten(&heading, 160)
            };
            let source = if label == heading
                || heading.starts_with("CHAPTER ")
                || heading.starts_with("Chapter ")
            {
                String::new()
            } else {
                crate::print::shorten(&heading, 160)
            };
            parts.push(Part {
                date: start,
                heading: label,
                source,
                paragraphs: std::mem::take(&mut pending),
                stamp: found.or(marker.take()),
                ..Default::default()
            });
            fresh = false;
        }
        parts.last_mut().unwrap().paragraphs.push(line);
    }
    if !pending.is_empty()
        && let Some(last) = parts.last_mut()
    {
        last.paragraphs.append(&mut pending);
    }
    Ok(())
}

pub(super) fn calendar(parts: &mut [Part], start: NaiveDate) -> Result<(), String> {
    let first = parts
        .iter()
        .find_map(|p| p.stamp)
        .ok_or("No diary dates found. Try one chapter per edition.")?;
    // The season has a fixed origin. Interleaved correspondents can revisit
    // the same month without advancing the year each time.
    let year = start.year() + i32::from(first < (start.month(), start.day()));
    let mut stamp = first;
    for p in parts.iter_mut() {
        stamp = p.stamp.unwrap_or(stamp);
        let base = year + i32::from(stamp < first);
        p.date = (base..=base + 8)
            .filter_map(|y| NaiveDate::from_ymd_opt(y, stamp.0, stamp.1))
            .next()
            .ok_or("Date out of range")?;
    }
    parts.sort_by_key(|p| p.date);
    Ok(())
}

#[test]
fn dates_are_anchored_and_calendar_rolls_forward() {
    for s in [
        "3 May.—Bistritz.",
        "May 3rd, 1897",
        "Friday, 3rd May 1897.",
        "Whitby, May 3.",
        "New York, May 3.",
        "1897-05-03",
    ] {
        assert_eq!(detect(s), Some((5, 3)), "{s}");
    }
    for s in [
        "31 April.",
        "I arrived May 3.",
        "May 3 people enter?",
        "12/03/1897",
    ] {
        assert_eq!(detect(s), None);
    }
    let start = "2026-12-20".parse().unwrap();
    let mut parts = vec![];
    entries(
        ["31 Dec.—A", "31 December. B", "January 1. C", "Feb. 29. D"]
            .map(|s| (false, s.into()))
            .into(),
        "".into(),
        &mut parts,
        start,
    )
    .unwrap();
    calendar(&mut parts, start).unwrap();
    assert_eq!(
        parts.iter().map(|p| p.date.to_string()).collect::<Vec<_>>(),
        ["2026-12-31", "2026-12-31", "2027-01-01", "2028-02-29"]
    );
}
