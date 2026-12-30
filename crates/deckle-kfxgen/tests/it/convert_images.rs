// SPDX-License-Identifier: GPL-3.0-only
//! The book's pictures and cover as kfxgen hands them to `generate_full_book` (plan Task 18):
//! against every model, and on hostile pictures.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use deckle_kfx::fixtures;
use deckle_kfxgen::book::{manifest_bytes, read_book};
use deckle_kfxgen::convert::{self, ConvertOptions, Error, Images};
use deckle_kfxgen::load::load_model;
use deckle_kfxgen::pyvalue::PyValue;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

use crate::convert_args::{dict, sources};
use crate::support::allocated_by;

const MAX_DIM: u32 = 1920;
const MAX_BYTES: usize = 1024 * 1024;

fn format_of(b: &[u8]) -> &'static str {
    if b.starts_with(b"\xff\xd8\xff") {
        "JPEG"
    } else if b.starts_with(b"\x89PNG") {
        "PNG"
    } else {
        "other"
    }
}

fn dims(b: &[u8]) -> (u32, u32) {
    image::ImageReader::new(Cursor::new(b))
        .with_guessed_format()
        .unwrap()
        .into_dimensions()
        .unwrap()
}

/// The colour components a JPEG's frame header states.
fn jpeg_components(b: &[u8]) -> Option<u8> {
    let mut i = 2;
    while i + 9 < b.len() {
        let marker = b[i + 1];
        if matches!(marker, 0xC0..=0xC3) {
            return Some(b[i + 9]);
        }
        i += 2 + usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
    }
    None
}

/// Where `ours` differs from kfxgen's `want` for a picture whose bytes in the EPUB are `raw`:
/// bytes where kfxgen kept the EPUB's, else format, size and JPEG components, an oversize
/// opaque PNG free to come out as either format (`DIVERGENCES.md`). A PNG kfxgen drew onto white
/// is held to more in `transparent_pngs_are_drawn_onto_white_as_kfxgen_draws_them`: bytes for a
/// palette, else pixels, colour type, bit depth and dimensions equal.
pub(crate) fn compare(what: &str, ours: &[u8], want: &[u8], raw: &[u8]) -> Vec<String> {
    if want == raw {
        return if ours == want {
            Vec::new()
        } else {
            vec![format!("{what}: not the EPUB's bytes")]
        };
    }
    let mut out = Vec::new();
    let oversize_png = format_of(raw) == "PNG" && {
        let (w, h) = dims(raw);
        w.max(h) > MAX_DIM || raw.len() > MAX_BYTES
    };
    if format_of(ours) != format_of(want) && !oversize_png {
        out.push(format!(
            "{what}: {} where kfxgen has {}",
            format_of(ours),
            format_of(want)
        ));
    }
    if dims(ours) != dims(want) {
        out.push(format!(
            "{what}: {:?} where kfxgen has {:?}",
            dims(ours),
            dims(want)
        ));
    }
    if format_of(ours) == "JPEG"
        && format_of(want) == "JPEG"
        && jpeg_components(ours) != jpeg_components(want)
    {
        out.push(format!("{what}: other JPEG components"));
    }
    out
}

#[test]
fn picture_sets_match_every_model() {
    let mut failures = Vec::new();
    let (mut as_in_the_book, mut made) = (0, 0);
    for name in sources() {
        let path = fixtures::kfxgen(&format!("sources/{name}.epub"));
        let book = read_book(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let model = load_model(&fixtures::kfxgen(&format!("models/{name}")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let args = dict(&model.args);
        let ours = match convert::images(&book, &path, &ConvertOptions::default()) {
            Ok(i) => i,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        let PyValue::Dict(want) = args["images"] else {
            panic!("{name}: images is not a dict")
        };
        let want: BTreeMap<&str, &[u8]> = want
            .iter()
            .map(|(k, v)| (k.as_str().unwrap(), v.as_bytes().unwrap()))
            .collect();
        if !want.keys().eq(ours.images.keys()) {
            failures.push(format!(
                "{name}: pictures {:?} where kfxgen has {:?}",
                ours.images.keys().collect::<Vec<_>>(),
                want.keys().collect::<Vec<_>>()
            ));
            continue;
        }
        for (href, want) in want {
            let raw = manifest_bytes(&path, href).unwrap();
            if want == raw {
                as_in_the_book += 1;
            } else {
                made += 1;
            }
            failures.extend(compare(
                &format!("{name}: {href}"),
                &ours.images[href],
                want,
                &raw,
            ));
        }
        match (&ours.cover, args["cover_image"].as_bytes()) {
            (None, None) => {}
            (Some(ours), Some(want)) => {
                // The cover is one of the book's files, or made from one.
                let raw = (book.oeb.manifest.iter())
                    .filter_map(|i| manifest_bytes(&path, &i.href).ok())
                    .find(|b| b == want)
                    .unwrap_or_default();
                failures.extend(compare(&format!("{name}: the cover"), ours, want, &raw));
            }
            (ours, want) => failures.push(format!(
                "{name}: cover {} where kfxgen has {}",
                ours.is_some(),
                want.is_some()
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // pictures_more's GIF, CMYK JPEG and oversize PNG, and the 17 transparent_pngs drew onto
    // white, are the 20 kfxgen made.
    assert_eq!((as_in_the_book, made), (76, 20));
}

/// `transparent_pngs` (kfxgen 2c1e339): a palette PNG kfxgen drew onto white in its palette is
/// kfxgen's byte for byte; one Qt drew onto white has kfxgen's pixels, colour type, bit depth and
/// dimensions, all equal (libpng's bytes are not matched); the rest keep the book's bytes.
#[test]
fn transparent_pngs_are_drawn_onto_white_as_kfxgen_draws_them() {
    let path = fixtures::kfxgen("sources/transparent_pngs.epub");
    let book = read_book(&path).unwrap();
    let model = load_model(&fixtures::kfxgen("models/transparent_pngs")).unwrap();
    let args = dict(&model.args);
    let ours = convert::images(&book, &path, &ConvertOptions::default()).unwrap();
    let PyValue::Dict(want) = args["images"] else {
        panic!("images is not a dict")
    };
    let mut failures = Vec::new();
    let mut pairs: Vec<(String, &[u8], &[u8])> = Vec::new();
    for (k, v) in want {
        let href = k.as_str().unwrap();
        match ours.images.get(href) {
            Some(o) => pairs.push((href.to_owned(), o, v.as_bytes().unwrap())),
            None => failures.push(format!("{href}: left out, where kfxgen keeps it")),
        }
    }
    pairs.push((
        "OEBPS/cover_clear.png".to_owned(),
        ours.cover.as_deref().expect("a cover"),
        args["cover_image"].as_bytes().unwrap(),
    ));
    let (mut kept, mut palettes, mut drawn) = (Vec::new(), Vec::new(), Vec::new());
    for (href, ours, want) in &pairs {
        let raw = manifest_bytes(&path, href).unwrap();
        let name = href.trim_start_matches("OEBPS/");
        if *want == raw {
            kept.push(name);
            if ours != want {
                failures.push(format!("{name}: not the book's bytes"));
            }
        } else if raw[25] == 3 {
            palettes.push(name);
            if ours != want {
                failures.push(format!("{name}: not kfxgen's bytes"));
            }
        } else {
            drawn.push(name);
            let header = |b: &[u8]| (b[16..26].to_vec(), b.windows(4).any(|w| w == b"tRNS"));
            if header(ours) != header(want) {
                failures.push(format!(
                    "{name}: dimensions, bit depth, colour type, tRNS {:?} where kfxgen has {:?}",
                    header(ours),
                    header(want)
                ));
                continue;
            }
            let (o, w) = (
                image::load_from_memory(ours).unwrap(),
                image::load_from_memory(want).unwrap(),
            );
            if (o.color(), o.as_bytes()) != (w.color(), w.as_bytes()) {
                let at = (o.as_bytes().iter().zip(w.as_bytes())).position(|(a, b)| a != b);
                failures.push(format!("{name}: pixels differ, first at byte {at:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    kept.sort();
    palettes.sort();
    drawn.sort();
    assert_eq!(
        kept,
        [
            "opaque_rgba.png",
            "palette_opaque.png",
            "palette_plain.png",
            "rgba16_near.png"
        ]
    );
    assert_eq!(
        palettes,
        [
            "palette.png",
            "palette_bad_crc.png",
            "palette_cut.png",
            "palette_long.png",
            "palette_tail.png"
        ]
    );
    assert_eq!(drawn.len(), 13, "{drawn:?}");
    // Its chunks parse but its data doesn't inflate: Qt fails, kfxgen warns and keeps it, then
    // leaves it out as undecodable, as the port does.
    assert!(!ours.images.contains_key("OEBPS/bad_zlib.png"));
    assert!(
        (ours.warnings.iter()).any(|w| w.contains("transparent picture kept as it is")),
        "{:?}",
        ours.warnings
    );
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// An EPUB at `path` whose OPF has `meta` in its metadata and `items` in its manifest, whose
/// spine is `c.xhtml` with `body`, and which holds `files`.
fn write_epub(path: &Path, meta: &str, items: &str, body: &str, files: &[(&str, &[u8])]) {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language>{meta}</metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>{items}</manifest><spine><itemref idref="c"/></spine></package>"#
    );
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>Hi.</p>{body}</body></html>"#
    );
    let mut entries: Vec<(&str, &[u8], u64)> = vec![
        ("mimetype", b"application/epub+zip", 20),
        ("META-INF/container.xml", CONTAINER, CONTAINER.len() as u64),
        ("content.opf", opf.as_bytes(), opf.len() as u64),
        ("c.xhtml", page.as_bytes(), page.len() as u64),
    ];
    entries.extend(files.iter().map(|&(n, d)| (n, d, d.len() as u64)));
    std::fs::write(path, fixtures::stored_zip(&entries)).unwrap();
}

/// A book of `files`, each a manifest image of its file name and shown in the text, the one
/// named `cover` also the cover.
fn book_of(dir: &Path, cover: Option<&str>, files: &[(&str, &[u8])]) -> PathBuf {
    let mut items = String::new();
    let mut body = String::new();
    for (i, (href, _)) in files.iter().enumerate() {
        let mt = match href.rsplit('.').next() {
            Some("jpg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("svg") => "image/svg+xml",
            _ => "image/png",
        };
        let id = if cover == Some(href) {
            "cov".to_owned()
        } else {
            format!("i{i}")
        };
        items += &format!(r#"<item id="{id}" href="{href}" media-type="{mt}"/>"#);
        body += &format!(r#"<p><img src="{href}" alt=""/></p>"#);
    }
    let meta = cover.map_or(String::new(), |_| {
        r#"<meta name="cover" content="cov"/>"#.to_owned()
    });
    let path = dir.join("book.epub");
    write_epub(&path, &meta, &items, &body, files);
    path
}

fn images_of(path: &Path, opts: &ConvertOptions) -> Result<Images, Error> {
    let book = read_book(path).unwrap();
    convert::images(&book, path, opts)
}

fn encode(img: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

/// A `w` × `h` picture in shades of grey and colour, so no encoder makes it nothing.
fn picture(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
        Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8])
    }))
}

#[test]
fn the_cover_shares_bytes_with_its_copy() {
    let dir = tempfile::tempdir().unwrap();
    // Over the 1,920 px cap, so kfxgen re-encodes it, and the cover and its copy with it.
    let raw = encode(&picture(2000, 10), ImageFormat::Png);
    let path = book_of(dir.path(), Some("cover.png"), &[("cover.png", &raw)]);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let cover = got.cover.expect("a cover");
    assert_ne!(cover, raw);
    assert_eq!(dims(&cover), (1800, 9));
    assert_eq!(got.images["cover.png"], cover);
}

#[test]
fn a_picture_outside_the_archive_is_never_opened() {
    let dir = tempfile::tempdir().unwrap();
    let book_dir = dir.path().join("books");
    std::fs::create_dir(&book_dir).unwrap();
    // On the disk beside the book, where each href below would reach if it were a path.
    let on_disk = encode(&picture(3, 3), ImageFormat::Png);
    std::fs::write(dir.path().join("cover.png"), &on_disk).unwrap();
    let abs = dir.path().join("cover.png");
    let abs = abs.to_str().unwrap();
    // In the archive under a name with `..`: read from the archive.
    let in_archive = encode(&picture(12, 12), ImageFormat::Png);
    let inside = encode(&picture(4, 4), ImageFormat::Png);
    let hrefs = [
        "../cover.png".to_owned(),
        "..%2Fcover.png".to_owned(),
        "%2e%2e/cover.png".to_owned(),
        abs.to_owned(),
        format!("file://{abs}"),
        format!("file:{abs}"),
        "in.png".to_owned(),
    ];
    let mut items = String::new();
    let mut body = String::new();
    for (i, href) in hrefs.iter().enumerate() {
        items += &format!(r#"<item id="i{i}" href="{href}" media-type="image/png"/>"#);
        body += &format!(r#"<p><img src="{href}" alt=""/></p>"#);
    }
    let path = book_dir.join("book.epub");
    let meta = format!(r#"<meta name="cover" content="{abs}"/>"#);
    write_epub(
        &path,
        &meta,
        &items,
        &body,
        &[("../cover.png", &in_archive), ("in.png", &inside)],
    );
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let kept: Vec<(&str, &Vec<u8>)> = got.images.iter().map(|(k, v)| (k.as_str(), v)).collect();
    assert_eq!(kept, [("../cover.png", &in_archive), ("in.png", &inside)]);
    // The first manifest picture with "cover" in its href, from the archive.
    assert_eq!(got.cover, Some(in_archive));
}

/// `bytes` with the PNG chunk at `at` (its length field) given a correct CRC.
fn fix_png_crc(bytes: &mut [u8], at: usize) {
    let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let mut crc = flate2::Crc::new();
    crc.update(&bytes[at + 4..at + 8 + len]);
    bytes[at + 8 + len..at + 12 + len].copy_from_slice(&crc.sum().to_be_bytes());
}

#[test]
fn a_100_megapixel_picture_is_refused_before_decoding() {
    let small = picture(8, 8);
    // Each a tiny file whose header claims a picture over 100 megapixels.
    let mut png = encode(&small, ImageFormat::Png);
    png[16..20].copy_from_slice(&10_001u32.to_be_bytes());
    png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
    fix_png_crc(&mut png, 8);
    let mut jpeg = encode(&small, ImageFormat::Jpeg);
    let sof = (2..jpeg.len())
        .find(|&i| jpeg[i] == 0xFF && jpeg[i + 1] == 0xC0)
        .unwrap();
    jpeg[sof + 5..sof + 7].copy_from_slice(&1_600u16.to_be_bytes());
    jpeg[sof + 7..sof + 9].copy_from_slice(&65_535u16.to_be_bytes());
    let mut gif = encode(&small, ImageFormat::Gif);
    gif[6..8].copy_from_slice(&11_000u16.to_le_bytes());
    gif[8..10].copy_from_slice(&10_000u16.to_le_bytes());
    for (name, bytes) in [("p.png", png), ("p.jpg", jpeg), ("p.gif", gif)] {
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[(name, &bytes)]);
        let book = read_book(&path).unwrap();
        let (got, allocated) =
            allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
        match got {
            Err(Error::TooLarge { what }) => assert!(what.contains(name), "{what}"),
            other => panic!("{name}: {:?}", other.map(|i| i.images.len())),
        }
        // A decode would take 300 MB or more.
        assert!(allocated < 8 << 20, "{name}: {allocated} bytes");
    }
}

#[test]
fn an_oversize_picture_is_fitted_as_calibre_and_qt_do() {
    let dir = tempfile::tempdir().unwrap();
    let shapes = [(1921, 7), (2000, 10), (7, 1921)];
    let files: Vec<(String, Vec<u8>)> = shapes
        .iter()
        .map(|&(w, h)| {
            (
                format!("{w}x{h}.png"),
                encode(&picture(w, h), ImageFormat::Png),
            )
        })
        .collect();
    let thin = encode(&picture(1, 2000), ImageFormat::Png);
    let mut refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    refs.push(("1x2000.png", &thin));
    let path = book_of(dir.path(), None, &refs);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    // `fit_image` floors the short side; Qt then fits the picture into that box.
    assert_eq!(dims(&got.images["1921x7.png"]), (1646, 6));
    assert_eq!(dims(&got.images["2000x10.png"]), (1800, 9));
    assert_eq!(dims(&got.images["7x1921.png"]), (6, 1920));
    // Fitted to no width at all, Qt gives no picture, and kfxgen keeps the original.
    assert_eq!(got.images["1x2000.png"], thin);
}

#[test]
fn unreadable_pictures_are_left_out_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let png = encode(&picture(30, 30), ImageFormat::Png);
    let jpeg = encode(&picture(30, 30), ImageFormat::Jpeg);
    let mut garbage_jpeg = b"\xff\xd8\xff\xe0".to_vec();
    garbage_jpeg.extend([0x5A; 200]);
    let mut bad_gif = b"GIF89a\x10\x00\x10\x00\x80\x00\x00".to_vec();
    bad_gif.extend([0xFF; 40]);
    // A GIF of no width, and a frame header of four components (CMYK) over nothing.
    let mut empty_gif = bad_gif.clone();
    empty_gif[6] = 0;
    let mut cmyk = b"\xff\xd8\xff\xc0\x00\x14\x08\x00\x10\x00\x10\x04".to_vec();
    cmyk.extend([0x11; 40]);
    let mut no_frame = gif_with_frame(4, 4, 4, 4);
    no_frame.truncate(13 + 6 + 8);
    no_frame.push(0x3B);
    let cut_frame = gif_with_frame(4, 4, 4, 4)[..13 + 6 + 8 + 7].to_vec();
    let files: [(&str, &[u8]); 10] = [
        ("cut.png", &png[..60]),
        ("cut.jpg", &jpeg[..jpeg.len() / 3]),
        ("garbage.jpg", &garbage_jpeg),
        ("bad.gif", &bad_gif),
        ("empty.gif", &empty_gif),
        ("cmyk.jpg", &cmyk),
        ("no-frame.gif", &no_frame),
        ("cut-frame.gif", &cut_frame),
        ("cover.png", &png[..png.len() - 20]),
        ("text.png", b"just some words, not a picture at all"),
    ];
    let path = book_of(dir.path(), Some("cover.png"), &files);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    for (name, _) in files {
        // A JPEG cut short may still decode, as Qt fills it in; nothing else does.
        if name != "cut.jpg" {
            assert!(!got.images.contains_key(name), "{name}");
            assert!(
                got.warnings.iter().any(|w| w.contains(name)),
                "{name}: {:?}",
                got.warnings
            );
        }
    }
    for why in [
        "CMYK picture kept as it is",
        "GIF has unreadable dimensions",
    ] {
        assert!(got.warnings.iter().any(|w| w.contains(why)), "{why}");
    }
    assert!(got.cover.is_none());
}

#[test]
fn a_book_past_its_pixel_budget_is_refused_from_the_headers() {
    // 101 files of a few dozen bytes, each a grey PNG whose header claims 100 megapixels:
    // the first 100 fill the book's 10 gigapixels (each charged, then failing to decode its
    // missing data), the 101st passes them before it is decoded.
    let mut png = encode(
        &DynamicImage::ImageLuma8(image::GrayImage::new(8, 8)),
        ImageFormat::Png,
    );
    png[16..20].copy_from_slice(&10_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
    fix_png_crc(&mut png, 8);
    let names: Vec<String> = (0..101).map(|i| format!("p{i:03}.png")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), png.as_slice())).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &files);
    let book = read_book(&path).unwrap();
    let (got, allocated) =
        allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
    match got {
        Err(Error::TooLarge { what }) => {
            assert!(what.starts_with("p100.png:"), "{what}");
            assert!(what.contains("10000 megapixels together"), "{what}");
        }
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
    // Each is charged, then seen to hold too few bytes for its rows: none is allocated.
    assert!(allocated < 64 << 20, "{allocated} bytes");
}

/// A GIF whose screen is `sw` × `sh` and whose one frame states `fw` × `fh`, after a global
/// colour table and a graphic control extension, with a few bytes of data.
fn gif_with_frame(sw: u16, sh: u16, fw: u16, fh: u16) -> Vec<u8> {
    let mut g = b"GIF89a".to_vec();
    g.extend(sw.to_le_bytes());
    g.extend(sh.to_le_bytes());
    g.extend([0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
    g.extend([0x21, 0xF9, 0x04, 0, 0, 0, 0, 0x00]);
    g.extend([0x2C, 0, 0, 0, 0]);
    g.extend(fw.to_le_bytes());
    g.extend(fh.to_le_bytes());
    g.extend([0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B]);
    g
}

#[test]
fn a_gif_frame_larger_than_its_screen_is_charged_its_own_size() {
    // A 1 × 1 screen over a frame of 110 megapixels: refused from the headers.
    let dir = tempfile::tempdir().unwrap();
    let gif = gif_with_frame(1, 1, 11_000, 10_000);
    let path = book_of(dir.path(), None, &[("p.gif", &gif)]);
    let book = read_book(&path).unwrap();
    let (got, allocated) =
        allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
    match got {
        Err(Error::TooLarge { what }) => assert!(what.contains("100 megapixels"), "{what}"),
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
    assert!(allocated < 8 << 20, "{allocated} bytes");
    // Frames of 100 megapixels each fill the book's budget: the 101st is refused. An LZW code
    // size past 12 stops each decode before its frame is allocated.
    let mut gif = gif_with_frame(1, 1, 10_000, 10_000);
    gif[37] = 0x0F;
    let names: Vec<String> = (0..101).map(|i| format!("p{i:03}.gif")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), gif.as_slice())).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &files);
    match images_of(&path, &ConvertOptions::default()) {
        Err(Error::TooLarge { what }) => assert!(what.starts_with("p100.gif:"), "{what}"),
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
}

/// A progressive JPEG of `w` × `h` and three components: its headers and a first scan of a few
/// bytes (the reviewer's crafted file, about 200 bytes).
fn progressive_jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut j = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00];
    j.extend([1u8; 64]);
    j.extend([0xFF, 0xC2, 0x00, 0x11, 8]);
    j.extend(h.to_be_bytes());
    j.extend(w.to_be_bytes());
    j.push(3);
    for c in 1..=3 {
        j.extend([c, 0x11, 0x00]);
    }
    j.extend([0xFF, 0xC4, 0x00, 0x14, 0x00, 0x01]);
    j.extend([0u8; 16]);
    j.extend([
        0xFF, 0xDA, 0x00, 0x0C, 3, 1, 0, 2, 0, 3, 0, 0x00, 0x00, 0x00,
    ]);
    j.extend([0u8; 64]);
    j.extend([0xFF, 0xD9]);
    j
}

#[test]
fn a_large_progressive_jpeg_is_refused_before_its_planes_are_allocated() {
    // 100 megapixels: zune-jpeg's coefficient planes alone would take 600 MB, outside
    // `image`'s count.
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(
        dir.path(),
        None,
        &[("p.jpg", &progressive_jpeg(10_000, 10_000))],
    );
    let book = read_book(&path).unwrap();
    let (got, allocated) =
        allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
    match got {
        Err(Error::TooLarge { what }) => assert!(what.contains("p.jpg"), "{what}"),
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
    assert!(allocated < 8 << 20, "{allocated} bytes");
    // 16 megapixels still converts, fitted into 1,920 px.
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(
        dir.path(),
        None,
        &[("p.jpg", &progressive_jpeg(4_000, 4_000))],
    );
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    assert_eq!(dims(&got.images["p.jpg"]), (1920, 1920));
}

#[test]
fn a_picture_of_exactly_100_megapixels_is_not_refused() {
    // `MAX_IMAGE_PIXELS` is the most a picture may have: 10,000 × 10,000 is within it. Its
    // data is missing, so it is left out as undecodable, not refused.
    let mut png = encode(
        &DynamicImage::ImageLuma8(image::GrayImage::new(8, 8)),
        ImageFormat::Png,
    );
    png[16..20].copy_from_slice(&10_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
    fix_png_crc(&mut png, 8);
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &[("p.png", &png)]);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    assert!(got.images.is_empty());
}

#[test]
fn a_transparent_png_claiming_100_megapixels_in_a_few_bytes_is_not_decoded() {
    // Within the pixel limit, but its data could not hold a thousandth of the picture: Qt can't
    // read it and leaves it out, and neither drawing onto white nor the check after it
    // allocates the 400 MB it states.
    let clear = [0, 0, 200, 0].into();
    let rgba = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 8, clear));
    let grey = DynamicImage::ImageLumaA8(image::GrayAlphaImage::from_pixel(8, 8, [9, 0].into()));
    for (name, img) in [("rgba.png", rgba), ("grey.png", grey)] {
        let mut png = encode(&img, ImageFormat::Png);
        png[16..20].copy_from_slice(&10_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
        fix_png_crc(&mut png, 8);
        assert!(png.len() < 200, "{}", png.len());
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[(name, &png)]);
        let book = read_book(&path).unwrap();
        let (got, allocated) =
            allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
        let got = got.unwrap();
        assert!(got.images.is_empty(), "{name}");
        assert!(got.warnings.iter().any(|w| w.contains(name)), "{name}");
        assert!(allocated < 8 << 20, "{name}: {allocated} bytes");
    }
}

#[test]
fn a_transparent_png_cut_anywhere_is_kept_or_left_out() {
    // A palette with a clear colour (drawn in its palette) and an RGBA picture (decoded): every
    // cut, as one book, and every cut but the whole file left out or kept as it is.
    let rgba = encode(
        &DynamicImage::ImageRgba8(image::RgbaImage::from_fn(3, 2, |x, _| {
            [200, 0, 0, (x * 100) as u8].into()
        })),
        ImageFormat::Png,
    );
    let mut palette = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [
        (
            &b"IHDR"[..],
            &b"\x00\x00\x00\x02\x00\x00\x00\x01\x08\x03\x00\x00\x00"[..],
        ),
        (b"PLTE", &[200, 0, 0, 0, 0, 200]),
        (b"tRNS", &[0]),
        (
            b"IDAT",
            &[
                0x78, 0xDA, 0x63, 0x60, 0x60, 0x04, 0x00, 0x00, 0x04, 0x00, 0x02,
            ],
        ),
        (b"IEND", &[]),
    ] {
        palette.extend((body.len() as u32).to_be_bytes());
        palette.extend(kind);
        palette.extend(body);
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        palette.extend(crc.sum().to_be_bytes());
    }
    assert!(image::load_from_memory(&palette).is_ok());
    let names: Vec<String> = (0..palette.len().max(rgba.len()))
        .flat_map(|n| [format!("p{n:03}.png"), format!("r{n:03}.png")])
        .collect();
    let mut files: Vec<(&str, &[u8])> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let (whole, n) = if i % 2 == 0 {
            (&palette, i / 2)
        } else {
            (&rgba, i / 2)
        };
        if n < whole.len() {
            files.push((name, &whole[..n]));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &files);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    // A cut in IEND's CRC still reads, in `image` (Qt refuses it: `DIVERGENCES.md`).
    for (name, cut) in files {
        if let Some(out) = got.images.get(name) {
            let whole = if name.starts_with('p') {
                &palette
            } else {
                &rgba
            };
            assert!(cut.len() + 4 >= whole.len(), "{name}");
            assert!(image::load_from_memory(out).is_ok(), "{name}");
        }
    }
}

/// The quantisation tables (`DQT` segments) of a JPEG, in order.
fn jpeg_tables(b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF && b[i + 1] != 0xDA {
        let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
        if b[i + 1] == 0xDB {
            out.push(&b[i + 4..i + 2 + len]);
        }
        i += 2 + len;
    }
    out
}

#[test]
fn jpegs_are_written_at_quality_85() {
    let path = fixtures::kfxgen("sources/pictures_more.epub");
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let ours = &got.images["OEBPS/cmyk.jpg"];
    let mut want = Vec::new();
    image::load_from_memory(ours)
        .unwrap()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut want, 85,
        ))
        .unwrap();
    assert!(!jpeg_tables(ours).is_empty());
    assert_eq!(jpeg_tables(ours), jpeg_tables(&want));
}

#[test]
fn a_picture_needing_more_than_512_mib_is_refused_before_decoding() {
    // 81 megapixels, within the pixel limit, but 16-bit RGBA: 648 MB decoded. And 8,190 ×
    // 8,190 16-bit RGBA: 537 MB decoded, within 512 MiB alone, but drawn onto white its 8-bit
    // copy (3 bytes a pixel) is made while it is held. Each has IDAT bytes enough to inflate to
    // its rows, so its size alone refuses it.
    for (side, rows) in [(9_000u32, 700_000), (8_190, 530_000)] {
        let ihdr = [
            &side.to_be_bytes()[..],
            &side.to_be_bytes(),
            &[16, 6, 0, 0, 0],
        ]
        .concat();
        let png = png_of(&[(b"IHDR", &ihdr), (b"IDAT", &vec![0; rows]), (b"IEND", b"")]);
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[("p.png", &png)]);
        let book = read_book(&path).unwrap();
        let (got, allocated) =
            allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
        let what = match got {
            Err(Error::TooLarge { what }) => what,
            other => format!("{side}: {:?}", other.map(|i| i.images.len())),
        };
        assert!(what.starts_with("p.png: "), "{what}");
        assert!(allocated < 8 << 20, "{side}: {allocated} bytes");
    }
}

/// 16-bit RGBA takes 8 bytes a pixel and its 8-bit copy 3 more, within 536,870,912: 6,986 ×
/// 6,986 is decoded (its IDAT is not zlib, so it is then left out), 6,987 × 6,987 refused.
#[test]
fn a_16_bit_rgba_png_counts_11_bytes_a_pixel_against_the_decode_limit() {
    let got = [6_986u32, 6_987].map(|side| {
        let ihdr = [
            &side.to_be_bytes()[..],
            &side.to_be_bytes(),
            &[16, 6, 0, 0, 0],
        ]
        .concat();
        let png = png_of(&[
            (b"IHDR", &ihdr),
            (b"IDAT", &vec![0; 380_000]),
            (b"IEND", b""),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[("p.png", &png)]);
        let book = read_book(&path).unwrap();
        match convert::images(&book, &path, &ConvertOptions::default()) {
            Ok(got) => format!("{} pictures", got.images.len()),
            Err(Error::TooLarge { what }) => what,
            Err(e) => format!("{e:?}"),
        }
    });
    assert_eq!(got[0], "0 pictures");
    assert_eq!(
        got[1],
        "p.png: this picture needs more memory to decode than allowed"
    );
}

#[test]
fn svg_pictures_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4"/></svg>"#;
    let path = book_of(dir.path(), None, &[("p.svg", svg)]);
    match images_of(&path, &ConvertOptions::default()) {
        Err(Error::Unsupported { feature, file }) => {
            assert_eq!((feature, file.as_str()), ("SVG pictures", "p.svg"));
        }
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
    // One drawn with shapes in a page, even where nothing shows it.
    let path = dir.path().join("inline.epub");
    let body = r#"<div style="display: none"><svg xmlns="http://www.w3.org/2000/svg"><rect width="4" height="4"/></svg></div>"#;
    write_epub(&path, "", "", body, &[]);
    match images_of(&path, &ConvertOptions::default()) {
        Err(Error::Unsupported { feature, file }) => {
            assert_eq!((feature, file.as_str()), ("SVG pictures", "c.xhtml"));
        }
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
}

#[test]
fn embedded_originals_are_only_checked() {
    let dir = tempfile::tempdir().unwrap();
    let big = encode(&picture(2000, 10), ImageFormat::Png);
    let png = encode(&picture(30, 30), ImageFormat::Png);
    let path = book_of(
        dir.path(),
        None,
        &[("big.png", &big), ("cut.png", &png[..60])],
    );
    let opts = ConvertOptions {
        embed_original_images: true,
        ..ConvertOptions::default()
    };
    let got = images_of(&path, &opts).unwrap();
    assert_eq!(got.images.get("big.png"), Some(&big));
    assert!(!got.images.contains_key("cut.png"));
    // Transparent PNGs are drawn onto white all the same (kfxgen 2c1e339); these are within
    // both caps, so the pictures are those of an optimised book.
    let path = fixtures::kfxgen("sources/transparent_pngs.epub");
    let embedded = images_of(&path, &opts).unwrap();
    let optimised = images_of(&path, &ConvertOptions::default()).unwrap();
    assert_eq!(embedded.images, optimised.images);
    assert_eq!(embedded.cover, optimised.cover);
}

#[test]
fn a_heavy_picture_is_re_encoded_at_its_size() {
    let dir = tempfile::tempdir().unwrap();
    // Noise: over 1 MiB as a PNG, within 1,920 px.
    let mut seed = 1u32;
    let noise = DynamicImage::ImageRgb8(RgbImage::from_fn(640, 640, |_, _| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let [a, b, c, _] = seed.to_be_bytes();
        Rgb([a, b, c])
    }));
    let raw = encode(&noise, ImageFormat::Png);
    assert!(raw.len() > MAX_BYTES);
    let path = book_of(dir.path(), None, &[("heavy.png", &raw)]);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let out = &got.images["heavy.png"];
    assert_eq!(dims(out), (640, 640));
    assert!(out.len() < raw.len());
}

/// A PNG of `chunks`, each with its CRC.
fn png_of(chunks: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in chunks {
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(*kind);
        png.extend(*body);
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        png.extend(crc.sum().to_be_bytes());
    }
    png
}

/// The zlib stream of `rows`, each after a filter byte of 0.
fn idat(rows: &[&[u8]]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    for row in rows {
        std::io::Write::write_all(&mut z, &[0]).unwrap();
        std::io::Write::write_all(&mut z, row).unwrap();
    }
    z.finish().unwrap()
}

#[test]
fn damaged_transparent_pngs_are_kept_drawn_or_left_out() {
    let ihdr = |w: u32, depth: u8, kind: u8| {
        let mut b = w.to_be_bytes().to_vec();
        b.extend(1u32.to_be_bytes());
        b.extend([depth, kind, 0, 0, 0]);
        b
    };
    let (palette, rgba, rgb) = (ihdr(2, 8, 3), ihdr(2, 8, 6), ihdr(2, 8, 2));
    let plte: &[u8] = &[200, 0, 0, 0, 0, 200];
    let p_rows = idat(&[&[0, 1]]);
    let a_rows = idat(&[&[0, 0, 200, 0, 9, 9, 9, 128]]);
    let c_rows = idat(&[&[0, 160, 0, 0, 0, 200]]);
    let zero_rows = idat(&[&[0, 0]]);
    let mut past_end = png_of(&[
        (b"IHDR", &palette),
        (b"PLTE", plte),
        (b"tRNS", &[0]),
        (b"IDAT", &p_rows),
    ]);
    past_end.extend(1_000u32.to_be_bytes());
    past_end.extend(b"tEXtshort");
    let mut bad_crc = png_of(&[(b"IHDR", &rgba), (b"IDAT", &a_rows), (b"IEND", b"")]);
    let at = 8 + 25 + 8 + a_rows.len();
    bad_crc[at] ^= 0xFF;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        // An unknown critical chunk: libpng refuses it, `image` reads past it.
        (
            "critical_palette.png",
            png_of(&[
                (b"IHDR", &palette),
                (b"PLTE", plte),
                (b"tRNS", &[0]),
                (b"ABCD", b"x"),
                (b"IDAT", &p_rows),
                (b"IEND", b""),
            ]),
        ),
        (
            "critical_rgba.png",
            png_of(&[
                (b"IHDR", &rgba),
                (b"ABCD", b"x"),
                (b"IDAT", &a_rows),
                (b"IEND", b""),
            ]),
        ),
        ("bad_crc_rgba.png", bad_crc),
        // An empty IDAT before the real one.
        (
            "empty_idat_rgba.png",
            png_of(&[
                (b"IHDR", &rgba),
                (b"IDAT", b""),
                (b"IDAT", &a_rows),
                (b"IEND", b""),
            ]),
        ),
        // A tRNS of the wrong length on RGB, and one on RGBA, where none may stand.
        (
            "short_trns_rgb.png",
            png_of(&[
                (b"IHDR", &rgb),
                (b"tRNS", &[0, 0, 0, 160]),
                (b"IDAT", &c_rows),
                (b"IEND", b""),
            ]),
        ),
        (
            "trns_rgba.png",
            png_of(&[
                (b"IHDR", &rgba),
                (b"tRNS", &[0, 0]),
                (b"IDAT", &a_rows),
                (b"IEND", b""),
            ]),
        ),
        // A palette picture with a tRNS and no PLTE.
        (
            "no_plte.png",
            png_of(&[
                (b"IHDR", &palette),
                (b"tRNS", &[0]),
                (b"IDAT", &p_rows),
                (b"IEND", b""),
            ]),
        ),
        // IHDR not first: byte 25 is another chunk's.
        (
            "ihdr_second.png",
            png_of(&[
                (b"tEXt", b"k\0vvvvvvvvvvvv"),
                (b"IHDR", &rgba),
                (b"IDAT", &a_rows),
                (b"IEND", b""),
            ]),
        ),
        // A chunk after IDAT that states 1,000 bytes over 5, and no IEND.
        ("past_end_palette.png", past_end),
        // A palette whose length is not a multiple of 3, with a clear colour and without.
        (
            "plte4_clear.png",
            png_of(&[
                (b"IHDR", &palette),
                (b"PLTE", &[200, 0, 0, 0]),
                (b"tRNS", &[0]),
                (b"IDAT", &zero_rows),
                (b"IEND", b""),
            ]),
        ),
        (
            "plte4.png",
            png_of(&[
                (b"IHDR", &palette),
                (b"PLTE", &[200, 0, 0, 0, 0]),
                (b"IDAT", &zero_rows),
                (b"IEND", b""),
            ]),
        ),
    ];
    let files: Vec<(&str, &[u8])> = cases.iter().map(|(n, b)| (*n, &b[..])).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &files);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let outcome: Vec<(&str, &str)> = (files.iter())
        .map(|&(name, raw)| {
            let what = match got.images.get(name) {
                None => "left out",
                Some(out) if out == raw => "kept",
                Some(_) => "drawn",
            };
            (name, what)
        })
        .collect();
    // What libpng does with each, in Qt (worked out from its code, not run, but the chunk past
    // the end, whose shape was recorded once on a 4 × 2 palette PNG): it refuses an unknown critical chunk, a wrong CRC on a critical
    // chunk, a palette with no PLTE, IHDR not first and a palette picture's PLTE whose length is
    // not a multiple of 3, so kfxgen leaves those out, as the port does; it ignores a tRNS of
    // the wrong length or on RGBA with a warning, so the RGB one has no transparent pixel and
    // the RGBA one is drawn by its alpha. It fails on the chunk past the end, which kfxgen
    // leaves out; the port reads the picture and keeps the book's bytes (`DIVERGENCES.md`).
    assert_eq!(
        outcome,
        [
            ("critical_palette.png", "left out"),
            ("critical_rgba.png", "left out"),
            ("bad_crc_rgba.png", "left out"),
            ("empty_idat_rgba.png", "drawn"),
            ("short_trns_rgb.png", "kept"),
            ("trns_rgba.png", "drawn"),
            ("no_plte.png", "left out"),
            ("ihdr_second.png", "left out"),
            ("past_end_palette.png", "kept"),
            ("plte4_clear.png", "left out"),
            ("plte4.png", "left out"),
        ]
    );
}

#[test]
fn a_png_padded_after_its_end_is_not_decoded() {
    // A 10,000 × 10,000 RGBA header with no picture data, and 390 KB after IEND: only the IDAT
    // bytes could inflate to its rows, so it is left out with nothing allocated.
    let ihdr = [
        &10_000u32.to_be_bytes()[..],
        &10_000u32.to_be_bytes(),
        &[8, 6, 0, 0, 0],
    ]
    .concat();
    let mut png = png_of(&[(b"IHDR", &ihdr), (b"IDAT", &idat(&[])), (b"IEND", b"")]);
    png.resize(png.len() + 390_000, 0);
    // The same 390 KB in a tEXt before IEND: not picture data either.
    let text = png_of(&[
        (b"IHDR", &ihdr),
        (b"IDAT", &idat(&[])),
        (b"tEXt", &vec![b'a'; 390_000]),
        (b"IEND", b""),
    ]);
    for png in [png, text] {
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[("p.png", &png)]);
        let book = read_book(&path).unwrap();
        let (got, allocated) =
            allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
        assert!(got.unwrap().images.is_empty());
        assert!(allocated < 8 << 20, "{allocated} bytes");
    }
}

/// The zlib stream of `n` zero bytes, `n` a multiple of 1 MiB: a mebibyte compressed once, its
/// blocks not final and ending on a byte, repeated; then an empty final block and the Adler-32.
fn zeros_zlib(n: usize) -> Vec<u8> {
    let mut c = flate2::Compress::new(flate2::Compression::best(), false);
    let mut mib = Vec::with_capacity(64 << 10);
    (c.compress_vec(&vec![0; 1 << 20], &mut mib, flate2::FlushCompress::Sync)).unwrap();
    assert_eq!(c.total_in(), 1 << 20);
    let mut z = vec![0x78, 0xDA];
    for _ in 0..n >> 20 {
        z.extend(&mib);
    }
    z.extend([0x03, 0x00]);
    z.extend(((((n % 65_521) as u32) << 16) | 1).to_be_bytes());
    z
}

#[test]
fn a_png_profile_inflating_to_1_gib_is_not_inflated() {
    // An iCCP chunk of about 1 MB whose profile inflates to 1 GiB, on a clear pixel (drawn onto
    // white) and on an opaque one; and one inflating to 1 MiB on an opaque pixel, kept byte for
    // byte. The profile is never read, so none of them allocates it.
    let ihdr = |kind: u8| {
        [
            &1u32.to_be_bytes()[..],
            &1u32.to_be_bytes(),
            &[8, kind, 0, 0, 0],
        ]
        .concat()
    };
    let profile = |n| [&b"p\0\0"[..], &zeros_zlib(n)].concat();
    let (big, small) = (profile(1 << 30), profile(1 << 20));
    let mut inflated = Vec::new();
    let mut z = flate2::read::ZlibDecoder::new(&small[3..]);
    std::io::Read::read_to_end(&mut z, &mut inflated).unwrap();
    assert!(inflated.len() == 1 << 20 && inflated.iter().all(|&b| b == 0));
    let png = |kind: u8, profile: &[u8], row: &[u8]| {
        png_of(&[
            (b"IHDR", &ihdr(kind)),
            (b"iCCP", profile),
            (b"IDAT", &idat(&[row])),
            (b"IEND", b""),
        ])
    };
    let clear = png(6, &big, &[0, 0, 0, 0]);
    let opaque = png(2, &big, &[9, 9, 9]);
    let kept = png(2, &small, &[9, 9, 9]);
    // A second iCCP, the large one, after a small one.
    let second = png_of(&[
        (b"IHDR", &ihdr(2)),
        (b"iCCP", &small),
        (b"iCCP", &big),
        (b"IDAT", &idat(&[&[9, 9, 9]])),
        (b"IEND", b""),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(
        dir.path(),
        None,
        &[
            ("clear.png", &clear),
            ("opaque.png", &opaque),
            ("kept.png", &kept),
            ("second.png", &second),
        ],
    );
    let book = read_book(&path).unwrap();
    let (got, allocated) =
        allocated_by(|| convert::images(&book, &path, &ConvertOptions::default()));
    let got = got.unwrap().images;
    assert!(allocated < 32 << 20, "{allocated} bytes");
    let white = image::load_from_memory(&got["clear.png"]).unwrap();
    assert_eq!(white.color(), image::ColorType::Rgb8);
    assert_eq!(white.to_rgb8().into_raw(), [255, 255, 255]);
    assert!(image::load_from_memory(&got["opaque.png"]).is_ok());
    assert_eq!(got["kept.png"], kept);
    assert!(image::load_from_memory(&got["second.png"]).is_ok());
}

#[test]
fn a_compressed_chunk_before_ihdr_or_between_idats_leaves_the_picture_out() {
    // A 4 × 2 RGB or RGBA picture (alpha 100) with an iCCP, zTXt or iTXt before IHDR, or
    // between two IDATs: the decoder refuses each, as libpng does, so all 12 are left out.
    let rows = |kind: u8| {
        let px: &[u8] = if kind == 6 {
            &[200, 0, 0, 100]
        } else {
            &[200, 0, 0]
        };
        idat(&[&px.repeat(4), &px.repeat(4)])
    };
    let mut files = Vec::new();
    for kind in [2u8, 6] {
        let ihdr = [
            &4u32.to_be_bytes()[..],
            &2u32.to_be_bytes(),
            &[8, kind, 0, 0, 0],
        ]
        .concat();
        let z = rows(kind);
        let (a, b) = z.split_at(z.len() / 2);
        for (extra, body) in [
            (b"iCCP", &b"p\0\0x\x9c\x03\0\0\0\0\x01"[..]),
            (b"zTXt", b"k\0\0x\x9c\x03\0\0\0\0\x01"),
            (b"iTXt", b"k\0\0\0\0\0v"),
        ] {
            let name = String::from_utf8_lossy(extra).into_owned();
            let before = png_of(&[
                (extra, body),
                (b"IHDR", &ihdr),
                (b"IDAT", &z),
                (b"IEND", b""),
            ]);
            let between = png_of(&[
                (b"IHDR", &ihdr),
                (b"IDAT", a),
                (extra, body),
                (b"IDAT", b),
                (b"IEND", b""),
            ]);
            files.push((format!("before_{name}_{kind}.png"), before));
            files.push((format!("between_{name}_{kind}.png"), between));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let named: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    let path = book_of(dir.path(), None, &named);
    let book = read_book(&path).unwrap();
    let got = convert::images(&book, &path, &ConvertOptions::default()).unwrap();
    let kept: Vec<&String> = got.images.keys().collect();
    assert!(kept.is_empty(), "{kept:?}");
    assert_eq!(files.len(), 12);
}

/// With originals embedded, a transparent picture over 1,920 px is drawn onto white at its own
/// size, not fitted.
#[test]
fn an_embedded_transparent_picture_over_1920_px_is_drawn_at_its_size() {
    let ihdr = [
        &1_921u32.to_be_bytes()[..],
        &4u32.to_be_bytes(),
        &[8, 6, 0, 0, 0],
    ]
    .concat();
    let row = [200, 0, 0, 100].repeat(1_921);
    let png = png_of(&[
        (b"IHDR", &ihdr),
        (b"IDAT", &idat(&[&row, &row, &row, &row])),
        (b"IEND", b""),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(dir.path(), None, &[("p.png", &png)]);
    let opts = ConvertOptions {
        embed_original_images: true,
        ..ConvertOptions::default()
    };
    let out = image::load_from_memory(&images_of(&path, &opts).unwrap().images["p.png"]).unwrap();
    assert_eq!((out.width(), out.height()), (1_921, 4));
    assert_eq!(out.color(), image::ColorType::Rgb8);
}

/// A `side` × `side` grey picture of 1 bit a pixel, its bits noise, with a tRNS making the 1s
/// (white) clear when `clear`: drawn onto white, the same picture.
fn one_bit_noise(side: u32, clear: bool) -> Vec<u8> {
    let mut seed = 7u32;
    let row_bytes = side.div_ceil(8) as usize;
    let rows: Vec<Vec<u8>> = (0..side)
        .map(|_| {
            (0..row_bytes)
                .map(|_| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    (seed >> 16) as u8
                })
                .collect()
        })
        .collect();
    let refs: Vec<&[u8]> = rows.iter().map(|r| &r[..]).collect();
    let ihdr = [
        &side.to_be_bytes()[..],
        &side.to_be_bytes(),
        &[1, 0, 0, 0, 0],
    ]
    .concat();
    let mut chunks: Vec<(&[u8], &[u8])> = vec![(b"IHDR", &ihdr)];
    if clear {
        chunks.push((b"tRNS", &[0, 1]));
    }
    let data = idat(&refs);
    chunks.extend([(&b"IDAT"[..], &data[..]), (b"IEND", b"")]);
    png_of(&chunks)
}

#[test]
fn a_transparent_picture_over_1920_px_costs_what_an_opaque_one_does() {
    // 3,000 × 3,000 of 1-bit noise, 1.1 MB: drawn onto white, it is fitted as it is, not
    // written whole first (which took seven times as long in a release build).
    let time = |png: &[u8]| {
        let dir = tempfile::tempdir().unwrap();
        let path = book_of(dir.path(), None, &[("p.png", png)]);
        let book = read_book(&path).unwrap();
        let start = std::time::Instant::now();
        let got = convert::images(&book, &path, &ConvertOptions::default()).unwrap();
        let took = start.elapsed();
        let out = image::load_from_memory(&got.images["p.png"]).unwrap();
        assert_eq!((out.width(), out.height()), (1920, 1920));
        (took, out)
    };
    let clear = one_bit_noise(3_000, true);
    assert!(clear.len() > 1_100_000, "{}", clear.len());
    let (opaque, _) = time(&one_bit_noise(3_000, false));
    let (drawn, out) = time(&clear);
    assert!(out.color().has_color() || out.color() == image::ColorType::L8);
    assert!(
        drawn < 2 * opaque + std::time::Duration::from_millis(500),
        "drawn {drawn:?}, opaque {opaque:?}"
    );
}

#[test]
fn a_gif_becomes_an_rgb_png_drawn_onto_white() {
    // A clear pixel and a red one: kfxgen's GIF is a palette PNG whose clear colour it mixes
    // with white, so it shows white; the port's PNG is RGB with the same pixels. An opaque GIF
    // is RGB too, so it is not decoded again to look for transparent pixels.
    let frame = image::RgbaImage::from_fn(2, 1, |x, _| {
        if x == 0 {
            [0, 0, 0, 0].into()
        } else {
            [200, 0, 0, 255].into()
        }
    });
    let clear = encode(&DynamicImage::ImageRgba8(frame), ImageFormat::Gif);
    let opaque = encode(&picture(3, 2), ImageFormat::Gif);
    let dir = tempfile::tempdir().unwrap();
    let path = book_of(
        dir.path(),
        None,
        &[("clear.gif", &clear), ("opaque.gif", &opaque)],
    );
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    let out = image::load_from_memory(&got.images["clear.gif"]).unwrap();
    assert_eq!(out.color(), image::ColorType::Rgb8);
    assert_eq!(out.as_bytes(), [255, 255, 255, 200, 0, 0]);
    assert_eq!(got.images["opaque.gif"][25], 2);
}

/// A JPEG of one white pixel padded with comments to exactly `len` bytes.
fn padded_jpeg(len: usize) -> Vec<u8> {
    let mut one = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::jpeg::JpegEncoder::new(&mut one),
        &[255, 255, 255],
        1,
        1,
        image::ExtendedColorType::Rgb8,
    )
    .unwrap();
    let mut out = one[..2].to_vec();
    let mut left = len - one.len();
    while left > 0 {
        // A comment segment is 4 bytes and at most 65,533 of text; never leave 1 to 3 over.
        let n = (left - 4).min(65_533);
        let n = if left - 4 - n > 0 && left - 4 - n < 4 {
            n - 4
        } else {
            n
        };
        out.extend([0xFF, 0xFE]);
        out.extend(u16::try_from(n + 2).unwrap().to_be_bytes());
        out.resize(out.len() + n, b'x');
        left -= n + 4;
    }
    out.extend(&one[2..]);
    assert_eq!(out.len(), len);
    out
}

/// The pictures a book keeps count together against `MAX_BOOK_IMAGE_BYTES`: pictures of 1 MiB
/// (kept as they are) to the limit are kept, one more is refused, named.
#[test]
fn a_book_whose_pictures_pass_the_byte_limit_together_is_refused() {
    let jpeg = padded_jpeg(1 << 20);
    let n = usize::try_from(deckle_limits::MAX_BOOK_IMAGE_BYTES).unwrap() >> 20;
    let names: Vec<String> = (0..=n).map(|i| format!("p{i:03}.jpg")).collect();
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &[u8])> = names[..n].iter().map(|h| (h.as_str(), &jpeg[..])).collect();
    let path = book_of(dir.path(), None, &files);
    let got = images_of(&path, &ConvertOptions::default()).unwrap();
    assert_eq!(got.images.len(), n);
    drop(got);
    let files: Vec<(&str, &[u8])> = names.iter().map(|h| (h.as_str(), &jpeg[..])).collect();
    let path = book_of(dir.path(), None, &files);
    match images_of(&path, &ConvertOptions::default()) {
        Err(Error::TooLarge { what }) => assert_eq!(
            what,
            format!(
                "{}: this book's pictures come to more than {} MiB together",
                names[n],
                deckle_limits::MAX_BOOK_IMAGE_BYTES >> 20
            )
        ),
        other => panic!("{:?}", other.map(|i| i.images.len())),
    }
}

/// The chapters' texts of a converted book's model.
fn chapter_texts(model: &deckle_kfxgen::load::Model) -> Vec<String> {
    let args = dict(&model.args);
    (args["chapters"].as_list().unwrap().iter())
        .map(|ch| dict(ch)["text"].as_str().unwrap().to_owned())
        .collect()
}

/// A picture sized and shifted in ex is sized and shifted in em, 0.44em to the ex, as kfxgen
/// 3b4340d writes it (`ex_as_em`; its `test_svg_drawn_size.py` values, and Python's for the
/// rest). Before, an ex size was no size and an ex shift no shift.
#[test]
fn a_picture_sized_in_ex_is_sized_in_em() {
    assert_eq!(convert::ex_as_em("2.471ex"), "1.0872em");
    assert_eq!(convert::ex_as_em("-0.025ex"), "-0.011em");
    assert_eq!(convert::ex_as_em(".5ex"), "0.22em");
    assert_eq!(convert::ex_as_em("10EX"), "4.4em");
    for kept in [
        "1.5em",
        "3px",
        "auto",
        "1.2.3ex",
        "",
        "1.ex",
        "2e1ex",
        "2\u{2003}ex",
    ] {
        assert_eq!(convert::ex_as_em(kept), kept);
    }
    // `\d` takes any script's digits, `\s` any white space, U+001C too.
    assert_eq!(convert::ex_as_em("\u{661}ex"), "0.44em");
    assert_eq!(convert::ex_as_em("\u{661}.\u{665}ex"), "0.66em");
    assert_eq!(convert::ex_as_em("\u{2003}2ex\u{2003}"), "0.88em");
    assert_eq!(convert::ex_as_em("2ex\u{1c}"), "0.88em");
    // Rounded to four places, a tiny one keeps its sign.
    assert_eq!(convert::ex_as_em("-0.0001ex"), "-0em");
    assert_eq!(convert::ex_as_em("0.00005ex"), "0em");
    // 400 digits read as infinity: no number, so as it is. 1e307 is written out whole.
    let huge = format!("{}ex", "9".repeat(400));
    assert_eq!(convert::ex_as_em(&huge), huge);
    let big = format!("1{}ex", "0".repeat(307));
    let big = convert::ex_as_em(&big);
    assert_eq!(big.len(), 309);
    assert!(big.starts_with("43999999999999998886406552067604189040718445828546"));
    assert!(big.ends_with("em"));

    let dir = tempfile::tempdir().unwrap();
    let png = encode(&picture(20, 26), ImageFormat::Png);
    let path = dir.path().join("book.epub");
    let body = r#"<p>Let <img src="a.png" alt="d" style="width:2.471ex; height:1.595ex"/> be.</p><p>A <img src="b.png" alt="f" style="height:4.588ex; vertical-align:-1.552ex"/> fraction.</p><div><img src="c.png" alt="block" style="height:10ex"/></div><p><img src="d.png" alt="neg" style="width:-2ex"/></p>"#;
    let items: String = ["a", "b", "c", "d"]
        .iter()
        .map(|n| format!(r#"<item id="{n}" href="{n}.png" media-type="image/png"/>"#))
        .collect();
    let files: Vec<(&str, &[u8])> = ["a.png", "b.png", "c.png", "d.png"]
        .iter()
        .map(|n| (*n, &png[..]))
        .collect();
    write_epub(&path, "", &items, body, &files);
    let mut warnings = Vec::new();
    let model = convert::convert_into(&path, &ConvertOptions::default(), &mut warnings).unwrap();
    let text = chapter_texts(&model).concat();
    for token in [
        "\0IMG\x01a.png\x01d\x01w=1.0872em\x01\x01h=0.7018em\0",
        "\0IMG\x01b.png\x01f\x01h=2.0187em\x01\x01h=2.0187em;va=-0.6829em\0",
        "\0IMG\x01c.png\x01block\x01h=4.4em\x01\x01h=4.4em\0",
        // A negative width is no size: `_img_size` takes no sign.
        "\0IMG\x01d.png\x01neg\0",
    ] {
        assert!(text.contains(token), "{token:?} not in {text:?}");
    }
}

/// A PNG whose header claims 10,001 × 10,000 pixels, which refuses the book.
fn png_claiming_100_megapixels() -> Vec<u8> {
    let mut png = encode(&picture(8, 8), ImageFormat::Png);
    png[16..20].copy_from_slice(&10_001u32.to_be_bytes());
    png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
    fix_png_crc(&mut png, 8);
    png
}

/// kfxgen 3b4340d reads the pictures after the chapters: a book whose chapters are refused
/// and whose picture is too large is refused for the chapters (math, here), not the picture.
#[test]
fn a_chapter_refusal_wins_over_a_picture_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let png = png_claiming_100_megapixels();
    let items = r#"<item id="p" href="p.png" media-type="image/png"/>"#;
    let body = r#"<p><img src="p.png" alt=""/></p><p>x <math xmlns="http://www.w3.org/1998/Math/MathML"><mi>y</mi></math></p>"#;
    write_epub(&path, "", items, body, &[("p.png", &png)]);
    let mut warnings = Vec::new();
    match convert::convert_into(&path, &ConvertOptions::default(), &mut warnings) {
        Err(Error::Unsupported { feature, file }) => {
            assert_eq!((feature, file.as_str()), ("math", "c.xhtml"));
        }
        other => panic!("{:?}", other.map(drop)),
    }
    // Without the math the picture refuses it.
    let body = r#"<p><img src="p.png" alt=""/></p>"#;
    write_epub(&path, "", items, body, &[("p.png", &png)]);
    match convert::convert_into(&path, &ConvertOptions::default(), &mut Vec::new()) {
        Err(Error::TooLarge { what }) => assert!(what.contains("p.png"), "{what}"),
        other => panic!("{:?}", other.map(drop)),
    }
    // An SVG is still refused before the chapters (DIVERGENCES.md).
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4"/></svg>"#;
    let items = r#"<item id="p" href="p.svg" media-type="image/svg+xml"/>"#;
    let body = r#"<p><img src="p.svg" alt=""/></p><p>x <math xmlns="http://www.w3.org/1998/Math/MathML"><mi>y</mi></math></p>"#;
    write_epub(&path, "", items, body, &[("p.svg", svg)]);
    match convert::convert_into(&path, &ConvertOptions::default(), &mut Vec::new()) {
        Err(Error::Unsupported { feature, .. }) => assert_eq!(feature, "SVG pictures"),
        other => panic!("{:?}", other.map(drop)),
    }
}

/// kfxgen 3b4340d's order of warnings: the cover's, said finding it, before the chapters';
/// the pictures' after them (here after the audio and video one, said once the chapters are
/// read).
#[test]
fn picture_warnings_follow_the_chapters_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let png = encode(&picture(8, 8), ImageFormat::Png);
    let words = b"just some words, not a picture at all, long enough to be over a hundred bytes as a cover candidate must be";
    let items = r#"<item id="cov" href="cover.png" media-type="image/png"/><item id="p" href="p.png" media-type="image/png"/><item id="t" href="text.png" media-type="image/png"/>"#;
    let meta = r#"<meta name="cover" content="cov"/>"#;
    // Calibre keeps only the manifest files something uses.
    let body = r#"<p><img src="p.png" alt=""/><img src="text.png" alt=""/></p><video src="v.mp4">A clip.</video>"#;
    let files: [(&str, &[u8]); 3] = [("cover.png", words), ("p.png", &png), ("text.png", words)];
    write_epub(&path, meta, items, body, &files);
    let mut warnings = Vec::new();
    convert::convert_into(&path, &ConvertOptions::default(), &mut warnings).unwrap();
    let at = |what: &str| {
        (warnings.iter().position(|w| w.contains(what)))
            .unwrap_or_else(|| panic!("{what}: {warnings:?}"))
    };
    let candidate = at("Skipping cover candidate \"cover.png\"");
    let media = at("Left out, since kfxgen writes no audio or video");
    let picture = at("Skipping image \"text.png\"");
    assert!(candidate < media && media < picture, "{warnings:?}");
}
