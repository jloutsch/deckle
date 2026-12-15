// SPDX-License-Identifier: GPL-3.0-or-later
//! Text runs of a monolithic KFX with their KFX positions, the coordinate system X-Ray and
//! Word Wise sidecars use (kfxlib's json-content: run position = pid of its element,
//! occurrence = pid + character offset).

use std::collections::HashMap;

use crate::container::{ContainerError, read_kfx};
use crate::ion::{Sym, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// KFX position of the run's first character.
    pub pid: i64,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum TextError {
    #[error(transparent)]
    Container(#[from] ContainerError),
    #[error("KFX has no position map ($265)")]
    NoPositionMap,
}

/// Position of the first occurrence of `needle` inside a run (code-point offset).
pub fn position_of(run: &Run, needle: &str) -> Option<i64> {
    let byte = run.text.find(needle)?;
    Some(run.pid + run.text[..byte].chars().count() as i64)
}

fn resolve_text(v: &Value, contents: &HashMap<String, Vec<String>>) -> Option<String> {
    match v {
        Value::String(t) => Some(t.clone()),
        Value::Struct(r) => {
            let name = r.get("name").and_then(Value::as_sym)?;
            let idx = r.get("$403").and_then(Value::as_int)? as usize;
            contents.get(&name.0)?.get(idx).cloned()
        }
        _ => None,
    }
}

/// An element's text as its strings, each with the offset in the element where it starts: one
/// string at 0 for a `$145` text; for a `$146` list of strings and inline items (pictures,
/// tate-chu-yoko), its strings, an item taking one offset.
type Pieces = Vec<(i64, String)>;

/// The strings of a `$146` list that holds text among inline items, at their offsets. `None`
/// for a list without text: an element's children.
fn inline_pieces(list: &[Value]) -> Option<Pieces> {
    if !list.iter().any(|i| i.as_str().is_some()) {
        return None;
    }
    let mut at = 0i64;
    let mut pieces = Vec::new();
    for item in list {
        match item.as_str() {
            Some(t) => {
                pieces.push((at, t.to_owned()));
                at += t.chars().count() as i64;
            }
            None => at += 1,
        }
    }
    Some(pieces)
}

fn walk(v: &Value, contents: &HashMap<String, Vec<String>>, out: &mut HashMap<i64, Pieces>) {
    match v {
        Value::Annotated { value, .. } => walk(value, contents, out),
        Value::List(items) | Value::SExp(items) => {
            items.iter().for_each(|i| walk(i, contents, out))
        }
        Value::Struct(s) => {
            if let Some(Value::Int(eid)) = s.get("$155") {
                let pieces = match s.get("$145") {
                    Some(t) => resolve_text(t, contents).map(|text| vec![(0, text)]),
                    None => s
                        .get("$146")
                        .and_then(Value::as_list)
                        .and_then(|l| inline_pieces(l)),
                };
                if let Some(p) = pieces {
                    out.entry(*eid).or_insert(p);
                }
            }
            for (_, fv) in s.iter() {
                walk(fv, contents, out);
            }
        }
        _ => {}
    }
}

/// Text runs in reading order and the end position (`erl`) of the book.
pub fn content_runs(kfx: &[u8]) -> Result<(Vec<Run>, i64), TextError> {
    let doc = read_kfx(kfx)?;
    let (runs, erl) = runs_of(&doc)?;
    Ok((runs.into_iter().map(|(_, r)| r).collect(), erl))
}

/// The first text run of each section, in reading order (`$264` lists each section's elements
/// in that order). Sections without text, like a cover, are left out.
pub fn section_first_runs(kfx: &[u8]) -> Result<Vec<Run>, TextError> {
    let doc = read_kfx(kfx)?;
    let (runs, _) = runs_of(&doc)?;
    let map = doc
        .fragments
        .get_single(&Sym::new("$264"))
        .and_then(|f| f.value.as_list())
        .ok_or(TextError::NoPositionMap)?;
    let mut firsts = Vec::new();
    for section in map {
        let eids: std::collections::HashSet<i64> = section
            .as_struct()
            .and_then(|s| s.get("$181"))
            .and_then(Value::as_list)
            .map(|l| l.iter().filter_map(Value::as_int).collect())
            .unwrap_or_default();
        if let Some((_, r)) = runs.iter().find(|(eid, _)| eids.contains(eid)) {
            firsts.push(r.clone());
        }
    }
    Ok(firsts)
}

/// Runs with the element each comes from, in position order, and `erl`.
fn runs_of(doc: &crate::container::KfxDoc) -> Result<(Vec<(i64, Run)>, i64), TextError> {
    let mut contents: HashMap<String, Vec<String>> = HashMap::new();
    for f in doc.fragments.all(&Sym::new("$145")) {
        if let (Some(fid), Some(list)) = (
            &f.fid,
            f.value
                .as_struct()
                .and_then(|s| s.get("$146"))
                .and_then(Value::as_list),
        ) {
            contents.insert(
                fid.0.clone(),
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
            );
        }
    }
    let mut texts: HashMap<i64, Pieces> = HashMap::new();
    for f in doc.fragments.all(&Sym::new("$259")) {
        walk(&f.value, &contents, &mut texts);
    }
    let pim = doc
        .fragments
        .get_single(&Sym::new("$265"))
        .ok_or(TextError::NoPositionMap)?;
    let entries = pim.value.as_list().ok_or(TextError::NoPositionMap)?;
    // (position, element, offset in the element) of each entry, and where the element's next
    // entry starts in it: a run ends there.
    let entries: Vec<(i64, i64, i64)> = entries
        .iter()
        .filter_map(Value::as_struct)
        .map(|s| {
            let int = |k| s.get(k).and_then(Value::as_int).unwrap_or(0);
            (int("$184"), int("$185"), int("$143"))
        })
        .collect();
    let mut next_at: Vec<Option<i64>> = vec![None; entries.len()];
    let mut later: HashMap<i64, i64> = HashMap::new();
    for (i, &(_, eid, at)) in entries.iter().enumerate().rev() {
        next_at[i] = later.insert(eid, at);
    }
    let mut runs = Vec::new();
    let mut erl = 0;
    for (&(pid, eid, at), next) in entries.iter().zip(next_at) {
        erl = erl.max(pid);
        if eid == 0 {
            continue;
        }
        // The text from this entry's offset to the end of its string or the element's next
        // entry; none when the offset is an inline item's.
        let Some((start, piece)) = texts.get(&eid).and_then(|p| {
            p.get(
                p.partition_point(|(start, _)| *start <= at)
                    .checked_sub(1)?,
            )
        }) else {
            continue;
        };
        let skip = (at - start) as usize;
        if skip > 0 && skip >= piece.chars().count() {
            continue;
        }
        let take = next.map_or(usize::MAX, |n| n.saturating_sub(at).max(0) as usize);
        let text: String = piece.chars().skip(skip).take(take).collect();
        erl = erl.max(pid + text.chars().count() as i64);
        runs.push((eid, Run { pid, text }));
    }
    Ok((runs, erl))
}
