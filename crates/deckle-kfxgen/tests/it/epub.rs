// SPDX-License-Identifier: GPL-3.0-only
//! The package as Calibre presents it to kfxgen (phase 2 plan Task 3): the book view against the
//! `cascade/<book>/oeb.json` dumps, Calibre 9.18's own view recorded inside a kfxgen run
//! ([`check_oeb`], run on `read_book` by `book.rs` and `corpus_cascade.rs`), and `oeb_view` on
//! hand-made packages.

use std::io::Write as _;
use std::time::Instant;

use deckle_kfx::epub_zip::EpubReader;
use deckle_kfx::fixtures;
use deckle_kfxgen::epub::{Error, Oeb, Package, TocNode, oeb_view, read_package};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::support::{BOOKS, Dump, Tally, read_json};

/// Manifest items in a dump that the port does not make yet, by book: (book, ids, the
/// DIVERGENCES.md section that says why). Each listed id must be in the dump, so the entry
/// goes when the port catches up.
const NOT_YET_MADE: &[(&str, &[&str], &str)] = &[(
    "css_quirks",
    &["page_css1", "page_css2"],
    "One page_styles.css until the CSS is read",
)];

fn open(path: &std::path::Path) -> (Package, EpubReader) {
    let mut zip = EpubReader::open(path).unwrap();
    let pkg = read_package(&mut zip).unwrap();
    (pkg, zip)
}

fn toc_json(nodes: &[TocNode]) -> Value {
    Value::Array(
        nodes
            .iter()
            .map(|n| json!({"title": n.title, "href": n.href, "children": toc_json(&n.children)}))
            .collect(),
    )
}

/// `oeb` in `book_dump.py`'s `_oeb_view` shape, without `raw`.
fn oeb_json(oeb: &Oeb) -> Value {
    let mut manifest: Vec<Value> = oeb
        .manifest
        .iter()
        .map(|i| json!({"id": i.id, "href": i.href, "media_type": i.media_type}))
        .collect();
    manifest.sort_by(|a, b| {
        (a["href"].as_str(), a["id"].as_str()).cmp(&(b["href"].as_str(), b["id"].as_str()))
    });
    let mut guide: Vec<Value> = oeb
        .guide
        .iter()
        .map(|g| json!({"type": g.kind, "href": g.href}))
        .collect();
    guide.sort_by(|a, b| {
        (a["type"].as_str(), a["href"].as_str()).cmp(&(b["type"].as_str(), b["href"].as_str()))
    });
    let m = &oeb.metadata;
    json!({
        "spine": oeb.spine.iter().map(|s| json!({"href": s.href, "linear": s.linear})).collect::<Vec<_>>(),
        "page_progression_direction": oeb.page_progression_direction,
        "manifest": manifest,
        "toc": toc_json(&oeb.toc),
        "auto_generated_toc": oeb.auto_generated_toc,
        "guide": guide,
        "metadata": {
            "title": m.title, "creator": m.creator, "description": m.description,
            "language": m.language, "publisher": m.publisher, "date": m.date, "cover": m.cover,
        },
    })
}

#[test]
fn the_dumps_are_from_calibre_9_18() {
    crate::support::check_tools(&fixtures::kfxgen("cascade")).unwrap();
    let tools = std::fs::read_to_string(fixtures::kfxgen("cascade/TOOLS")).unwrap();
    assert!(tools.contains("(calibre 9.18.0)"), "{tools}");
    let mut found: Vec<String> = std::fs::read_dir(fixtures::kfxgen("cascade"))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !crate::support::set_aside(name))
        .collect();
    found.sort();
    assert_eq!(found, BOOKS);
}

/// [`NOT_YET_MADE`] as (book, the key [`check_oeb`] records when it uses an entry).
pub(crate) fn allowed() -> Vec<(String, String)> {
    NOT_YET_MADE
        .iter()
        .flat_map(|&(book, ids, section)| {
            ids.iter()
                .map(move |id| (book.to_owned(), format!("oeb {book} {id} ({section})")))
        })
        .collect()
}

/// The book view `read_book` gives against the dump's `oeb.json` (Task 3), and the OPF's
/// bytes against `raw.sha256`.
pub(crate) fn check_oeb(got: &deckle_kfxgen::book::Book, dump: &Dump, tally: &mut Tally) {
    let divergences =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/DIVERGENCES.md")).unwrap();
    let book = dump.name.as_str();
    let want_all = read_json(&dump.dir.join("oeb.json"));
    let (pkg, oeb) = (&got.package, &got.oeb);

    // `raw`: the EPUB's own OPF, its sha256 null where Calibre wrote over it.
    if want_all["raw"]["opfname"] != json!(pkg.opf_path) {
        tally.failures.push(format!(
            "{book}: opf path {} against {}",
            pkg.opf_path, want_all["raw"]["opfname"]
        ));
    }
    if let Some(want) = want_all["raw"]["sha256"].as_str() {
        let sha: String = Sha256::digest(pkg.opf_text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if sha != want {
            tally
                .failures
                .push(format!("{book}: opf_text is not the OPF's bytes"));
        }
    }

    let mut want = want_all.clone();
    want.as_object_mut().unwrap().remove("raw");
    let mut got = oeb_json(oeb);
    for &(b, ids, section) in NOT_YET_MADE {
        assert!(
            divergences.contains(&format!("\n## {section}\n")),
            "DIVERGENCES.md has no section {section:?}"
        );
        if b != book {
            continue;
        }
        let items = want["manifest"].as_array_mut().unwrap();
        for id in ids {
            let before = items.len();
            items.retain(|i| i["id"] != json!(id));
            if items.len() + 1 == before {
                tally
                    .allowed_used
                    .insert(format!("oeb {book} {id} ({section})"));
            } else {
                tally
                    .failures
                    .push(format!("{book}: allow-listed {id} is not in the dump"));
            }
        }
    }
    // A year-only dc:date takes the month of the run in Calibre, January in the port
    // (DIVERGENCES.md, "The month of a year-only date").
    if pkg
        .metadata
        .date
        .first()
        .is_some_and(|d| d.trim().len() == 4)
    {
        for v in [&mut want, &mut got] {
            for d in v["metadata"]["date"].as_array_mut().unwrap() {
                let s = d.as_str().unwrap();
                *d = json!(format!("{}MM{}", &s[..5], &s[7..]));
            }
        }
    }
    if got != want {
        tally.failures.push(format!(
            "{book}: book view\n want {}\n  got {}",
            serde_json::to_string(&want).unwrap(),
            serde_json::to_string(&got).unwrap()
        ));
    }
}

/// An EPUB of `opf` (at `content.opf`) and `files`, written to a temp file.
fn epub_with(opf: &str, files: &[(&str, &str)]) -> tempfile::NamedTempFile {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    epub_of_bytes(opf, &files)
}

/// [`epub_with`], of files given as bytes.
fn epub_of_bytes(opf: &str, files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        (
            "META-INF/container.xml",
            CONTAINER.as_bytes(),
            CONTAINER.len() as u64,
        ),
        ("content.opf", opf.as_bytes(), opf.len() as u64),
    ];
    for (name, data) in files {
        entries.push((name, data, data.len() as u64));
    }
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&fixtures::stored_zip(&entries)).unwrap();
    f
}

const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>Hi.</p></body></html>"#;

fn opf2(manifest: &str, spine: &str, extra_meta: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier>
<dc:title>T</dc:title><dc:language>en</dc:language>{extra_meta}</metadata>
<manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    )
}

/// A spine listing one file many times does not copy its href for each listing: 5,000
/// itemrefs of a stylesheet named by 20,000 characters are read, and the stylesheet left out of
/// the spine once, in well under the 100 MB a copy each would take (Calibre keeps each spine
/// item once).
#[test]
fn a_file_listed_many_times_in_the_spine_is_not_copied_each_time() {
    let name = format!("{}.css", "s".repeat(20_000));
    let manifest = format!(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="s" href="{name}" media-type="text/css"/>"#
    );
    let spine = format!(
        r#"<itemref idref="c"/>{}"#,
        r#"<itemref idref="s"/>"#.repeat(5_000)
    );
    let f = epub_with(
        &opf2(&manifest, &spine, ""),
        &[("c.xhtml", CHAPTER), (&name, "p {}")],
    );
    let (oeb, bytes) = crate::support::allocated_by(|| {
        let (pkg, mut zip) = open(f.path());
        oeb_view(&pkg, &mut zip).unwrap()
    });
    assert_eq!(oeb.spine.len(), 1);
    assert_eq!(oeb.spine_left_out, [name]);
    assert!(bytes < 20_000_000, "{bytes} bytes");
}

#[test]
fn no_contents_file_gives_generated_flag() {
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&fixtures::stored_epub(&[])).unwrap();
    let (pkg, mut zip) = open(f.path());
    assert_eq!(pkg.nav_text, None);
    assert_eq!(pkg.ncx_text, None);
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert!(oeb.auto_generated_toc);
    assert!(oeb.toc.is_empty());
    assert_eq!(oeb.spine.len(), 1);
    assert_eq!(oeb.spine[0].href, "c.xhtml");
}

#[test]
fn spine_item_missing_from_manifest_is_skipped() {
    let opf = opf2(
        r#"<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
<item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="a"/><itemref idref="ghost"/><itemref idref="b"/>"#,
        "",
    );
    let f = epub_with(&opf, &[("a.xhtml", CHAPTER), ("b.xhtml", CHAPTER)]);
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    let spine: Vec<(&str, bool)> = oeb
        .spine
        .iter()
        .map(|s| (s.href.as_str(), s.linear))
        .collect();
    assert_eq!(spine, [("a.xhtml", true), ("b.xhtml", true)]);
}

#[test]
fn missing_cover_is_not_an_error() {
    // The cover image is named in the metadata and the manifest but not in the archive.
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>
<item id="cover-img" href="cover.jpg" media-type="image/jpeg"/>"#,
        r#"<itemref idref="c"/>"#,
        r#"<meta name="cover" content="cover-img"/>"#,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
    let (pkg, mut zip) = open(f.path());
    assert_eq!(pkg.metadata.cover, ["cover-img"]);
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert!(oeb.metadata.cover.is_empty());
    assert!(oeb.guide.is_empty());
    assert!(oeb.manifest.iter().all(|i| i.id != "cover-img"));
    assert_eq!(oeb.spine.len(), 1);
}

/// An EPUB 3 package of `manifest`, `spine` and `meta`, with the nav `nav.xhtml` listed.
fn opf3(manifest: &str, spine: &str, meta: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier>
<dc:language>en</dc:language>{meta}</metadata>
<manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
{manifest}</manifest><spine>{spine}</spine></package>"#
    )
}

fn nav_doc(body: &str) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>N</title></head><body>{body}</body></html>"#
    )
}

#[test]
fn nested_landmark_navs_give_each_link_once() {
    // `epub_input.py` `landmarks_to_guide` walks every landmarks nav, so a link inside 200
    // nested navs is met 200 times; `seen` drops the repeats. 10,000 links of custom types
    // give 10,000 guide entries (`guide.py` `Clean` keeps `other.calibre-epub-type-…`).
    let links: String = (0..10_000)
        .map(|i| format!(r##"<a epub:type="t{i}" href="c.xhtml#a{i}">L{i}</a>"##))
        .collect();
    let nav = nav_doc(&format!(
        "{}{links}{}",
        r#"<nav epub:type="landmarks">"#.repeat(200),
        "</nav>".repeat(200)
    ));
    let opf = opf3(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "<dc:title>T</dc:title>",
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("nav.xhtml", &nav)]);
    // roxmltree parses recursively: in a debug build 200 nested elements need more than a
    // test thread's 2 MB of stack (it overflows between 128 and 160 levels; a release build
    // parses 256 levels in 2 MB).
    let path = f.path().to_owned();
    let (oeb, took) = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let start = Instant::now();
            let (pkg, mut zip) = open(&path);
            let oeb = oeb_view(&pkg, &mut zip).unwrap();
            (oeb, start.elapsed())
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(oeb.guide.len(), 10_000);
    let mut kinds: Vec<&str> = oeb.guide.iter().map(|g| g.kind.as_str()).collect();
    kinds.dedup();
    assert_eq!(kinds.len(), 10_000);
    assert!(
        oeb.guide
            .iter()
            .all(|g| g.href == format!("c.xhtml#a{}", &g.kind["other.calibre-epub-type-t".len()..]))
    );
    // With the nested navs walked again and `seen` a list, it took 118 s in a debug build.
    assert!(took < crate::support::COST_LIMIT, "took {took:?}");
}

#[test]
fn a_large_package_reads_in_linear_time() {
    // 20,000 manifest items (8,000 of them sharing the id `dup`), 20,000 itemrefs, 20,000
    // guide references (half in the wrong case) and 20,000 creators with refines.
    const N: usize = 20_000;
    let id = |i: usize| {
        if i < 8_000 {
            "dup".to_owned()
        } else {
            format!("i{i}")
        }
    };
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut guide = String::new();
    let mut meta = String::from("<dc:title>T</dc:title>");
    let doc = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body/></html>"#;
    let names: Vec<String> = (0..N).map(|i| format!("f{i}.xhtml")).collect();
    for i in 0..N {
        manifest.push_str(&format!(
            r#"<item id="{}" href="f{i}.xhtml" media-type="application/xhtml+xml"/>"#,
            id(i)
        ));
        spine.push_str(&format!(r#"<itemref idref="{}"/>"#, id(i)));
        let href = if i % 2 == 0 {
            format!("f{i}.xhtml")
        } else {
            format!("F{i}.XHTML")
        };
        guide.push_str(&format!(r#"<reference type="t{i}" href="{href}"/>"#));
        meta.push_str(&format!(
            r##"<dc:creator id="a{i}">Writer {i}</dc:creator><meta refines="#a{i}" property="role" scheme="marc:relators">aut</meta>"##
        ));
    }
    let opf = opf3(&manifest, &spine, &meta)
        .replace("</spine>", &format!("</spine><guide>{guide}</guide>"));
    let mut files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), doc)).collect();
    let nav = nav_doc("");
    files.push(("nav.xhtml", &nav));
    let f = epub_with(&opf, &files);
    let start = Instant::now();
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    let took = start.elapsed();
    // Each spine idref once: `dup` names the first of its items.
    assert_eq!(oeb.spine.len(), 1 + (N - 8_000));
    assert_eq!(oeb.metadata.creator.len(), N);
    // About 1.9 s in a debug build, and linear in N; it took 208 s before the package was
    // read through indexes.
    assert!(took < crate::support::COST_LIMIT, "took {took:?}");
}

#[test]
fn opf3_refines_give_roles_and_titles() {
    // `opf3.py`: `find_main_title` takes the title refined as `main`, `find_subtitle` the one
    // whose title-type holds `subtitle`, and `read_title` joins them with ": ". `read_authors`
    // keeps creators whose refined role is `aut` (no scheme, or `marc:relators`), so the
    // illustrator goes; `uniq` drops a repeat only when its name, file-as and display-seq
    // all match, so the second "B. Writer", with another file-as, stays; `display-seq` orders
    // them.
    let meta = r##"<dc:title id="t1">Sub</dc:title><dc:title id="t2">Main</dc:title>
<meta refines="#t1" property="title-type">subtitle</meta>
<meta refines="#t2" property="title-type">main</meta>
<dc:creator id="c1">A. Writer</dc:creator>
<meta refines="#c1" property="role" scheme="marc:relators">aut</meta>
<meta refines="#c1" property="display-seq">2</meta>
<dc:creator id="c2">I. Lustrator</dc:creator>
<meta refines="#c2" property="role" scheme="marc:relators">ill</meta>
<dc:creator id="c3">B. Writer</dc:creator>
<meta refines="#c3" property="role">aut</meta>
<meta refines="#c3" property="file-as">Writer, B.</meta>
<meta refines="#c3" property="display-seq">1</meta>
<dc:creator id="c4">B. Writer</dc:creator>
<meta refines="#c4" property="role">aut</meta>
<meta refines="#c4" property="file-as">Writer, Bee</meta>
<meta refines="#c4" property="display-seq">1</meta>
<dc:creator id="c5">A. Writer</dc:creator>
<meta refines="#c5" property="role" scheme="marc:relators">aut</meta>
<meta refines="#c5" property="display-seq">2</meta>"##;
    let opf = opf3(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        meta,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("nav.xhtml", &nav_doc(""))]);
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert_eq!(oeb.metadata.title, ["Main: Sub"]);
    assert_eq!(
        oeb.metadata.creator,
        ["B. Writer", "B. Writer", "A. Writer"]
    );
}

#[test]
fn nav_landmarks_become_the_guide() {
    // `epub_input.py` `landmarks_to_guide`: each landmark's first epub:type through
    // `guide_type_for_epubtype` (bodymatter → text, titlepage → title-page, others under
    // `other.calibre-epub-type-`), the first of each type, none for `cover` (left to
    // `rationalize_cover3`) or a missing file. They replace the OPF's references of the same
    // type; `guide.py` `Clean` then drops the OPF's unknown `other.x`.
    let opf = opf3(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>
<item id="d" href="d.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/><itemref idref="d"/>"#,
        "<dc:title>T</dc:title>",
    )
    .replace(
        "</spine>",
        r#"</spine><guide><reference type="text" href="d.xhtml"/><reference type="other.x" href="d.xhtml"/></guide>"#,
    );
    let nav = nav_doc(
        r##"<nav epub:type="landmarks"><ol>
<li><a epub:type="bodymatter chapter" href="c.xhtml#start">Start</a></li>
<li><a epub:type="bodymatter" href="d.xhtml">Again</a></li>
<li><a epub:type="titlepage" href="d.xhtml">Title</a></li>
<li><a epub:type="cover" href="c.xhtml">Cover</a></li>
<li><a epub:type="loi" href="missing.xhtml">Pictures</a></li>
<li><a epub:type="appendix" href="d.xhtml#app">Appendix</a></li>
</ol></nav>"##,
    );
    let f = epub_with(
        &opf,
        &[
            ("c.xhtml", CHAPTER),
            ("d.xhtml", CHAPTER),
            ("nav.xhtml", &nav),
        ],
    );
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    let guide: Vec<(&str, &str)> = oeb
        .guide
        .iter()
        .map(|g| (g.kind.as_str(), g.href.as_str()))
        .collect();
    assert_eq!(
        guide,
        [
            ("other.calibre-epub-type-appendix", "d.xhtml#app"),
            ("text", "c.xhtml#start"),
            ("title-page", "d.xhtml"),
        ]
    );
}

#[test]
fn an_html_contents_page_gives_the_contents() {
    // `reader.py` `_toc_from_html`, with no NCX: the links under the guide's `toc` fragment,
    // or under its nearest ancestor that has links, one entry per target in the order first
    // met, the texts of links to the same target joined by a space. A link outside the
    // manifest is left out.
    let contents = r##"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>C</title></head><body>
<p><a href="a.xhtml">Not in the list</a></p>
<div><h1 id="list">Contents</h1>
<p><a href="a.xhtml">One</a></p><p><a href="b.xhtml#x">Two</a></p>
<p><a href="a.xhtml">  First  chapter </a></p><p><a href="gone.xhtml">Gone</a></p></div>
</body></html>"##;
    let opf = opf2(
        r#"<item id="toc" href="toc.xhtml" media-type="application/xhtml+xml"/>
<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
<item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="toc"/><itemref idref="a"/><itemref idref="b"/>"#,
        "",
    )
    .replace(
        "</spine>",
        r##"</spine><guide><reference type="toc" href="toc.xhtml#list"/></guide>"##,
    );
    let f = epub_with(
        &opf,
        &[
            ("toc.xhtml", contents),
            ("a.xhtml", CHAPTER),
            ("b.xhtml", CHAPTER),
        ],
    );
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert!(!oeb.auto_generated_toc);
    let toc: Vec<(&str, &str)> = oeb
        .toc
        .iter()
        .map(|n| (n.title.as_str(), n.href.as_str()))
        .collect();
    assert_eq!(
        toc,
        [("One First chapter", "a.xhtml"), ("Two", "b.xhtml#x")]
    );
}

#[test]
fn a_chapter_that_is_not_well_formed_still_has_its_links() {
    // 300 unclosed `<br>`s: `parse_xml` refuses the chapter (300 levels once the end tags are
    // recovered), and it is read as HTML, as Calibre reads it, so its link to `c.xhtml` adds
    // that file to the spine.
    let chapter = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>{}<a href="c.xhtml">c</a></p></body></html>"#,
        "line<br>".repeat(300)
    );
    let opf = opf2(
        r#"<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
<item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="a"/><itemref idref="b"/>"#,
        "",
    );
    let f = epub_with(
        &opf,
        &[
            ("a.xhtml", &chapter),
            ("b.xhtml", CHAPTER),
            ("c.xhtml", CHAPTER),
        ],
    );
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    let spine: Vec<(&str, bool)> = oeb
        .spine
        .iter()
        .map(|s| (s.href.as_str(), s.linear))
        .collect();
    assert_eq!(
        spine,
        [("a.xhtml", true), ("b.xhtml", true), ("c.xhtml", false)]
    );
}

#[test]
fn opf_nested_past_256_levels_is_refused() {
    let deep = format!("{}{}", "<x>".repeat(300), "</x>".repeat(300));
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        &deep,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
    let mut zip = EpubReader::open(f.path()).unwrap();
    match read_package(&mut zip) {
        Err(Error::Xml { file, .. }) => assert_eq!(file, "content.opf"),
        other => panic!("expected Error::Xml, got {:?}", other.map(|p| p.opf_path)),
    }
}

/// An OPF larger than `MAX_CONTENT_FILE_BYTES` is refused before it is parsed: this one, a
/// description 1 MiB past the limit after elements nested 300 deep, would be refused by the parser
/// (`opf_nested_past_256_levels_is_refused`).
#[test]
fn an_opf_past_the_file_limit_is_refused_before_it_is_parsed() {
    let meta = format!(
        "{}{}<dc:description>{}</dc:description>",
        "<x>".repeat(300),
        "</x>".repeat(300),
        "d".repeat(usize::try_from(deckle_limits::MAX_CONTENT_FILE_BYTES).unwrap() + (1 << 20))
    );
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        &meta,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
    let mut zip = EpubReader::open(f.path()).unwrap();
    match read_package(&mut zip) {
        Err(Error::TooLarge(what)) => {
            assert_eq!(
                what,
                format!(
                    "content.opf: this file is larger than {} MiB",
                    deckle_limits::MAX_CONTENT_FILE_BYTES >> 20
                )
            )
        }
        other => panic!(
            "expected Error::TooLarge, got {:?}",
            other.map(|p| p.opf_path)
        ),
    }
}

/// `f()` on a thread with room to parse 200 nested elements in a debug build (see
/// `nested_landmark_navs_give_each_link_once`), and the bytes it allocated.
fn deep<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> (T, u64) {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || crate::support::allocated_by(f))
        .unwrap()
        .join()
        .unwrap()
}

/// Metadata elements nested 200 deep in others of their kind, round 100 KB of text: each
/// would copy the text below it (Calibre's would), 20 MB for 100 KB of OPF. Copies that add
/// up to more than the OPF's bytes are refused, before they are made: the read allocates under
/// 10 times the OPF's size. A title, an EPUB 2 creator, language and date not in the Dublin
/// Core namespace (read only by `opf2_metadata`), each nested, and a plain `<title>` of
/// no-break spaces, which trims to nothing, so every title inside it is read in turn.
#[test]
fn nested_metadata_copies_its_text_at_most_the_opf_size() {
    let text = "t".repeat(100_000);
    // A title of only no-break spaces trims to nothing, so the next one in is read too.
    let spaces = "\u{a0}".repeat(50_000);
    for (tag, text) in [
        ("dc:title", &text),
        ("creator", &text),
        ("language", &text),
        ("date", &text),
        ("title", &spaces),
    ] {
        let nested = format!(
            "{}{text}{}",
            format!("<{tag}>").repeat(200),
            format!("</{tag}>").repeat(200)
        );
        let opf = opf2(
            r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<itemref idref="c"/>"#,
            &nested,
        );
        let len = opf.len();
        let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
        let path = f.path().to_owned();
        let (got, bytes) = deep(move || {
            let mut zip = EpubReader::open(&path).unwrap();
            read_package(&mut zip).map(|p| p.opf_path)
        });
        match got {
            Err(Error::TooLarge(what)) => assert_eq!(
                what,
                format!("content.opf: repeated text adds up to more than the file's {len} bytes"),
                "{tag}"
            ),
            other => panic!("{tag}: expected Error::TooLarge, got {other:?}"),
        }
        assert!(bytes < 10 * len as u64, "{tag}: {bytes} bytes for {len}");
    }
}

/// Landmark links nested 200 deep round 100 KB of text, each of a type of its own: each would
/// copy the text below it into its title. Titles that add up to more than the nav's bytes are
/// refused, before they are copied.
#[test]
fn nested_landmarks_copy_their_text_at_most_the_nav_size() {
    let links: String = (0..200)
        .map(|i| format!(r#"<a epub:type="t{i}" href="c.xhtml">"#))
        .collect();
    let nav = nav_doc(&format!(
        r#"<nav epub:type="landmarks">{links}{}{}</nav>"#,
        "t".repeat(100_000),
        "</a>".repeat(200)
    ));
    let len = nav.len();
    let opf = opf3(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "<dc:title>T</dc:title>",
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("nav.xhtml", &nav)]);
    let path = f.path().to_owned();
    let (got, bytes) = deep(move || {
        let (pkg, mut zip) = open(&path);
        oeb_view(&pkg, &mut zip).map(|o| o.guide.len())
    });
    match got {
        Err(Error::TooLarge(what)) => assert_eq!(
            what,
            format!("nav.xhtml: repeated text adds up to more than the file's {len} bytes")
        ),
        other => panic!("expected Error::TooLarge, got {other:?}"),
    }
    assert!(bytes < 10 * len as u64, "{bytes} bytes for {len}");
}

/// [`deep`], measuring the most bytes held at once: reading a document as HTML allocates
/// many times its size in passes over it, each freed before the next.
fn deep_peak<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> (T, u64) {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || crate::support::peak_by(f))
        .unwrap()
        .join()
        .unwrap()
}

/// `<style>` elements nested 200 deep round 1 MB of CSS: each would copy the CSS below it, and
/// the copies are kept (200 MB). Copies past the document's bytes are refused, before they are made.
#[test]
fn nested_styles_copy_their_text_at_most_the_document_size() {
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{}{}{}</head><body><p>Hi.</p></body></html>"#,
        "<style>".repeat(200),
        "p { color: red }\n".repeat(1_000_000 / 17),
        "</style>".repeat(200)
    );
    let len = page.len();
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    );
    let f = epub_with(&opf, &[("c.xhtml", &page)]);
    let path = f.path().to_owned();
    let (got, bytes) = deep_peak(move || {
        let (pkg, mut zip) = open(&path);
        oeb_view(&pkg, &mut zip).map(|o| o.spine.len())
    });
    match got {
        Err(Error::TooLarge(what)) => assert_eq!(
            what,
            format!("c.xhtml: nested elements repeat more than the file's {len} bytes of text")
        ),
        other => panic!("expected Error::TooLarge, got {other:?}"),
    }
    assert!(
        bytes < 10 * len as u64,
        "{bytes} bytes at the peak for {len}"
    );
}

/// Links nested 200 deep round 1 MB of text in the guide's `toc` document of a book with no
/// NCX: each would copy the text below it into its title, and the titles are kept. Titles past
/// the document's bytes are refused, before they are copied.
#[test]
fn nested_contents_page_links_copy_their_text_at_most_the_document_size() {
    let toc = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{}{}{}</body></html>"#,
        r#"<a href="c.xhtml">"#.repeat(200),
        "t".repeat(1_000_000),
        "</a>".repeat(200)
    );
    let len = toc.len();
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="t" href="toc.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    )
    .replace(
        "</package>",
        r#"<guide><reference type="toc" title="Contents" href="toc.xhtml"/></guide></package>"#,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("toc.xhtml", &toc)]);
    let path = f.path().to_owned();
    let (got, bytes) = deep_peak(move || {
        let (pkg, mut zip) = open(&path);
        oeb_view(&pkg, &mut zip).map(|o| o.toc.len())
    });
    match got {
        Err(Error::TooLarge(what)) => assert_eq!(
            what,
            format!("toc.xhtml: nested elements repeat more than the file's {len} bytes of text")
        ),
        other => panic!("expected Error::TooLarge, got {other:?}"),
    }
    assert!(
        bytes < 10 * len as u64,
        "{bytes} bytes at the peak for {len}"
    );
}

/// A book of `c.xhtml` whose guide names `toc.xhtml`, given as bytes, as its contents page.
fn book_with_contents_page(toc: &[u8]) -> tempfile::NamedTempFile {
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="t" href="toc.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    )
    .replace(
        "</package>",
        r#"<guide><reference type="toc" title="Contents" href="toc.xhtml"/></guide></package>"#,
    );
    epub_of_bytes(&opf, &[("c.xhtml", CHAPTER.as_bytes()), ("toc.xhtml", toc)])
}

/// Honest contents pages in an encoding whose text grows when decoded (GBK's two bytes a
/// character become UTF-8's three, Latin-1's accented one byte two), with nothing nested:
/// their titles come to more than the page's own bytes, and they are read.
#[test]
fn contents_pages_whose_text_grows_when_decoded_are_read() {
    let gbk = |links: &str| {
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><meta charset="gbk"/><title>T</title></head><body>{links}</body></html>"#
        );
        encoding_rs::GBK.encode(&page).0.into_owned()
    };
    let title = "第一章天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳云腾致雨露";
    assert_eq!(title.chars().count(), 40);
    let bare: String = (0..500)
        .map(|n| format!(r#"<a href="c.xhtml#c{n}">{title}</a>"#))
        .collect();
    let listed: String = (0..500)
        .map(|n| format!(r#"<li><a href="c.xhtml#c{n}">{title}</a></li>"#))
        .collect();
    let accented = "Été à côté: déité éphémère, réitérée à l'été, révélée; mémoire déçue, \
                    rêverie égarée, épiée et élevée";
    let latin1: String = (0..500)
        .map(|n| format!(r#"<a href="c.xhtml#c{n}">{accented}</a>"#))
        .collect();
    let latin1 = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><meta charset="iso-8859-1"/><title>T</title></head><body>{latin1}</body></html>"#
    );
    let latin1: Vec<u8> = latin1.chars().map(|c| u8::try_from(c).unwrap()).collect();
    let pages = [
        ("GBK", gbk(&bare), title.len()),
        ("GBK list", gbk(&format!("<ul>{listed}</ul>")), title.len()),
        ("Latin-1", latin1, accented.len()),
    ];
    for (name, page, title_len) in pages {
        // The titles alone, decoded, come to more than the page's bytes.
        assert!(500 * title_len > page.len(), "{name}");
        let f = book_with_contents_page(&page);
        let (pkg, mut zip) = open(f.path());
        match oeb_view(&pkg, &mut zip) {
            Ok(oeb) => assert_eq!(oeb.toc.len(), 500, "{name}"),
            Err(e) => panic!("{name}: {e}"),
        }
    }
}

/// The same through the XML reader: a spine item of type `application/xml` whose root is
/// `<html>` (read as XML, then put in the spine as XHTML) with a DTD entity named many times in
/// one `<style>`. Only an entity can make an XML file's text grow there: one not in UTF-8 is
/// read as missing.
#[test]
fn entity_text_in_a_style_of_an_xml_spine_item_is_read() {
    let page = format!(
        r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY e "{}">]><html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title><style>/* {} */</style></head><body><p>Hi.</p></body></html>"#,
        "x".repeat(1_020),
        "&e;".repeat(20)
    );
    let opf = opf2(
        r#"<item id="c" href="c.xml" media-type="application/xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    );
    let f = epub_with(&opf, &[("c.xml", &page)]);
    let (pkg, mut zip) = open(f.path());
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert_eq!(oeb.spine.len(), 1);
    assert!(oeb.spine_left_out.is_empty(), "{:?}", oeb.spine_left_out);
}

/// A DTD entity named many times in one `<style>`, or in one contents link, copies its text
/// once: nothing is nested, and the document is read.
#[test]
fn entity_text_in_a_style_or_a_contents_link_is_read() {
    let doctype = format!(r#"<!DOCTYPE html [<!ENTITY e "{}">]>"#, "x".repeat(1_020));
    let page = |head: &str, body: &str| {
        format!(
            r#"<?xml version="1.0"?>{doctype}<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title>{head}</head><body>{body}</body></html>"#
        )
    };
    let named = "&e;".repeat(20);
    let styled = page(&format!("<style>/* {named} */</style>"), "<p>Hi.</p>");
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    );
    let f = epub_with(&opf, &[("c.xhtml", &styled)]);
    let (pkg, mut zip) = open(f.path());
    assert_eq!(oeb_view(&pkg, &mut zip).map(|o| o.spine.len()).unwrap(), 1);

    let linked = page("", &format!(r#"<a href="c.xhtml">{named}</a>"#));
    let f = book_with_contents_page(linked.as_bytes());
    let (pkg, mut zip) = open(f.path());
    let toc = oeb_view(&pkg, &mut zip).map(|o| o.toc).unwrap();
    assert_eq!(toc.len(), 1);
    assert_eq!(toc[0].title.len(), 20 * 1_020);
}

/// Documents of 7 KB, each a DTD entity of 4,000 letters named 998 times (4 MB as read) where
/// `place` puts the names, three more than the book's content limit holds: refused once what
/// their trees hold passes it, before the last is read.
fn entity_growth_is_refused(where_: &str, place: fn(&str) -> String) {
    let page = format!(
        r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY e "{}">]><html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body>{}<p>Hi.</p></body></html>"#,
        "a".repeat(4_000),
        place(&"&e;".repeat(998))
    );
    let docs = usize::try_from(deckle_limits::MAX_BOOK_CONTENT_BYTES).unwrap() / 3_992_000 + 3;
    let names: Vec<String> = (0..docs).map(|i| format!("c{i}.xhtml")).collect();
    let manifest: String = (names.iter().enumerate())
        .map(|(i, n)| format!(r#"<item id="c{i}" href="{n}" media-type="application/xhtml+xml"/>"#))
        .collect();
    let spine: String = (0..docs)
        .map(|i| format!(r#"<itemref idref="c{i}"/>"#))
        .collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), page.as_str())).collect();
    let f = epub_with(&opf2(&manifest, &spine, ""), &files);
    let path = f.path().to_owned();
    let start = Instant::now();
    let (got, peak) = deep_peak(move || {
        let (pkg, mut zip) = open(&path);
        oeb_view(&pkg, &mut zip).map(|o| o.spine.len())
    });
    let took = start.elapsed();
    eprintln!(
        "{docs} documents of entity text in {where_}: {} MB peak, {took:?}",
        peak >> 20
    );
    match got {
        Err(Error::TooLarge(what)) => {
            assert!(
                what.starts_with("this book's files are larger than"),
                "{where_}: {what}"
            )
        }
        other => panic!("{where_}: {other:?}"),
    }
    let limit = deckle_limits::MAX_BOOK_CONTENT_BYTES;
    assert!(peak < 2 * limit, "{where_}: {} MB", peak >> 20);
    assert!(took < 4 * crate::support::COST_LIMIT, "{where_}: {took:?}");
}

/// Text that grows as it is read counts against the book's content limit with the bytes, in
/// text. Each document holds its copy: 40 of 16 MB in a `<style>`, all read, peaked at
/// 1,162 MB.
#[test]
fn text_grown_by_entities_counts_against_the_book_content_limit() {
    entity_growth_is_refused("text", |refs| format!("<style>/* {refs} */</style>"));
}

/// The same in an attribute's value: 80 documents of 16 MB each in a `title` converted at
/// 1,350 MB before it was counted.
#[test]
fn an_attribute_grown_by_entities_counts_against_the_book_content_limit() {
    entity_growth_is_refused("an attribute", |refs| format!(r#"<p title="{refs}">x</p>"#));
}

/// The same in a comment.
#[test]
fn a_comment_grown_by_entities_counts_against_the_book_content_limit() {
    entity_growth_is_refused("a comment", |refs| format!("<!-- {refs} -->"));
}

/// The same in a processing instruction.
#[test]
fn a_processing_instruction_grown_by_entities_counts_against_the_book_content_limit() {
    entity_growth_is_refused("a processing instruction", |refs| format!("<?pi {refs}?>"));
}

/// An OPF whose entities would make more than `MAX_ENTITY_TEXT` of text is refused before it
/// is parsed: 100,000 names of an entity of 4,000 bytes (400 MB) peaked at 803 MB, and
/// 300,000 at 2.4 GB, before refused as repeating more than its bytes.
#[test]
fn an_opf_whose_entities_make_too_much_text_is_refused_before_it_is_parsed() {
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        &format!("<dc:description>{}</dc:description>", "&e;".repeat(100_000)),
    )
    .replacen(
        r#"<?xml version="1.0"?>"#,
        &format!(
            r#"<?xml version="1.0"?><!DOCTYPE package [<!ENTITY e "{}">]>"#,
            "word ".repeat(800)
        ),
        1,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
    let path = f.path().to_owned();
    let (got, peak) = deep_peak(move || {
        let mut zip = EpubReader::open(&path).unwrap();
        read_package(&mut zip).map(|p| p.opf_path)
    });
    match got {
        Err(Error::TooLarge(what)) => assert_eq!(what, entity_refusal("content.opf")),
        other => panic!("{other:?}"),
    }
    assert!(peak < 32 << 20, "{} MB", peak >> 20);
}

/// The ways of declaring an entity `roxmltree` expands that a pattern over the text can miss:
/// a parameter entity named as `&e;`, a name of non-ASCII letters, and a declaration after a
/// commented-out one of the same name. Each is (what, the declaration of `VALUE`, its name).
const SPELLINGS: [(&str, &str, &str); 3] = [
    ("a parameter entity", r#"<!ENTITY % e "VALUE">"#, "&e;"),
    ("a non-ASCII name", r#"<!ENTITY é "VALUE">"#, "&é;"),
    (
        "a declaration after a commented one",
        r#"<!-- <!ENTITY e "x"> --><!ENTITY e "VALUE">"#,
        "&e;",
    ),
];

/// A DOCTYPE subset declaring an entity of 4,000 bytes as `decl` spells it, and 50,000 of
/// `name` (200 MB as read).
fn entity_of_4000_named_50000(decl: &str, name: &str) -> (String, String) {
    (
        decl.replace("VALUE", &"word ".repeat(800)),
        name.repeat(50_000),
    )
}

/// The OPF's message for entities past the limit.
fn entity_refusal(file: &str) -> String {
    format!(
        "{file}: this file's entities make more than {} MiB of text",
        deckle_limits::MAX_ENTITY_TEXT >> 20
    )
}

/// An OPF, an NCX and an EPUB 3 nav whose entities, however declared, would make more than
/// `MAX_ENTITY_TEXT` of text are refused before they are parsed. Before, a 900 KB OPF peaked
/// at 2.4 GB, a 150 KB nav at 2.5 GB.
#[test]
fn package_files_whose_entities_make_too_much_text_are_refused_however_declared() {
    for (what, decl, name) in SPELLINGS {
        let (subset, named) = entity_of_4000_named_50000(decl, name);
        let doctype = |root: &str| format!(r#"<?xml version="1.0"?><!DOCTYPE {root} [{subset}]>"#);

        let opf = opf2(
            r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<itemref idref="c"/>"#,
            &format!("<dc:description>{named}</dc:description>"),
        )
        .replacen(r#"<?xml version="1.0"?>"#, &doctype("package"), 1);
        let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
        let path = f.path().to_owned();
        let (got, peak) = deep_peak(move || {
            let mut zip = EpubReader::open(&path).unwrap();
            read_package(&mut zip).map(|p| p.opf_path)
        });
        match got {
            Err(Error::TooLarge(why)) => assert_eq!(why, entity_refusal("content.opf"), "{what}"),
            other => panic!("OPF, {what}: {other:?}"),
        }
        assert!(peak < 32 << 20, "OPF, {what}: {} MB", peak >> 20);

        let ncx = format!(
            r#"{}<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="{named}"/></head><docTitle><text>T</text></docTitle><navMap><navPoint id="p"><navLabel><text>One</text></navLabel><content src="c.xhtml"/></navPoint></navMap></ncx>"#,
            doctype("ncx")
        );
        let opf = opf2(
            r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
            r#"<itemref idref="c"/>"#,
            "",
        )
        .replacen("<spine>", r#"<spine toc="ncx">"#, 1);
        let nav = format!(
            "{}{}",
            doctype("html"),
            nav_doc(&format!(
                r#"<nav epub:type="toc"><ol><li><a href="c.xhtml">{named}</a></li></ol></nav>"#
            ))
        );
        let opf3 = opf3(
            r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<itemref idref="c"/>"#,
            "<dc:title>T</dc:title>",
        );
        for (file, opf, doc) in [("toc.ncx", opf, ncx), ("nav.xhtml", opf3, nav)] {
            let f = epub_with(&opf, &[("c.xhtml", CHAPTER), (file, &doc)]);
            let path = f.path().to_owned();
            let (got, peak) = deep_peak(move || {
                let (pkg, mut zip) = open(&path);
                oeb_view(&pkg, &mut zip).map(|o| o.spine.len())
            });
            match got {
                Err(Error::TooLarge(why)) => assert_eq!(why, entity_refusal(file), "{what}"),
                other => panic!("{file}, {what}: {other:?}"),
            }
            assert!(peak < 32 << 20, "{file}, {what}: {} MB", peak >> 20);
        }
    }
}

/// An OPF whose DOCTYPE declares more entities than `MAX_ENTITY_DECLS` is refused before it is
/// parsed: the parser looks each name up among all of them.
#[test]
fn an_opf_declaring_too_many_entities_is_refused() {
    let decls: String = (0..=deckle_limits::MAX_ENTITY_DECLS)
        .map(|i| format!(r#"<!ENTITY e{i} "">"#))
        .collect();
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    )
    .replacen(
        r#"<?xml version="1.0"?>"#,
        &format!(r#"<?xml version="1.0"?><!DOCTYPE package [{decls}]>"#),
        1,
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER)]);
    let mut zip = EpubReader::open(f.path()).unwrap();
    match read_package(&mut zip).map(|p| p.opf_path) {
        Err(Error::TooLarge(why)) => assert_eq!(
            why,
            format!(
                "content.opf: this file declares more than {} entities",
                deckle_limits::MAX_ENTITY_DECLS
            )
        ),
        other => panic!("{other:?}"),
    }
}

/// Package files with a DOCTYPE of small entities, as some publishers write them, are read
/// with the entities replaced: XHTML's named characters in the nav, a short entity in the OPF.
#[test]
fn package_files_with_small_entities_are_read() {
    let opf = opf3(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "<dc:title>&pub; Edition</dc:title>",
    )
    .replacen(
        r#"<?xml version="1.0"?>"#,
        r#"<?xml version="1.0"?><!DOCTYPE package [<!ENTITY pub "Small Press">]>"#,
        1,
    );
    let nav = format!(
        r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY nbsp "&#160;"><!ENTITY mdash "&#8212;">]>{}"#,
        nav_doc(
            r#"<nav epub:type="toc"><ol><li><a href="c.xhtml">One&nbsp;&mdash;&nbsp;Start</a></li></ol></nav>"#
        )
    );
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("nav.xhtml", &nav)]);
    let (pkg, mut zip) = open(f.path());
    assert_eq!(pkg.metadata.title, ["Small Press Edition"]);
    let oeb = oeb_view(&pkg, &mut zip).unwrap();
    assert_eq!(oeb.toc.len(), 1);
    assert_eq!(oeb.toc[0].title, "One\u{a0}\u{2014}\u{a0}Start");
}

/// An entity naming others counts their text: an entity of 10 names of one of 10 names of
/// one of 400,000 bytes, named 5 times, would make 200 MB.
#[test]
fn an_ncx_whose_nested_entities_make_too_much_text_is_refused() {
    let ncx = format!(
        r#"<?xml version="1.0"?><!DOCTYPE ncx [<!ENTITY a "{}"><!ENTITY b "{}"><!ENTITY c "{}">]><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>&c;&c;&c;&c;&c;</text></docTitle><navMap><navPoint id="p"><navLabel><text>One</text></navLabel><content src="c.xhtml"/></navPoint></navMap></ncx>"#,
        "x".repeat(400_000),
        "&a;".repeat(10),
        "&b;".repeat(10),
    );
    let opf = opf2(
        r#"<item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
        r#"<itemref idref="c"/>"#,
        "",
    )
    .replacen("<spine>", r#"<spine toc="ncx">"#, 1);
    let f = epub_with(&opf, &[("c.xhtml", CHAPTER), ("toc.ncx", &ncx)]);
    let path = f.path().to_owned();
    let (got, peak) = deep_peak(move || {
        let (pkg, mut zip) = open(&path);
        oeb_view(&pkg, &mut zip).map(|o| o.spine.len())
    });
    match got {
        Err(Error::TooLarge(what)) => assert_eq!(what, entity_refusal("toc.ncx")),
        other => panic!("{other:?}"),
    }
    assert!(peak < 32 << 20, "{} MB", peak >> 20);
}
