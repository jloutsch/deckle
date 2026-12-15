// SPDX-License-Identifier: GPL-3.0-or-later
//! The books Deckle makes itself (the Daily, its long reads, the Kitchen Book) through the
//! built-in converter, page by page and whole: none may be refused. Fixtures only, no network,
//! never Kindle Previewer (`previewer` names a file that isn't there).
use std::io::Read;
use std::path::{Path, PathBuf};

use deckle_core::pipeline::{KindleConverter, RunOptions};
use deckle_digest::chrono::{DateTime, NaiveDate, Utc};

fn digest_fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../deckle-digest/tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// A photo as a feed or an article page links it.
fn jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_fn(800, 500, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut out),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    out
}

const WXII: &str = "https://www.wxii12.com/article/candor-peach-street-standoff/74194295";
const NPR: &str = "https://www.npr.org/2026/10/19/a-story";

/// The digest crate's saved responses by URL, two saved articles, a 5,000-word page and a
/// photo for every picture; anything else fails like a dead network.
fn fake(url: &str) -> Result<Vec<u8>, String> {
    let name = if url.starts_with("https://api.open-meteo.com/") {
        "weather.json"
    } else if url.starts_with("https://news.google.com/") {
        "googlenews.xml"
    } else if url.starts_with("https://hnrss.org/") {
        "hn.xml"
    } else if url.contains("d6yy-54nr") {
        "powerball.json"
    } else if url.contains("5xaw-6ayf") {
        "megamillions.json"
    } else if url.contains("onthisday") {
        "onthisday.json"
    } else if url == WXII {
        "article-wxii.html"
    } else if url == NPR {
        "article-npr.html"
    } else if url == "https://ex.com/long" {
        let para = "The council met again tonight to argue about the new library and its long \
                    overdue roof repairs. ";
        let body: String = (0..300).map(|_| format!("<p>{para}</p>")).collect();
        return Ok(format!(
            "<html><head><title>The Long One</title></head><body><article><h1>The Long \
             One</h1>{body}</article></body></html>"
        )
        .into_bytes());
    } else if ["image", "img", ".jpg", ".jpeg", ".png", "photo"]
        .iter()
        .any(|p| url.contains(p))
    {
        return Ok(jpeg());
    } else {
        return Err(format!("offline: {url}"));
    };
    Ok(digest_fixture(name))
}

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 20).unwrap()
}

fn now() -> DateTime<Utc> {
    "2026-10-20T22:00:00Z".parse().unwrap()
}

/// The starter paper with every section that fills from fixtures: saved articles (one a long
/// read), the weather, local news, Hacker News, the lottery, the horoscope, the puzzles and On
/// This Day. An interest is asked for too; its stories are the local ones here, so it prints
/// none. Nothing of this machine's own is read.
fn paper(dir: &Path, large_print: bool) -> deckle_digest::Config {
    let text = format!(
        "{}\n[[interests]]\nname = \"Library\"\n",
        deckle_digest::config::STARTER
    );
    let mut c = deckle_digest::Config::parse(&text).unwrap();
    let q = deckle_digest::reading::ReadingQueue::new(dir.join("reading.jsonl"));
    for u in [WXII, NPR, "https://ex.com/long"] {
        q.add_url(u, None, "cli", now()).unwrap();
    }
    c.reading.queue_path = Some(q.path.clone());
    c.almanac_path = Some(dir.join("almanac.json"));
    c.puzzle_path = Some(dir.join("puzzles.json"));
    c.shelf_path = Some(dir.join("no-shelf.json"));
    c.sections
        .retain(|k| *k != deckle_digest::SectionKind::Shelf);
    c.horoscope.signs = vec!["leo".into(), "virgo".into()];
    c.max_age_hours = 24 * 7;
    c.large_print = large_print;
    c
}

/// The paper's own stylesheet, and a page with `body` that uses it.
fn page(body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" \
         xml:lang=\"en\" lang=\"en\"><head><title>T</title><link rel=\"stylesheet\" \
         type=\"text/css\" href=\"style.css\"/></head><body>{body}</body></html>"
    )
    .into_bytes()
}

type Files = Vec<(String, Vec<u8>)>;

fn read_epub(path: &Path) -> Files {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            (f.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(&tag[at..at + tag[at..].find('"')?])
}

/// The book whole, then one copy per spine page holding only that page (links to the others
/// lead nowhere): `(name, files)`.
fn pages_of(name: &str, files: &Files) -> Vec<(String, Files)> {
    let container = &files
        .iter()
        .find(|(n, _)| n == "META-INF/container.xml")
        .unwrap()
        .1;
    let container = String::from_utf8_lossy(container);
    let rootfile = container.find("<rootfile").unwrap();
    let opf_name = attr(&container[rootfile..], "full-path")
        .unwrap()
        .to_owned();
    let opf = String::from_utf8(
        files
            .iter()
            .find(|(n, _)| *n == opf_name)
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    let start = opf.find("<spine").unwrap();
    let open_end = start + opf[start..].find('>').unwrap() + 1;
    let close = opf.find("</spine>").unwrap();
    let items: Vec<&str> = opf[open_end..close]
        .split("<itemref")
        .skip(1)
        .map(|s| s.split("/>").next().unwrap())
        .collect();
    let href_of = |idref: &str| {
        opf.split("<item ")
            .skip(1)
            .find(|t| attr(&format!(" {t}"), "id") == Some(idref))
            .and_then(|t| attr(&format!(" {t}"), "href").map(str::to_owned))
            .unwrap_or_else(|| idref.to_owned())
    };
    let dir = opf_name.rfind('/').map_or("", |i| &opf_name[..=i]);
    let mut out = vec![(format!("{name}, whole"), files.clone())];
    for item in items {
        if item.contains("linear=\"no\"") {
            continue;
        }
        let idref = attr(item, "idref").unwrap();
        let href = href_of(idref);
        // Every other page leaves the manifest and the book: the converter reads every page
        // the manifest lists, whatever the spine says.
        let mut gone = Vec::new();
        let mut manifest = String::new();
        for (i, part) in opf[..open_end].split("<item ").enumerate() {
            let tag = format!(" {part}");
            let page = part.contains("application/xhtml+xml");
            match attr(&tag, "href") {
                Some(h) if i > 0 && page && h != href => {
                    gone.push(format!("{dir}{h}"));
                    // What follows the tag stays (the manifest's end, after its last item).
                    manifest.push_str(&part[part.find("/>").unwrap() + 2..]);
                }
                _ => {
                    if i > 0 {
                        manifest.push_str("<item ");
                    }
                    manifest.push_str(part);
                }
            }
        }
        let one = format!("{manifest}<itemref idref=\"{idref}\"/>{}", &opf[close..]);
        let copy = files
            .iter()
            .filter(|(n, _)| !gone.contains(n))
            .map(|(n, bytes)| match *n == opf_name {
                true => (n.clone(), one.clone().into_bytes()),
                false => (n.clone(), bytes.clone()),
            })
            .collect();
        out.push((format!("{name}, {href}"), copy));
    }
    out
}

fn options(dir: &Path) -> RunOptions {
    RunOptions {
        kindle_converter: KindleConverter::Native,
        recaps: None,
        preset: None,
        cover: Default::default(),
        cde_type: deckle_kfx::convert::CdeType::Pdoc,
        cde_override: Some(deckle_kfx::convert::CdeType::Pdoc),
        amazon_match: false,
        generated_cover: Some(None),
        metadata_fill: false,
        typography: false,
        popup_notes: false,
        verified_real_asin: false,
        asin: None,
        pages: None,
        target: deckle_core::deliver::Target::Folder(dir.to_path_buf()),
        previewer: Some(dir.join("no-previewer")),
        keep_work_dir: false,
        xray: deckle_core::pipeline::XRayMode::Off,
        llm: None,
        wikipedia: false,
        word_wise: None,
        replaces: Vec::new(),
        originals: None,
    }
}

/// Every refusal of `books`' pages and wholes by the built-in converter, as `"page: error"`.
fn refusals(books: &[(String, Files)]) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let opts = options(tmp.path());
    let mut out = Vec::new();
    for (i, (name, files)) in books.iter().enumerate() {
        for (what, copy) in pages_of(name, files) {
            let epub = tmp.path().join(format!("b{i}-{}.epub", out.len()));
            deckle_digest::epub::write(&epub, &copy).unwrap();
            let r =
                match deckle_core::pipeline::prepare_with(&epub, &opts, &mut |_| {}, &mut |_| {
                    Err("offline".into())
                }) {
                    Ok(_) => continue,
                    Err(r) => r,
                };
            out.push(format!("{what}: {}", r.error.unwrap_or_default()));
        }
    }
    out
}

/// The Daily as `digest run` writes it for the built-in converter, with its long reads.
fn daily(dir: &Path, large_print: bool) -> Vec<(String, Files)> {
    let cfg = paper(dir, large_print);
    let out = dir.join(if large_print { "large" } else { "regular" });
    std::fs::create_dir_all(&out).unwrap();
    let (r, gathered) =
        deckle_digest::build_gathered(&cfg, date(), now(), &out, &fake, &Default::default())
            .unwrap();
    let kinds: Vec<&str> = r.sections.iter().map(|s| s.key.as_str()).collect();
    for k in [
        "reading",
        "weather",
        "local",
        "feeds:Hacker News",
        "lottery",
        "horoscope",
        "puzzle",
        "onthisday",
    ] {
        assert!(kinds.contains(&k), "{k} missing from {kinds:?}");
    }
    assert_eq!(r.long_reads.len(), 1, "{:?}", r.long_reads);
    let label = if large_print {
        "large-print paper"
    } else {
        "paper"
    };
    let kindle = out.join("built-in.epub");
    deckle_digest::write_edition_as(
        &gathered.for_built_in_converter(),
        &kindle,
        cfg.kindle_photos(),
    )
    .unwrap();
    let files = read_epub(&kindle);
    // Stories with photos, and the weather's pictures.
    let has = |p: &str, s: &str| {
        files
            .iter()
            .any(|(n, _)| n.starts_with(p) && n.ends_with(s))
    };
    assert!(has("OEBPS/images/s", ".jpg"), "no photo in the paper");
    assert!(
        has("OEBPS/images/wx-", ".png"),
        "no weather picture in the paper"
    );
    // The strip, a line a day with its picture.
    assert!(
        files
            .iter()
            .any(|(_, b)| String::from_utf8_lossy(b)
                .contains("<p class=\"day\"><img src=\"images/wx-")),
        "no strip in the paper"
    );
    let mut books = vec![(label.to_owned(), files)];
    for lr in &r.long_reads {
        books.push((format!("{label}'s long read"), read_epub(lr)));
    }
    books
}

/// The shelf and puzzle pages the digest crate keeps as golden files, each in a book with the
/// paper's stylesheet (a shelf page needs a Kindle to build). The weather's golden page is the
/// form Kindle Previewer and the other readers get, not the built-in converter.
fn golden_pages(paper: &Files) -> Vec<(String, Files)> {
    let keep: Files = paper
        .iter()
        .filter(|(n, _)| {
            matches!(
                n.as_str(),
                "mimetype" | "META-INF/container.xml" | "OEBPS/style.css" | "OEBPS/cover.jpg"
            ) || n.starts_with("OEBPS/images/")
        })
        .cloned()
        .collect();
    ["shelf", "puzzle"]
        .iter()
        .map(|g| {
            let body = String::from_utf8(digest_fixture(&format!("{g}/golden-page.xhtml"))).unwrap();
            let mut files = keep.clone();
            let images: String = files
                .iter()
                .filter(|(n, _)| n.starts_with("OEBPS/images/"))
                .enumerate()
                .map(|(i, (n, _))| {
                    format!(
                        "<item id=\"i{i}\" href=\"{}\" media-type=\"image/png\"/>",
                        &n["OEBPS/".len()..]
                    )
                })
                .collect();
            files.push((
                "OEBPS/content.opf".into(),
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package \
                     xmlns=\"http://www.idpf.org/2007/opf\" version=\"2.0\" \
                     unique-identifier=\"uid\"><metadata \
                     xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier \
                     id=\"uid\">g</dc:identifier><dc:title>{g}</dc:title><dc:language>en</dc:language></metadata><manifest><item \
                     id=\"css\" href=\"style.css\" media-type=\"text/css\"/><item id=\"p\" \
                     href=\"page.xhtml\" media-type=\"application/xhtml+xml\"/>{images}</manifest><spine><itemref \
                     idref=\"p\"/></spine></package>"
                )
                .into_bytes(),
            ));
            // A golden file is a whole page or only its body.
            let xhtml = match body.contains("<html") {
                true => body.into_bytes(),
                false => page(&body),
            };
            files.push(("OEBPS/page.xhtml".into(), xhtml));
            (format!("{g} golden page"), files)
        })
        .collect()
}

/// A Kitchen Book of a structured recipe with its picture and a recipe kept as its page's own
/// text with figures.
fn kitchen_book(dir: &Path) -> Vec<(String, Files)> {
    use deckle_digest::cookbook::store::{ImageKind, Store};
    use deckle_digest::cookbook::{Group, Recipe};
    let store = Store::new(dir.join("cookbook"));
    let group = |heading: Option<&str>, items: &[&str]| Group {
        heading: heading.map(str::to_owned),
        items: items.iter().map(|s| s.to_string()).collect(),
    };
    let recipe = |title: &str| Recipe {
        title: title.to_owned(),
        description: Some("A velvety soup for cold nights.".to_owned()),
        yield_: Some("4 servings".to_owned()),
        prep: Some(15),
        cook: Some(50),
        total: None,
        ingredients: vec![
            group(None, &["1 butternut squash", "2 tbsp olive oil"]),
            group(Some("For the garnish"), &["1/4 cup pumpkin seeds"]),
        ],
        steps: vec![
            group(Some("The soup"), &["Roast the squash.", "Blend it."]),
            group(Some("To serve"), &["Scatter the seeds."]),
        ],
        category: vec![],
        cuisine: Some("Thai".to_owned()),
        author: Some("A Cook".to_owned()),
        image_url: None,
        source_url: "https://kitchen.test/squash-soup".to_owned(),
        site_name: "Kitchen Test".to_owned(),
        structured: true,
        body_xhtml: None,
    };
    let picture = |id: &str| {
        let path = store.image_path(id, ImageKind::Printed);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, jpeg()).unwrap();
    };
    store
        .put(
            recipe("Roasted Squash Soup"),
            "https://kitchen.test/soup",
            Some("soups"),
            None,
            now(),
        )
        .unwrap();
    picture(&store.find("https://kitchen.test/soup").unwrap().unwrap().id);
    let mut roast = recipe("Pot Roast");
    roast.structured = false;
    roast.body_xhtml = Some(
        "<div class=\"figure lead\"><img src=\"__DECKLE_IMG_0__\" alt=\"\"/></div>\n\
         <p>Brown the roast in a heavy pot.</p>\n\
         <figure><img src=\"__DECKLE_IMG_1__\"/><figcaption>Done</figcaption></figure>"
            .to_owned(),
    );
    store
        .put(
            roast,
            "https://kitchen.test/roast",
            Some("mains"),
            None,
            now(),
        )
        .unwrap();
    picture(
        &store
            .find("https://kitchen.test/roast")
            .unwrap()
            .unwrap()
            .id,
    );
    let path: PathBuf = dir.join("kitchen.epub");
    deckle_digest::cookbook::book::build(&store, &path).unwrap();
    vec![("Kitchen Book".to_owned(), read_epub(&path))]
}

/// Item C-1 of the phase 4 review: the built-in converter refused the Daily's weather page.
/// Every page Deckle writes for a Kindle converts, and so does each book whole.
#[test]
fn the_built_in_converter_takes_every_book_deckle_makes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut books = daily(tmp.path(), false);
    books.extend(daily(tmp.path(), true));
    books.extend(golden_pages(&books[0].1));
    books.extend(kitchen_book(tmp.path()));
    let refused = refusals(&books);
    assert!(refused.is_empty(), "refused:\n{}", refused.join("\n"));
}
