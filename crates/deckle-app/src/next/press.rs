// SPDX-License-Identifier: GPL-3.0-or-later
//! The Press Room shares the proof gather. Only Deckle-generated PDFs are accepted.
use super::*;
use base64::Engine;
use deckle_digest::pdf::{self, Screen};
use deckle_pdf::engine::Document;
use serde::Serialize;

pub(super) struct Cached {
    id: u64,
    bytes: Vec<u8>,
}

#[derive(Serialize)]
pub struct Issue {
    snapshot: u64,
    id: u64,
    locked: bool,
    notes: Vec<String>,
    #[serde(flatten)]
    review: pdf::press::Review,
}

pub fn review(
    paper: Option<String>,
    date: String,
    snapshot: Option<u64>,
    screen: Screen,
) -> Result<Option<Issue>, String> {
    static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    static RENDER: Mutex<()> = Mutex::new(());
    let _guard = RENDER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(loaded) = load_proof(paper, date, snapshot, Mode::Press)? else {
        return Ok(None);
    };
    let g = prepare(&loaded, None, None)?;
    let cfg = &loaded.cfg;
    let photos = if cfg.remarkable.enabled && cfg.remarkable.screen == screen {
        cfg.remarkable.photos()
    } else {
        cfg.pdfs_wanted()
            .into_iter()
            .find(|(size, _)| *size == screen)
            .map_or_else(|| screen.photos(), |(_, photos)| photos)
    };
    let (bytes, review) = pdf::review(&g, screen, photos);
    let count = Document::from_bytes(&bytes)
        .map_err(|e| e.to_string())?
        .page_count();
    if count == 0 || count != review.pages.len() {
        return Err("PDF page count mismatch".into());
    }
    let id = ID.fetch_add(1, Ordering::Relaxed);
    *loaded.pdf.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(Cached { id, bytes }));
    Ok(Some(Issue {
        snapshot: loaded.id,
        id,
        locked: loaded.locked,
        notes: g.notes,
        review,
    }))
}

pub fn page(
    paper: Option<String>,
    date: String,
    snapshot: u64,
    id: u64,
    index: usize,
    large: bool,
) -> Result<Option<String>, String> {
    let Some(loaded) = load_proof(paper, date, Some(snapshot), Mode::Press)? else {
        return Ok(None);
    };
    let Some(pdf) = loaded
        .pdf
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .filter(|p| p.id == id)
    else {
        return Ok(None);
    };
    raster(&pdf.bytes, index, large).map(Some)
}

fn raster(bytes: &[u8], index: usize, large: bool) -> Result<String, String> {
    let doc = Document::from_bytes(bytes).map_err(|e| e.to_string())?;
    if index >= doc.page_count() {
        return Err("Invalid PDF page".into());
    }
    let image = doc
        .render(index, if large { 2200 } else { 420 })
        .map_err(|e| e.to_string())?;
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, if large { 92 } else { 82 })
        .encode_image(&image.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    ))
}
