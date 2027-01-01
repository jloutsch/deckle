// SPDX-License-Identifier: GPL-3.0-or-later
//! Full-text extraction and Google News link decoding against saved pages (no network).

use std::path::Path;

use deckle_digest::Net;
use deckle_digest::article::{
    extract, extract_with, is_google_news, placeholder, resolve_google_news,
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

const WXII: &str = "https://www.wxii12.com/article/candor-peach-street-standoff/74194295";

#[test]
fn local_tv_story_extracts_to_clean_xhtml_with_its_lead_photo() {
    let a = extract(&fixture("article-wxii.html"), WXII).expect("extracts");
    assert!(a.words >= 150, "{} words", a.words);
    assert!(
        a.xhtml.contains("welfare check"),
        "{}",
        &a.xhtml[..300.min(a.xhtml.len())]
    );
    assert_eq!(a.byline.as_deref(), Some("Michael Pardee"));
    assert!(!a.photos.is_empty());
    assert!(a.xhtml.starts_with(&format!(
        "<div class=\"figure lead\"><img src=\"{}\"",
        placeholder(0)
    )));
    assert!(a.teaser.as_deref().unwrap().len() >= 80);
    // The whitelist: no scripts, links or attributes beyond ours.
    for banned in ["<script", "<a ", "href=", "style=", "<iframe", "<table"] {
        assert!(!a.xhtml.contains(banned), "{banned} in output");
    }
    // Well-formed once wrapped.
    roxmltree::Document::parse(&format!("<div>{}</div>", a.xhtml)).unwrap();
}

#[test]
fn wire_story_extracts_with_unique_photos() {
    let url = "https://www.npr.org/2026/10/20/g-s1-148975/nigeria-confirms-ebola-case";
    let a = extract(&fixture("article-npr.html"), url).expect("extracts");
    assert!(a.words >= 300, "{} words", a.words);
    assert!(a.xhtml.contains("Ebola"));
    let keys: std::collections::HashSet<_> = a
        .photos
        .iter()
        .map(|p| p.split('?').next().unwrap().to_owned())
        .collect();
    assert_eq!(keys.len(), a.photos.len(), "photos are deduplicated");
    roxmltree::Document::parse(&format!("<div>{}</div>", a.xhtml)).unwrap();
}

#[test]
fn a_stub_page_is_not_a_story() {
    let html = "<html><head><title>Subscribe</title></head><body><p>Subscribe to keep reading.</p></body></html>";
    assert!(extract(html, "https://example.com/a").is_none());
}

/// A story with emphasis nested 20,000 deep still prints its text (nesting-depth design, jloutsch/deckle#86):
/// past the limit the writer stops descending and writes the rest flat. The count sits inside
/// the recursion, so this runs on an 8 MiB stack: the limit, not the stack, must stop it.
#[test]
fn a_story_nested_20_000_deep_prints_its_text() {
    let a = std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(|| {
            let prose = "The council met on Tuesday to talk about the budget for next year, \
                         and every member spoke about the roads, the parks and the library. "
                .repeat(8);
            let n = 20_000;
            let html = format!(
                "<html><head><title>Deep</title></head><body><article><h1>Deep</h1>\
                 <p>{prose}</p><p>{}Words at the very bottom.{}</p></article></body></html>",
                "<em>".repeat(n),
                "</em>".repeat(n)
            );
            extract_with(&html, "https://example.com/deep", None)
        })
        .unwrap()
        .join()
        .unwrap()
        .expect("extracts");
    assert!(a.xhtml.contains("every member spoke"), "{}", a.xhtml);
    assert!(a.xhtml.contains("Words at the very bottom."));
    assert!(a.xhtml.matches("<em>").count() <= 256);
}

struct GoogleFake;

impl Net for GoogleFake {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        Err(format!("offline: {url}"))
    }
    fn get_page(&self, url: &str) -> Result<Vec<u8>, String> {
        assert!(is_google_news(url));
        Ok(fixture("googlenews-interstitial.html").into_bytes())
    }
    fn post_form(&self, url: &str, body: &str) -> Result<Vec<u8>, String> {
        assert!(url.ends_with("/batchexecute"));
        assert!(body.starts_with("f.req=") && body.contains("garturlreq"));
        Ok(fixture("googlenews-batchexecute.txt").into_bytes())
    }
}

#[test]
fn google_news_links_decode_to_the_publisher() {
    let link = "https://news.google.com/rss/articles/CBMid0FVX3lxTE5l?oc=5";
    assert_eq!(
        resolve_google_news(link, &GoogleFake).as_deref(),
        Some(WXII)
    );
    let offline = |u: &str| -> Result<Vec<u8>, String> { Err(format!("offline: {u}")) };
    assert_eq!(resolve_google_news(link, &offline), None);
}

fn long_page(words: usize) -> String {
    let para = "The council met again tonight to argue about the new library and its long overdue roof repairs. ";
    let per = para.split_whitespace().count();
    let body: String = (0..words / per).map(|_| format!("<p>{para}</p>")).collect();
    format!(
        "<html><head><title>Long</title></head><body><article><h1>Long</h1>{body}</article></body></html>"
    )
}

#[test]
fn long_read_is_not_capped() {
    let html = long_page(9000);
    let full = deckle_digest::article::extract_with(&html, "https://ex.com/long", None).unwrap();
    assert!(full.words >= 8900, "{} words", full.words);
    let capped = extract(&html, "https://ex.com/long").unwrap();
    assert!(capped.words <= 6000, "{} words", capped.words);
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8])
    }))
    .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
    .unwrap();
    out
}

#[test]
fn saved_page_photos_from_files_folder_and_data_uri() {
    use base64::Engine;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a_files")).unwrap();
    std::fs::write(dir.path().join("a_files/p.png"), png(400, 300)).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(png(500, 360));
    let words = "word ".repeat(200);
    let html = format!(
        "<html><body><article><p>{words}</p><img src=\"a_files/p.png\"><p>{words}</p><img src=\"data:image/png;base64,{data}\"></article></body></html>"
    );
    let page = dir.path().join("a.html");
    std::fs::write(&page, &html).unwrap();
    let base = url::Url::from_file_path(&page).unwrap().to_string();
    let x = deckle_digest::article::extract_with(&html, &base, None).unwrap();
    let offline = |u: &str| -> Result<Vec<u8>, String> { Err(format!("offline: {u}")) };
    let got = deckle_digest::article::fetch_photos(&x.photos, x.lead, 4, &offline);
    assert_eq!(
        got.iter().flatten().count(),
        2,
        "photos: {:?}",
        x.photos
            .iter()
            .map(|p| &p[..40.min(p.len())])
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_lazy_image_uses_its_real_source_over_a_data_placeholder() {
    let words = "word ".repeat(200);
    let html = format!(
        "<html><body><article><p>{words}</p><img src=\"data:image/svg+xml;utf8,%3Csvg/%3E\" data-src=\"https://cdn.ex.com/real.jpg\"><p>{words}</p></article></body></html>"
    );
    let x = deckle_digest::article::extract_with(&html, "https://ex.com/a", None).unwrap();
    assert!(
        x.photos.iter().any(|p| p == "https://cdn.ex.com/real.jpg"),
        "{:?}",
        x.photos
    );
    assert!(
        x.photos.iter().all(|p| !p.starts_with("data:")),
        "{:?}",
        x.photos
    );
}

/// Google's front end as it answers a burst of cold connections: the first request of each kind
/// is dropped mid-handshake.
#[derive(Default)]
struct FlakyGoogle {
    pages: std::sync::atomic::AtomicUsize,
    posts: std::sync::atomic::AtomicUsize,
}

const DROPPED: &str = "io: peer closed connection without sending TLS close_notify";

impl Net for FlakyGoogle {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        Err(format!("offline: {url}"))
    }
    fn get_page(&self, url: &str) -> Result<Vec<u8>, String> {
        if self.pages.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            return Err(DROPPED.into());
        }
        GoogleFake.get_page(url)
    }
    fn post_form(&self, url: &str, body: &str) -> Result<Vec<u8>, String> {
        if self.posts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            return Err(DROPPED.into());
        }
        GoogleFake.post_form(url, body)
    }
}

#[test]
fn google_news_links_decode_through_a_dropped_connection() {
    let link = "https://news.google.com/rss/articles/CBMid0FVX3lxTE5l?oc=5";
    let net = FlakyGoogle::default();
    assert_eq!(resolve_google_news(link, &net).as_deref(), Some(WXII));
    assert_eq!(net.pages.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(net.posts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// The decoder's reply escapes some characters of the publisher URL (`=` as `=`).
struct EscapedReply;

impl Net for EscapedReply {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        Err(format!("offline: {url}"))
    }
    fn get_page(&self, url: &str) -> Result<Vec<u8>, String> {
        GoogleFake.get_page(url)
    }
    fn post_form(&self, _: &str, _: &str) -> Result<Vec<u8>, String> {
        Ok(br#")]}'

[["wrb.fr","Fbv4je","[\"garturlres\",\"https://www.legacy.com/us/obituaries/name/brenda-sural-obituary?id\\u003d62868594\",1]",null,null,null,"generic"],["di",19]]"#.to_vec())
    }
}

#[test]
fn an_escaped_publisher_url_decodes_whole() {
    let link = "https://news.google.com/rss/articles/CBMid0FVX3lxTE5l?oc=5";
    assert_eq!(
        resolve_google_news(link, &EscapedReply).as_deref(),
        Some("https://www.legacy.com/us/obituaries/name/brenda-sural-obituary?id=62868594")
    );
}

#[test]
fn characters_xml_forbids_are_left_out() {
    // U+FFFE and U+FFFF kept the section file from being well-formed XML (#41).
    let url = "https://www.npr.org/2026/10/20/g-s1-148975/nigeria-confirms-ebola-case";
    let html = fixture("article-npr.html").replacen("Ebola", "Ebola\u{FFFE}\u{FFFF}", 3);
    let a = extract(&html, url).expect("extracts");
    assert!(!a.xhtml.contains(['\u{FFFE}', '\u{FFFF}']));
    roxmltree::Document::parse(&format!("<div>{}</div>", a.xhtml)).unwrap();
    assert_eq!(
        deckle_digest::esc("a\u{FFFE}b\u{FFFF}c\u{FFFD}"),
        "abc\u{FFFD}"
    );
}
