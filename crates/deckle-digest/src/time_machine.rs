// SPDX-License-Identifier: GPL-3.0-or-later
//! Chronicling America. An edition is a set of verified facsimiles, never reconstructed news.
mod book;

use crate::fetch;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

const MISSING: &str = "No matching first edition or page in the archive. Try another day or paper.";
const EXPIRED: &str = "A selected page has expired. Reopen it before exporting.";
static PAGES: Mutex<VecDeque<Arc<Page>>> = Mutex::new(VecDeque::new());

#[derive(Clone, Serialize)]
pub struct Page {
    pub id: String,
    pub paper: String,
    pub title: String,
    pub date: String,
    pub page: u32,
    pub total: u32,
    pub source: String,
    pub image: String,
    pub text: String,
}

fn identity(paper: &str, date: &str, page: u32) -> Result<&'static str, String> {
    let day = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| "Invalid archive date.")?;
    if day.to_string() != date || !(1756..=1930).contains(&day.year()) || !(1..=500).contains(&page)
    {
        return Err("Choose a date from 1756 through 1930 and a valid page.".into());
    }
    match paper {
        "sn83030214" => Ok("New-York Tribune"),
        "sn83030272" => Ok("The Sun"),
        "sn83045462" => Ok("Evening Star"),
        "sn85066387" => Ok("The San Francisco Call"),
        _ => Err("Unknown newspaper.".into()),
    }
}

fn retrieve(
    paper: &str,
    date: &str,
    page: u32,
    get: impl Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Page, String> {
    let title = identity(paper, date, page)?;
    let source = format!("https://www.loc.gov/resource/{paper}/{date}/ed-1/?sp={page}");
    let json = get(&format!("{source}&fo=json"))?;
    let meta: Value =
        serde_json::from_slice(&json).map_err(|_| "The archive did not return issue metadata.")?;
    let segment = &meta["segments"][0];
    let issue = &meta["resource"];
    let total = issue["segment_count"]
        .as_u64()
        .filter(|n| (page as u64..=500).contains(n))
        .ok_or(MISSING)? as u32;
    if segment["url"] != source
        || segment["date"] != date
        || segment["number_lccn"][0] != paper
        || segment["access_restricted"] != false
    {
        return Err(MISSING.into());
    }
    // resource.image is the issue thumbnail, even for sp=2 and later.
    // Only the selected segment identifies the requested page.
    let base = segment["image_url"][0]
        .as_str()
        .and_then(|url| url.split_once("/full/"))
        .map(|(base, _)| base)
        .filter(|base| {
            base.starts_with("https://tile.loc.gov/image-services/iiif/") && base.contains(paper)
        })
        .ok_or("The archive has no usable scan for this page.")?;
    let bytes = get(&format!("{base}/full/2200,/0/default.jpg"))?;
    if !bytes.starts_with(&[0xff, 0xd8]) || deckle_core::image_cap::load(&bytes).is_err() {
        return Err("The archive returned an unreadable scan.".into());
    }
    // The text service keys each transcript by the scan's ALTO file.
    let text = issue["fulltext_file"]
        .as_str()
        .filter(|u| {
            u.starts_with("https://tile.loc.gov/text-services/word-coordinates-service?")
                && u.contains(paper)
        })
        .and_then(|url| {
            let key = url.split_once("segment=")?.1.split('&').next()?;
            if !base.ends_with(
                &key.strip_prefix("/")?
                    .strip_suffix(".xml")?
                    .replace('/', ":"),
            ) {
                return None;
            }
            let data = get(url).ok()?;
            let v: Value = serde_json::from_slice(&data).ok()?;
            Some(
                v[key]["full_text"]
                    .as_str()?
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                    .take(300_000)
                    .collect::<String>(),
            )
        })
        .unwrap_or_default();
    let mut sha = Sha256::new();
    sha.update(source.as_bytes());
    sha.update(&bytes);
    sha.update(text.as_bytes());
    Ok(Page {
        id: sha
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        title: title.into(),
        paper: paper.into(),
        date: date.into(),
        page,
        total,
        source,
        text,
        image: format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)),
    })
}

pub fn read(paper: String, date: String, page: u32) -> Result<Page, String> {
    let agent = fetch::agent_with(
        concat!(
            "Deckle/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/CasaVargas/deckle)"
        ),
        25,
        true,
    );
    let mut pages = PAGES.lock().map_err(|_| "Archive unavailable")?;
    if let Some(i) = pages
        .iter()
        .position(|p| p.paper == paper && p.date == date && p.page == page)
    {
        let hit = pages.remove(i).unwrap();
        pages.push_back(hit.clone());
        return Ok((*hit).clone());
    }
    drop(pages);
    let result = retrieve(&paper, &date, page, |url| {
        let r = agent.get(url).config().max_redirects(0).build().call();
        match r {
            Err(ureq::Error::StatusCode(404)) => Err(MISSING.into()),
            Ok(ref response) if !response.status().is_success() => Err(MISSING.into()),
            other => fetch::read(other).map_err(|e| format!("Library of Congress: {e}")),
        }
    })?;
    let mut pages = PAGES.lock().map_err(|_| "Archive unavailable")?;
    pages.retain(|p| p.id != result.id);
    pages.push_back(Arc::new(result.clone()));
    while pages.len() > 40
        || pages
            .iter()
            .map(|p| p.image.len() + p.text.len())
            .sum::<usize>()
            > 96 * 1024 * 1024
    {
        pages.pop_front();
    }
    Ok(result)
}

pub fn export(ids: Vec<String>, to: String) -> Result<(), String> {
    if ids.is_empty() || ids.len() > 20 || ids.iter().enumerate().any(|(i, k)| ids[..i].contains(k))
    {
        return Err("Select 1–20 distinct archive pages.".into());
    }
    let pages = PAGES.lock().map_err(|_| "Archive unavailable")?;
    let selected = ids
        .iter()
        .map(|id| pages.iter().find(|p| p.id == *id).cloned().ok_or(EXPIRED))
        .collect::<Result<Vec<_>, _>>()?;
    drop(pages);
    book::save(&selected, Path::new(&to))
}

#[cfg(test)]
mod tests {
    use super::*;
    const META: &[u8] = include_bytes!("../../../fixtures/time-machine/tribune-page2.json");
    const PAPER: &str = "sn83030214";
    const DATE: &str = "1912-04-16";

    fn fixture(url: &str) -> Result<Vec<u8>, String> {
        if url.starts_with("https://www.loc.gov/") {
            return Ok(META.to_vec());
        }
        if url.contains("image-services") {
            assert!(
                url.ends_with(":0304/full/2200,/0/default.jpg"),
                "page 1 is 0303"
            );
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
                .encode_image(&image::RgbImage::new(4, 6))
                .unwrap();
            return Ok(jpeg);
        }
        let key = url
            .split_once("segment=")
            .unwrap()
            .1
            .split('&')
            .next()
            .unwrap();
        Ok(
            serde_json::to_vec(
                &serde_json::json!({(key):{"full_text":"April 1915 <test> & news"}}),
            )
            .unwrap(),
        )
    }

    #[test]
    fn tribune_morning_after_uses_page_scan_and_metadata_not_ocr() {
        let p = retrieve(PAPER, DATE, 2, fixture).unwrap();
        assert_eq!(p.total, 14);
        assert_eq!(p.date, DATE);
        assert!(p.text.contains("1915"));
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("Exports/1912.epub");
        let pages = [Arc::new(p)];
        book::save(&pages, &to).unwrap();
        let mut reader = deckle_core::epub::EpubReader::open(&to).unwrap();
        let raw = reader.read_string("p0.xhtml").unwrap();
        assert!(raw.contains("&lt;test&gt; &amp; news") && raw.contains("1912-04-16/ed-1/?sp=2"));
        assert!(book::save(&pages, &to).is_err());
    }

    #[test]
    fn no_silent_fallback_to_a_different_date_paper_or_page() {
        for (paper, date, page) in [
            (PAPER, "1912-04-15", 2),
            ("sn83030272", DATE, 2),
            (PAPER, DATE, 1),
            (PAPER, DATE, 15),
        ] {
            assert!(matches!(retrieve(paper,date,page,fixture),Err(e) if e==MISSING));
        }
        for (paper, date) in [
            ("unknown", DATE),
            (PAPER, "1912-02-30"),
            (PAPER, "1931-01-01"),
            (PAPER, "1912-4-16"),
        ] {
            assert!(retrieve(paper, date, 1, |_| panic!("unexpected request")).is_err());
        }
    }

    #[test]
    fn optional_ocr_and_restricted_sources() {
        let p = retrieve(PAPER, DATE, 2, |url| {
            if url.contains("text-services") {
                Err("offline".into())
            } else {
                fixture(url)
            }
        })
        .unwrap();
        assert!(p.text.is_empty());
        let altered = String::from_utf8_lossy(META).replace("tile.loc.gov", "other.invalid");
        assert!(
            retrieve(PAPER, DATE, 2, |u| {
                assert!(u.starts_with("https://www.loc.gov/"));
                Ok(altered.as_bytes().to_vec())
            })
            .is_err()
        );
        assert!(export(vec!["unknown".into()], "unused.epub".into()).is_err());
    }
}
