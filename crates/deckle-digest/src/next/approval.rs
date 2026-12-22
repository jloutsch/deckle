// SPDX-License-Identifier: GPL-3.0-or-later
//! An approval belongs to one paper and date. Only a missing file allows a fresh gather.
use crate::{Config, Gathered};
use chrono::NaiveDate;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{fs, io::ErrorKind, path::PathBuf};

fn path(cfg: &Config, date: NaiveDate) -> PathBuf {
    super::edits::path(cfg).with_file_name(format!("edition-{date}.json.gz"))
}

pub fn exists(cfg: &Config, date: NaiveDate) -> bool {
    path(cfg, date).try_exists().unwrap_or(true)
}

pub fn unlock(cfg: &Config, date: NaiveDate) -> Result<(), String> {
    fs::remove_file(path(cfg, date)).map_err(|e| e.to_string())
}

pub fn lock(cfg: &Config, g: &Gathered) -> Result<(), String> {
    let date = g.edition.date;
    if exists(cfg, date) {
        return Err("Edition already locked".into());
    }
    let mut writer = GzEncoder::new(Vec::new(), Compression::fast());
    serde_json::to_writer(&mut writer, &(1u8, g)).map_err(|e| e.to_string())?;
    let bytes = writer.finish().map_err(|e| e.to_string())?;
    deckle_core::state_file::save(&path(cfg, date), &bytes, true).map_err(|e| e.to_string())
}

pub fn load(cfg: &Config, date: NaiveDate) -> Result<Option<Gathered>, String> {
    let file = match fs::File::open(path(cfg, date)) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let invalid = || format!("Cannot read locked edition for {date}. Unlock it to rebuild.");
    let (version, mut g): (u8, Gathered) =
        serde_json::from_reader(GzDecoder::new(std::io::BufReader::new(file)))
            .map_err(|_| invalid())?;
    if version != 1
        || g.edition.date != date
        || g.news
            .iter()
            .chain(g.reading.iter())
            .any(|&i| i >= g.edition.sections.len())
        || g.long_reads
            .iter()
            .any(|lr| lr.file_stem.is_empty() || lr.file_stem.contains(['/', '\\', ':']))
    {
        return Err(invalid());
    }
    g.edition.masthead = g
        .edition
        .design
        .font(&cfg.masthead)
        .resolve_or_fall_back(&g.edition.paper)
        .0;
    Ok(Some(g))
}

/// Keep tomorrow's answers tied to the puzzle that was actually printed.
pub(crate) fn record_puzzle(cfg: &Config, g: &Gathered, today: NaiveDate) -> Result<(), String> {
    let date = g.edition.date;
    if (date - today).num_days().abs() > 1 {
        return Ok(());
    }
    let Some(data) = g.edition.sections.iter().find_map(|s| s.puzzle.as_ref()) else {
        return Ok(());
    };
    let path = cfg.puzzle_store();
    let mut store = crate::puzzle::store::Store::load(&path)?;
    store.prune(today);
    let mut from = g.news.clone();
    from.extend(g.reading);
    let headlines =
        crate::puzzle::theme::harvest(&g.edition, &from, crate::puzzle::words::Words::embedded());
    let day = store
        .days
        .entry(date)
        .or_insert_with(|| crate::puzzle::store::Day {
            puzzle: data.today.clone(),
            headlines: Vec::new(),
            solve: None,
            search_found: None,
        });
    day.puzzle = data.today.clone();
    day.headlines = headlines;
    store.save(&path).map_err(|e| e.to_string())
}
