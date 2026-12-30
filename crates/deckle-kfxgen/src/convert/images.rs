// SPDX-License-Identifier: GPL-3.0-only
//! The book's pictures and its cover as kfxgen hands them to `generate_full_book`:
//! `extract_cover_image`, `_get_cover_image_data`, `extract_images_from_oeb` and
//! `_check_and_optimize` (`converter.py`), and `cmyk_to_rgb`, `optimize_images`,
//! `optimize_image`, `gif_to_png`, `flatten_transparent`, `decodes` and their header readers
//! (`image_optimize.py`), at kfxgen `3641f3d`. calibre's `scale_image`, `fit_image` and
//! `blend_image` (`utils/img.py`, `calibre/__init__.py`) are ported where kfxgen calls them, with
//! the size Qt's `QImage::scaled` then gives and the arithmetic Qt blends with (`NOTICE`).
//!
//! A JPEG or PNG within 1,920 px and 1 MiB keeps its bytes. A GIF becomes a PNG, a CMYK JPEG an
//! RGB one, a PNG with transparent pixels is drawn onto white, and a picture over either cap is
//! re-encoded, fitted into 1,920 px when its size is the problem. kfxgen's `KFXGEN_IMAGE_*`
//! environment variables are not read: their defaults are the constants here. An SVG, as a file
//! of the manifest or drawn with shapes in a page, is refused: kfxgen draws it with Qt, which
//! this port does not.
//!
//! So what only SVG drawing needs is left out: `display_dims` (only an SVG drawn larger than
//! it shows fills it, so the caller writes `{}`), `_pictures_in_table_cells` (it picks the
//! scale an SVG is drawn at) and the sha1 of `_svg_picture_href`. [`images`] and [`Images`]
//! are public for the integration tests.
//!
//! Hostile input: a picture is only ever read from the archive, by its manifest href, through
//! [`EpubReader`]'s limits; no path from the book reaches the file system. Every decode goes
//! through [`Pictures::decode`], which reads the size the header states and refuses a picture
//! over [`MAX_IMAGE_PIXELS`] before anything is decoded (a GIF's first frame counted too, as
//! it is decoded at its own size), and charges its size to the book's [`MAX_BOOK_IMAGE_PIXELS`]
//! (every decode: a CMYK JPEG, and a PNG with an alpha channel or a tRNS, is decoded twice). It
//! keeps `image`'s allocation limit (512 MiB), less 8 bytes a pixel for a JPEG, whose decoder
//! allocates coefficient planes outside it. A PNG whose file is too short to hold the rows its
//! header states is left out before it is decoded; its compressed iCCP, zTXt and iTXt chunks are
//! taken out of the copy that is decoded ([`png_for_decoding`]). A picture that does not decode
//! is left out with a warning, as kfxgen leaves out one Qt can't read. Pictures are read,
//! converted and dropped one at a time; only the results are kept, and they are counted against
//! [`MAX_BOOK_IMAGE_BYTES`] together.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use deckle_kfx::epub_zip::{EpubReader, InspectError};
use deckle_limits::{MAX_BOOK_IMAGE_BYTES, MAX_BOOK_IMAGE_PIXELS, MAX_IMAGE_PIXELS};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageError, ImageFormat, ImageReader, Limits};

use super::pictures::svg_draws_shapes_only;
use super::{ConvertOptions, Error, cut, warn};
use crate::book::{self, Book};
use crate::epub::package::unquote;
use crate::epub::{Item, Oeb, data_is_bytes};

/// `DEFAULT_MAX_DIM`: the longest side a picture keeps.
const MAX_DIM: u32 = 1920;
/// `DEFAULT_MAX_BYTES`: the most bytes a picture keeps without being re-encoded.
const MAX_BYTES: usize = 1024 * 1024;
/// `DEFAULT_JPEG_QUALITY`.
const JPEG_QUALITY: u8 = 85;

const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// `GIF_SIGNATURES`.
const GIF_SIGNATURES: [&[u8]; 2] = [b"GIF87a", b"GIF89a"];
/// `_SOF_MARKERS`: the JPEG frame headers that state a size.
const SOF_MARKERS: [u8; 13] = [
    0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF,
];

/// `generate_full_book`'s `cover_image` and `images`, and kfxgen's warnings about the pictures
/// it left out or kept as they were.
#[derive(Debug, Default)]
pub struct Images {
    pub cover: Option<Vec<u8>>,
    /// Where the cover was found, even when its picture is left out: chapter assembly skips a
    /// page that only shows it.
    pub cover_href: Option<String>,
    /// Manifest href → bytes, a JPEG or a PNG each.
    pub images: BTreeMap<String, Vec<u8>>,
    pub warnings: Vec<String>,
}

/// The cover and pictures of `book`, read from the EPUB at `path`: [`find_cover`], then
/// [`Cover::pictures`], with nothing between them.
pub fn images(book: &Book, path: &Path, opts: &ConvertOptions) -> Result<Images, Error> {
    find_cover(book, path, opts)?.pictures(book)
}

/// The first half of the pictures step, which kfxgen (3b4340d) runs before the chapters: the
/// cover found, its bytes read, its warnings said (`extract_cover_image`). The rest, run after
/// the chapters, is [`Cover::pictures`].
pub(crate) struct Cover {
    p: Pictures,
    /// The cover's bytes as the book holds them, and where they were found.
    found: Option<(Vec<u8>, String)>,
}

/// The cover of `book`, read from the EPUB at `path`, a book holding an SVG picture refused
/// first ([`refuse_svg`]; kfxgen draws it with the pictures, after the chapters).
pub(crate) fn find_cover(book: &Book, path: &Path, opts: &ConvertOptions) -> Result<Cover, Error> {
    refuse_svg(book)?;
    let zip = EpubReader::open(path).map_err(read_error)?;
    let mut p = Pictures {
        zip,
        embed_original: opts.embed_original_images,
        pixels: 0,
        kept: 0,
        warnings: Vec::new(),
    };
    let found = p.cover_image(&book.oeb)?;
    Ok(Cover { p, found })
}

impl Cover {
    /// Where the cover was found, even when its picture is left out later.
    pub(crate) fn href(&self) -> Option<&str> {
        self.found.as_ref().map(|(_, href)| href.as_str())
    }

    /// The warnings said finding the cover, taken out.
    pub(crate) fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.p.warnings)
    }

    /// The book's pictures and the cover's own picture (`convert_oeb_to_kfx` :10568–10584,
    /// `extract_images_from_oeb` to `_check_and_optimize`). The cover's copy among the pictures
    /// is the cover's own result, so their bytes are equal, as the generator needs to show it
    /// from the cover's resource.
    pub(crate) fn pictures(self, book: &Book) -> Result<Images, Error> {
        let Cover {
            mut p,
            found: cover,
        } = self;
        let cover_result = match &cover {
            Some((data, href)) => {
                let out = p.finish(data.clone(), href)?;
                p.keep(&out, href)?;
                if out.is_none() {
                    p.warn(format!(
                        "  Skipping the cover {:?}: it can't be decoded",
                        cut(href)
                    ));
                }
                out
            }
            None => None,
        };

        let mut images = BTreeMap::new();
        for item in &book.oeb.manifest {
            crate::cancel::check_now()?;
            if !item.media_type.to_lowercase().contains("image") {
                continue;
            }
            let Some(data) = p.bytes_of(item)? else {
                continue;
            };
            let href = &item.href;
            let data = if is_jpeg_or_png(&data) {
                data
            } else {
                let converted = if GIF_SIGNATURES.contains(&data.get(..6).unwrap_or(&[])) {
                    p.gif_to_png(&data, href)?
                } else {
                    None
                };
                let Some(png) = converted else {
                    p.warn(format!(
                        "  Skipping image {:?}: unsupported format (magic bytes {}); only JPEG \
                     and PNG are emitted as KFX resources",
                        cut(href),
                        hex4(&data)
                    ));
                    continue;
                };
                png
            };
            let out = match &cover {
                Some((raw, _)) if *raw == data => cover_result.clone(),
                _ => p.finish(data, href)?,
            };
            p.keep(&out, href)?;
            match out {
                Some(out) => {
                    images.insert(href.clone(), out);
                }
                None => p.warn(format!(
                    "  Skipping image {:?}: it can't be decoded",
                    cut(href)
                )),
            }
        }
        Ok(Images {
            cover: cover_result,
            cover_href: cover.map(|(_, href)| href),
            images,
            warnings: p.warnings,
        })
    }
}

/// An SVG kfxgen would draw as a picture, refused: a manifest SVG file
/// (`extract_images_from_oeb`'s `svg_to_png`) or an `<svg>` in a spine page drawn only with
/// shapes, not inside another `<svg>`, in a page that is not itself an SVG
/// (`_inline_svg_pictures`), whether or not the text shows it.
fn refuse_svg(book: &Book) -> Result<(), Error> {
    let refused = |file: &str| Error::Unsupported {
        feature: "SVG pictures",
        file: file.to_owned(),
    };
    if let Some(item) =
        (book.oeb.manifest.iter()).find(|i| i.media_type.to_lowercase() == "image/svg+xml")
    {
        return Err(refused(&item.href));
    }
    for file in &book.files {
        let dom = &file.dom;
        if dom.tag(dom.root()) == "svg" {
            continue;
        }
        let drawn = dom.descendants().any(|n| {
            dom.tag(n) == "svg"
                && !dom.parent(n).is_some_and(|p| dom.tag(p) == "svg")
                && svg_draws_shapes_only(dom, n)
        });
        if drawn {
            return Err(refused(&file.href));
        }
    }
    Ok(())
}

fn read_error(e: InspectError) -> Error {
    Error::from(book::Error::from(e))
}

fn is_jpeg_or_png(data: &[u8]) -> bool {
    data.starts_with(b"\xff\xd8\xff") || data.starts_with(b"\x89PNG")
}

/// `bytes(data[:4]).hex()`.
fn hex4(data: &[u8]) -> String {
    data.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// The archive the pictures are read from, and what kfxgen logs about them.
struct Pictures {
    zip: EpubReader,
    /// `kfxgen_embed_original_images`.
    embed_original: bool,
    /// The pixels decoded so far, against [`MAX_BOOK_IMAGE_PIXELS`].
    pixels: u64,
    /// The bytes of the pictures kept so far, against [`MAX_BOOK_IMAGE_BYTES`].
    kept: u64,
    warnings: Vec<String>,
}

impl Pictures {
    fn warn(&mut self, w: String) {
        warn(&mut self.warnings, w);
    }

    /// Counts the picture `out` kept for `href` against [`MAX_BOOK_IMAGE_BYTES`]: the model
    /// holds it, and the KFX a copy.
    fn keep(&mut self, out: &Option<Vec<u8>>, href: &str) -> Result<(), Error> {
        let len = out.as_ref().map_or(0, Vec::len) as u64;
        self.kept = self.kept.saturating_add(len);
        if self.kept > MAX_BOOK_IMAGE_BYTES {
            return Err(Error::TooLarge {
                what: format!(
                    "{href}: this book's pictures come to more than {} MiB together",
                    MAX_BOOK_IMAGE_BYTES / (1024 * 1024)
                ),
            });
        }
        Ok(())
    }

    /// `item.data` when Calibre gives it as bytes and it has some: the archive file the
    /// manifest href names, None when there is none.
    fn bytes_of(&mut self, item: &Item) -> Result<Option<Vec<u8>>, Error> {
        if !data_is_bytes(&item.media_type.to_lowercase()) {
            return Ok(None);
        }
        match self.zip.read_bytes(&unquote(&item.href)) {
            Ok(data) => Ok(Some(data).filter(|d| !d.is_empty())),
            Err(InspectError::MissingFile(_)) => Ok(None),
            Err(e) => Err(read_error(e)),
        }
    }

    /// `extract_cover_image`: the cover's bytes and href, from the metadata's cover (as a
    /// manifest id, then as an href), else the guide's cover, else the first manifest picture
    /// with "cover" in its id or href. Calibre's manifest is a set, so which of several such
    /// pictures kfxgen takes last varies from run to run; here it is the first by href.
    fn cover_image(&mut self, oeb: &Oeb) -> Result<Option<(Vec<u8>, String)>, Error> {
        let by_href = |href: &str| oeb.manifest.iter().find(|i| i.href == href);
        if let Some(cover_id) = oeb.metadata.cover.first() {
            for item in oeb.manifest.iter().filter(|i| i.id == *cover_id) {
                if item.media_type.contains("image")
                    && let Some(data) = self.cover_data(item)?
                {
                    return Ok(Some((data, item.href.clone())));
                }
            }
            if let Some(item) = by_href(cover_id)
                && let Some(data) = self.cover_data(item)?
            {
                return Ok(Some((data, item.href.clone())));
            }
        }
        for g in &oeb.guide {
            let kind = g.kind.to_lowercase();
            if (kind == "cover" || kind == "other.ms-coverimage-standard")
                && let Some(item) = by_href(&g.href)
                && let Some(data) = self.cover_data(item)?
            {
                return Ok(Some((data, g.href.clone())));
            }
        }
        for item in &oeb.manifest {
            let id = item.id.to_lowercase();
            let href = item.href.to_lowercase();
            if item.media_type.to_lowercase().contains("image")
                && (id.contains("cover") || href.contains("cover"))
                && let Some(data) = self.cover_data(item)?
            {
                return Ok(Some((data, item.href.clone())));
            }
        }
        Ok(None)
    }

    /// `_get_cover_image_data`: a JPEG or a PNG of more than 100 bytes, by its first bytes.
    fn cover_data(&mut self, item: &Item) -> Result<Option<Vec<u8>>, Error> {
        let Some(data) = self.bytes_of(item)?.filter(|d| d.len() > 100) else {
            return Ok(None);
        };
        if !is_jpeg_or_png(&data) {
            self.warn(format!(
                "  Skipping cover candidate {:?}: unsupported format (magic bytes {}); only \
                 JPEG and PNG are accepted as cover images",
                cut(&item.href),
                hex4(&data)
            ));
            return Ok(None);
        }
        Ok(Some(data))
    }

    /// `image_from_data`: `data` decoded, None when `image` can't read it. The size the
    /// headers state is checked first: a picture over [`MAX_IMAGE_PIXELS`], one that takes
    /// the book's decodes past [`MAX_BOOK_IMAGE_PIXELS`], or one that needs more than `image`'s
    /// allocation limit, refuses the book.
    fn decode(&mut self, data: &[u8], href: &str) -> Result<Option<DynamicImage>, Error> {
        let stripped = png_for_decoding(data);
        let data: &[u8] = &stripped;
        let reader = || {
            ImageReader::new(Cursor::new(data))
                .with_guessed_format()
                .map_err(ImageError::IoError)
        };
        let Ok(format) = reader().map(|r| r.format()) else {
            return Ok(None);
        };
        let Ok((w, h)) = reader().and_then(|r| r.into_dimensions()) else {
            return Ok(None);
        };
        let mut pixels = u64::from(w) * u64::from(h);
        if format == Some(ImageFormat::Gif) {
            // `image` decodes a GIF's first frame at the frame's own size, which may be past
            // the screen's; one with no frame doesn't decode.
            let Some((fw, fh)) = gif_frame_size(data) else {
                return Ok(None);
            };
            pixels = pixels.max(u64::from(fw) * u64::from(fh));
        }
        if pixels > MAX_IMAGE_PIXELS {
            return Err(Error::TooLarge {
                what: format!(
                    "{href}: this picture is larger than {} megapixels",
                    MAX_IMAGE_PIXELS / 1_000_000
                ),
            });
        }
        // Charged before the decode it pays for.
        self.pixels = self.pixels.saturating_add(pixels);
        if self.pixels > MAX_BOOK_IMAGE_PIXELS {
            return Err(Error::TooLarge {
                what: format!(
                    "{href}: this book's pictures are larger than {} megapixels together",
                    MAX_BOOK_IMAGE_PIXELS / 1_000_000
                ),
            });
        }
        if format == Some(ImageFormat::Png)
            && (png_cannot_hold(data, pixels) || png_palette_unreadable(data))
        {
            return Ok(None);
        }
        let mut limits = Limits::default();
        if format == Some(ImageFormat::Png) && data.get(24) == Some(&16) {
            // A 16-bit picture drawn onto white has its 8-bit copy, 3 bytes a pixel, made while
            // it is held.
            limits.max_alloc = limits
                .max_alloc
                .map(|m| m.saturating_sub(pixels.saturating_mul(3)));
        }
        if format == Some(ImageFormat::Jpeg) {
            // zune-jpeg keeps a plane of 2-byte coefficients for each of up to 4 components
            // (a progressive JPEG, or a first scan naming fewer components than the frame)
            // outside `image`'s count, so they are taken off its allocation limit.
            limits.max_alloc = limits
                .max_alloc
                .map(|m| m.saturating_sub(pixels.saturating_mul(8)));
        }
        let decoded = reader().and_then(|mut r| {
            r.limits(limits);
            r.decode()
        });
        match decoded {
            Ok(img) => Ok(Some(img)),
            Err(ImageError::Limits(_)) => Err(Error::TooLarge {
                what: format!("{href}: this picture needs more memory to decode than allowed"),
            }),
            Err(_) => Ok(None),
        }
    }

    /// `gif_to_png`: the GIF as a PNG at its own size (its first frame on its logical screen,
    /// as Qt reads it), or None, with a warning, when it can't be.
    fn gif_to_png(&mut self, data: &[u8], href: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some((w, h)) = read_image_size(data) else {
            self.warn("  GIF has unreadable dimensions; leaving it unconverted".to_owned());
            return Ok(None);
        };
        let Some(img) = self.decode(data, href)? else {
            self.warn("  GIF to PNG failed (it can't be decoded); skipping the image".to_owned());
            return Ok(None);
        };
        // A GIF reads as RGBA, its alphas 0 or 255. kfxgen's PNG is a palette whose clear colour
        // `flatten_transparent` then mixes with white; drawn onto white here, the pixels are the
        // same, and the RGB PNG is not decoded again to look for transparent pixels.
        let img = match img {
            DynamicImage::ImageRgba8(b) => {
                let (bw, bh) = b.dimensions();
                // Its length is bw × bh × 3.
                let Some(rgb) = image::RgbImage::from_raw(bw, bh, draw_8(b.into_raw(), 3)) else {
                    return Ok(None);
                };
                DynamicImage::ImageRgb8(rgb)
            }
            img => img,
        };
        match scale_image(img, w, h, true) {
            Ok((_, png)) => Ok(Some(png)),
            Err(e) => {
                self.warn(format!("  GIF to PNG failed ({e}); skipping the image"));
                Ok(None)
            }
        }
    }

    /// `cmyk_to_rgb`, `flatten_transparent`, then `_check_and_optimize`, for one picture: its
    /// bytes for the book, or None when it doesn't decode.
    fn finish(&mut self, data: Vec<u8>, href: &str) -> Result<Option<Vec<u8>>, Error> {
        let data = self.cmyk_to_rgb(data, href)?;
        let data = match self.flatten_transparent(data, href)? {
            Flat::Kept(data) => data,
            Flat::Fitted(out) => return Ok(Some(out)),
        };
        if self.embed_original {
            // `_drop_undecodable`.
            return Ok(self.decode(&data, href)?.map(|_| data));
        }
        self.optimize_image(data, href)
    }

    /// `cmyk_to_rgb`'s `convert`: a JPEG of four components re-encoded as RGB, as Previewer
    /// writes it; kept as it is when that can't be done.
    fn cmyk_to_rgb(&mut self, data: Vec<u8>, href: &str) -> Result<Vec<u8>, Error> {
        if jpeg_components(&data) != Some(4) {
            return Ok(data);
        }
        let Some(img) = self.decode(&data, href)? else {
            self.warn("  CMYK picture kept as it is: it can't be decoded".to_owned());
            return Ok(data);
        };
        match encode(&img, false) {
            Ok(out) => Ok(out),
            Err(e) => {
                self.warn(format!("  CMYK picture kept as it is: {e}"));
                Ok(data)
            }
        }
    }

    /// `flatten_transparent`'s `convert` (kfxgen 2c1e339): a PNG with transparent pixels drawn
    /// onto white and kept a PNG. A palette PNG has its alphas mixed into its palette and its
    /// tRNS dropped, byte for byte as kfxgen rebuilds the chunks. One with an alpha channel or a
    /// tRNS is decoded and, when a pixel is not opaque, drawn onto white with Qt's arithmetic
    /// ([`onto_white`]) and written again: kfxgen's pixels, colour type and bit depth, the
    /// encoder's bytes. Anything else, or a picture that can't be drawn, is kept as it is.
    ///
    /// A drawn picture over 1,920 px, originals not embedded, is fitted here and done
    /// ([`Flat::Fitted`]): `_check_and_optimize` would fit it next from the PNG written here,
    /// whose pixels are the drawn ones, so it is not written whole and decoded again.
    fn flatten_transparent(&mut self, data: Vec<u8>, href: &str) -> Result<Flat, Error> {
        if !data.starts_with(PNG_SIG) || data.len() < 26 {
            return Ok(Flat::Kept(data));
        }
        let Some(chunks) = png_chunks(&data) else {
            return Ok(Flat::Kept(data));
        };
        // The IHDR's colour type when IHDR comes first, as kfxgen reads it.
        let kind = data[25];
        if kind == 3 {
            return Ok(Flat::Kept(flatten_palette(&chunks).unwrap_or(data)));
        }
        if !matches!(kind, 4 | 6) && !chunks.iter().any(|&(k, _)| k == b"tRNS") {
            return Ok(Flat::Kept(data));
        }
        let Some(img) = self.decode(&data, href)? else {
            self.warn("  transparent picture kept as it is: it can't be decoded".to_owned());
            return Ok(Flat::Kept(data));
        };
        let Some(flat) = onto_white(img) else {
            return Ok(Flat::Kept(data));
        };
        let (w, h) = (flat.width(), flat.height());
        let fitted = fit_image(w, h, MAX_DIM, MAX_DIM).map(|(fw, fh)| qt_keep_aspect(w, h, fw, fh));
        // One fitted to no size is written whole, and kept so by `optimize_image`, as in kfxgen.
        if !self.embed_original && fitted.is_some_and(|(fw, fh)| fw > 0 && fh > 0) {
            return match re_encode(flat, MAX_DIM, MAX_DIM, true) {
                Ok(out) => Ok(Flat::Fitted(out)),
                Err(e) => {
                    self.warn(format!("  transparent picture kept as it is: {e}"));
                    Ok(Flat::Kept(data))
                }
            };
        }
        match encode(&flat, true) {
            Ok(out) => Ok(Flat::Kept(out)),
            Err(e) => {
                self.warn(format!("  transparent picture kept as it is: {e}"));
                Ok(Flat::Kept(data))
            }
        }
    }

    /// `optimize_image`: `data` as it is when within both caps and it decodes; else fitted
    /// into 1,920 px when over it, or re-encoded at its size when only too heavy, and kept as
    /// it was when that re-encode is not smaller. None when it doesn't decode.
    ///
    /// A re-encoded PNG with no alpha is the smaller of it and a JPEG. kfxgen also tries a
    /// palette PNG for a palette source; that is not ported (`DIVERGENCES.md`).
    fn optimize_image(&mut self, data: Vec<u8>, href: &str) -> Result<Option<Vec<u8>>, Error> {
        let size = read_image_size(&data);
        let Some((w, h)) = size.filter(|&(w, h)| w.max(h) > MAX_DIM || data.len() > MAX_BYTES)
        else {
            return Ok(self.decode(&data, href)?.map(|_| data));
        };
        let over_dim = w.max(h) > MAX_DIM;
        let (bw, bh) = if over_dim { (MAX_DIM, MAX_DIM) } else { (w, h) };
        let is_png = data.starts_with(PNG_SIG);
        let Some(img) = self.decode(&data, href)? else {
            return Ok(None);
        };
        let out = match re_encode(img, bw, bh, is_png) {
            Ok(out) => out,
            Err(e) => {
                self.warn(format!("  image optimize failed ({e}); keeping original"));
                return Ok(Some(data));
            }
        };
        // Over the cap, the fitted one even if it grew; re-encoded for its bytes, never larger.
        if out.len() >= data.len() && !over_dim {
            return Ok(Some(data));
        }
        Ok(Some(out))
    }
}

/// What `flatten_transparent` hands on: bytes for `_check_and_optimize`, or a picture it has
/// already fitted.
enum Flat {
    Kept(Vec<u8>),
    Fitted(Vec<u8>),
}

/// `optimize_image`'s re-encode: `scale_image` into the box, then, for a PNG of colour type grey
/// or RGB with no `tRNS` anywhere in its bytes (as kfxgen tests it), the smaller of it and a
/// JPEG.
fn re_encode(img: DynamicImage, bw: u32, bh: u32, is_png: bool) -> Result<Vec<u8>, String> {
    let (img, mut out) = scale_image(img, bw, bh, is_png)?;
    if is_png
        && matches!(out.get(25), Some(0 | 2))
        && !out.windows(4).any(|w| w == b"tRNS")
        && let Ok(jpeg) = encode(&img, false)
        && jpeg.len() < out.len()
    {
        out = jpeg;
    }
    Ok(out)
}

/// calibre's `scale_image(data, width, height, as_png=…)` from the decoded picture: fitted
/// into the box when it is larger (`fit_image`, then `QImage::scaled`), as a PNG or a JPEG at
/// quality 85. The fitted picture comes back too, for the JPEG `optimize_image` compares.
fn scale_image(
    img: DynamicImage,
    box_w: u32,
    box_h: u32,
    as_png: bool,
) -> Result<(DynamicImage, Vec<u8>), String> {
    let img = match fit_image(img.width(), img.height(), box_w, box_h) {
        None => img,
        Some((fw, fh)) => {
            let (w, h) = qt_keep_aspect(img.width(), img.height(), fw, fh);
            if w == 0 || h == 0 {
                // `QImage::scaled` to an empty size gives a null picture, which can't be
                // written.
                return Err("fitted to no size".to_owned());
            }
            // The filter is free: kfxgen's bytes are Qt's and can't be matched anyway. This one
            // allocates only the result.
            img.thumbnail_exact(w, h)
        }
    };
    let out = encode(&img, as_png).map_err(|e| e.to_string())?;
    Ok((img, out))
}

/// calibre's `fit_image(width, height, pwidth, pheight)`: the size within the box, the scaled
/// side floored, or None when the picture already fits (`scaled` false).
fn fit_image(width: u32, height: u32, pwidth: u32, pheight: u32) -> Option<(u32, u32)> {
    if width < 1 || height < 1 || (height <= pheight && width <= pwidth) {
        return None;
    }
    let (mut w, mut h) = (f64::from(width), f64::from(height));
    let (pw, ph) = (f64::from(pwidth), f64::from(pheight));
    if h > ph {
        (w, h) = ((ph / h * w).floor(), ph);
    }
    if w > pw {
        (w, h) = (pw, (pw / w * h).floor());
    }
    if h > ph {
        (w, h) = ((ph / h * w).floor(), ph);
    }
    // Floored, within the box, and not negative: the casts are exact.
    Some((w as u32, h as u32))
}

/// Qt's `QSize(width, height).scaled(box_w, box_h, Qt::KeepAspectRatio)`, the size
/// `QImage::scaled` gives: the largest size of the picture's shape within the box, in whole
/// pixels. `fit_image` floors one side, so this can come out narrower than its box: a
/// 2000 × 10 picture fitted to 1920 × 9 is drawn 1800 × 9.
fn qt_keep_aspect(width: u32, height: u32, box_w: u32, box_h: u32) -> (u32, u32) {
    let (w, h) = (u64::from(width), u64::from(height));
    let rw = u64::from(box_h) * w / h;
    if rw <= u64::from(box_w) {
        // `rw` is at most `box_w`, a u32.
        (rw as u32, box_h)
    } else {
        // Less than `box_h`: `rw > box_w` means `box_w * h / w < box_h`.
        (box_w, (u64::from(box_w) * h / w) as u32)
    }
}

/// `image_to_data(img, fmt=…)`: a PNG at zlib's level 9, as calibre writes one, or a JPEG at
/// quality 85. kfxgen writes a JPEG only from a picture without alpha (a JPEG, or a PNG with
/// none), so no blending is needed.
fn encode(img: &DynamicImage, as_png: bool) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    if as_png {
        let png =
            PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive);
        img.write_with_encoder(png)?;
    } else {
        let jpeg = JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY);
        match img {
            DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_) => {
                img.write_with_encoder(jpeg)?
            }
            DynamicImage::ImageLuma16(_) => {
                DynamicImage::ImageLuma8(img.to_luma8()).write_with_encoder(jpeg)?
            }
            _ => DynamicImage::ImageRgb8(img.to_rgb8()).write_with_encoder(jpeg)?,
        }
    }
    Ok(out)
}

/// Whether a PNG states more pixels than its IDAT bytes could inflate to: deflate makes at most
/// 1,032 bytes of each byte (a 258-byte match in two bits), and the rows hold at least
/// `pixels` × bits a pixel / 8 bytes. Such a file (a header saying 10,000 × 10,000 over a few
/// bytes) is left out before its picture is allocated. No decoder can read it whole; that Qt
/// fails on it, so kfxgen leaves it out too, is worked out from libpng, not run.
fn png_cannot_hold(data: &[u8], pixels: u64) -> bool {
    let samples = match data.get(25) {
        Some(0 | 3) => 1,
        Some(4) => 2,
        Some(2) => 3,
        Some(6) => 4,
        _ => return false,
    };
    let bits = u64::from(data.get(24).copied().unwrap_or(0)) * samples;
    let idat: u64 = (png_chunk_heads(data))
        .filter(|&(kind, _, _)| kind == b"IDAT")
        .map(|(_, _, body)| body.len() as u64)
        .sum();
    pixels.saturating_mul(bits) / 8 > 1032 * (idat + 1)
}

/// Whether a palette PNG has a PLTE whose length is not a multiple of 3: libpng refuses it, so
/// kfxgen leaves the picture out (worked out, not run), and so does the port, before decoding
/// it.
fn png_palette_unreadable(data: &[u8]) -> bool {
    data.get(25) == Some(&3)
        && png_chunk_heads(data).any(|(kind, n, _)| kind == b"PLTE" && n % 3 != 0)
}

/// The PNG to decode: `data` without the whole iCCP, zTXt and iTXt chunks between its IHDR,
/// the first chunk, and its first IDAT, the only place the decoder inflates a profile on
/// reading the header (one of about 1 MB can inflate to 1 GiB, outside every picture limit).
/// Nothing the port writes reads them, and the pixels do not depend on them; the bytes kept in
/// the book are `data`'s. Anything else (a file whose first chunk is not IHDR, a chunk before
/// IHDR or from the first IDAT on, which the decoder refuses or does not inflate, a chunk
/// running past the end, a file that is not a PNG) is passed on as it is. Linear in the file;
/// the copy, when one is made, is no larger than it.
fn png_for_decoding(data: &[u8]) -> Cow<'_, [u8]> {
    if !data.starts_with(PNG_SIG) || data.get(12..16) != Some(b"IHDR") {
        return Cow::Borrowed(data);
    }
    let mut out: Option<Vec<u8>> = None;
    // `data[copied..i]` is to be copied when a later chunk is dropped.
    let (mut copied, mut i) = (0, PNG_SIG.len());
    while let Some(head) = data.get(i..i.saturating_add(8)) {
        let n = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let Some(end) = (i.checked_add(12))
            .and_then(|e| e.checked_add(n))
            .filter(|&e| kind != b"IDAT" && kind != b"IEND" && e <= data.len())
        else {
            break;
        };
        if matches!(kind, b"iCCP" | b"zTXt" | b"iTXt") {
            let out = out.get_or_insert_with(|| Vec::with_capacity(data.len()));
            out.extend_from_slice(&data[copied..i]);
            copied = end;
        }
        i = end;
    }
    match out {
        None => Cow::Borrowed(data),
        Some(mut out) => {
            out.extend_from_slice(&data[copied..]);
            Cow::Owned(out)
        }
    }
}

/// Each chunk's kind, stated length and the part of its body the file holds, to IEND or the end
/// of the file, whichever comes first: no IEND needed, nothing allocated, linear in the file.
fn png_chunk_heads(data: &[u8]) -> impl Iterator<Item = (&[u8], usize, &[u8])> {
    let mut i = PNG_SIG.len();
    std::iter::from_fn(move || {
        let head = data.get(i..i.checked_add(8)?)?;
        let n = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let rest = &data[i + 8..];
        let kind = &head[4..8];
        // Past IEND, nothing is read.
        i = if kind == b"IEND" {
            usize::MAX
        } else {
            i.saturating_add(12).saturating_add(n)
        };
        Some((kind, n, &rest[..n.min(rest.len())]))
    })
}

/// `_png_chunks`: a PNG's chunks as (kind, body), to IEND, or None when one runs past the end or
/// the file ends before IEND. CRCs are not read; IEND's may be missing. Each chunk is a slice of
/// `data` and takes 8 bytes of it or more, so no length field sizes an allocation.
fn png_chunks(data: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let mut chunks = Vec::new();
    let mut i = PNG_SIG.len();
    while i + 8 <= data.len() {
        let n = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let kind = &data[i + 4..i + 8];
        let body = data[i + 8..].get(..n)?;
        chunks.push((kind, body));
        // At most 4 past the end: `n` fits in what is left.
        i += 12 + n;
        if kind == b"IEND" {
            return Some(chunks);
        }
    }
    None
}

/// `_png_from_chunks`: the PNG of these chunks, each CRC computed again.
fn png_from_chunks<'a>(chunks: impl Iterator<Item = (&'a [u8], &'a [u8])>) -> Vec<u8> {
    let mut out = PNG_SIG.to_vec();
    for (kind, body) in chunks {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        // A body is a chunk's, whose length was a u32.
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(body);
        out.extend(crc.sum().to_be_bytes());
    }
    out
}

/// `_flatten_palette`: the PNG with each palette colour mixed with white by its tRNS alpha
/// (`(c·a + 255·(255 − a)) // 255`), every PLTE chunk the first one so mixed, every tRNS chunk
/// dropped, and nothing after IEND; no pixel touched. None (kept as it is) with no PLTE, no
/// tRNS, or a tRNS all 255. A tRNS longer than the palette has its extra alphas unused.
fn flatten_palette(chunks: &[(&[u8], &[u8])]) -> Option<Vec<u8>> {
    let first = |kind: &[u8]| chunks.iter().find(|c| c.0 == kind).map(|c| c.1);
    let (plte, trns) = (first(b"PLTE")?, first(b"tRNS")?);
    if trns.iter().all(|&a| a == 255) {
        return None;
    }
    let mut rgb = plte.to_vec();
    for (i, &a) in trns.iter().take(plte.len() / 3).enumerate() {
        let a = u32::from(a);
        for c in &mut rgb[3 * i..3 * i + 3] {
            // At most 255: c·a + 255·(255 − a) ≤ 255·255.
            *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    let kept = (chunks.iter()).filter(|c| c.0 != b"tRNS");
    Some(png_from_chunks(kept.map(|&(kind, body)| {
        (kind, if kind == b"PLTE" { &rgb[..] } else { body })
    })))
}

/// calibre's `blend_image` (white canvas, `imageops.overlay`) as Qt computes it, then
/// `Format_Grayscale8` for a grey picture: None when no pixel is transparent at 8 bits
/// (`image_has_transparent_pixels`), or the picture has no alpha channel. A 16-bit alpha is
/// taken to 8 bits as the drawn 16-bit recordings show Qt rounds it, so 65,407 and up count as
/// opaque; the recordings themselves keep a picture whose alphas are 65,450 and 65,535, and hold
/// no picture whose least alpha is between. Each sample is premultiplied by its alpha, rounded as
/// Qt rounds (16-bit samples at 16 bits, then rounded to 8), and white times `255 − alpha` is
/// added. A grey picture decodes as grey and stays grey: Qt's grey of an RGB grey is that grey
/// (all 256 recorded). The result is 8-bit RGB or grey, as Qt writes it.
fn onto_white(img: DynamicImage) -> Option<DynamicImage> {
    let (w, h) = (img.width(), img.height());
    let (samples, colours) = match img {
        DynamicImage::ImageLumaA8(b) => (flatten_8(b.into_raw(), 1)?, 1),
        DynamicImage::ImageRgba8(b) => (flatten_8(b.into_raw(), 3)?, 3),
        DynamicImage::ImageLumaA16(b) => (flatten_16(&b.into_raw(), 1)?, 1),
        DynamicImage::ImageRgba16(b) => (flatten_16(&b.into_raw(), 3)?, 3),
        _ => return None,
    };
    if colours == 1 {
        image::GrayImage::from_raw(w, h, samples).map(DynamicImage::ImageLuma8)
    } else {
        image::RgbImage::from_raw(w, h, samples).map(DynamicImage::ImageRgb8)
    }
}

/// 8-bit pixels of `colours` samples and an alpha, drawn onto white, or None when none is
/// transparent.
fn flatten_8(s: Vec<u8>, colours: usize) -> Option<Vec<u8>> {
    let opaque = s.chunks_exact(colours + 1).all(|p| p[colours] == 255);
    (!opaque).then(|| draw_8(s, colours))
}

/// 8-bit pixels of `colours` samples and an alpha drawn onto white in their own buffer (each
/// pixel's colours are written at or before where they were read). An opaque pixel keeps its
/// colours.
fn draw_8(mut s: Vec<u8>, colours: usize) -> Vec<u8> {
    let px = colours + 1;
    let n = s.len() / px;
    for i in 0..n {
        let a = s[i * px + colours];
        for k in 0..colours {
            s[i * colours + k] = qt_mul_255(s[i * px + k], a) + (255 - a);
        }
    }
    s.truncate(n * colours);
    s
}

/// 16-bit pixels of `colours` samples and an alpha, drawn onto white as 8-bit samples.
fn flatten_16(s: &[u16], colours: usize) -> Option<Vec<u8>> {
    let px = colours + 1;
    if s.chunks_exact(px).all(|p| qt_div_257(p[colours]) == 255) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / px * colours);
    for p in s.chunks_exact(px) {
        let a = p[colours];
        let white = 255 - qt_div_257(a);
        out.extend((p[..colours].iter()).map(|&c| qt_div_257(qt_mul_65535(c, a)) + white));
    }
    Some(out)
}

/// Qt's `qPremultiply` of an 8-bit sample: `c·a / 255`, rounded as Qt rounds it (24 of the
/// 65,536 pairs round down where `round()` would round up). At most `a`, so adding
/// `255 − a` stays within a byte.
fn qt_mul_255(c: u8, a: u8) -> u8 {
    let t = u32::from(c) * u32::from(a);
    ((t + (t >> 8) + 0x80) >> 8) as u8
}

/// Qt's `qPremultiply` of a 16-bit sample (`qt_div_65535`): `c·a / 65535`, at most `a`.
fn qt_mul_65535(c: u16, a: u16) -> u16 {
    let t = u64::from(c) * u64::from(a);
    ((t + (t >> 16) + 0x8000) >> 16) as u16
}

/// Qt's `qt_div_257`: a 16-bit sample as 8 bits, rounded.
fn qt_div_257(x: u16) -> u8 {
    let x = u32::from(x);
    ((x + 128 - ((x + 128) >> 8)) >> 8) as u8
}

/// `_read_image_size`: a GIF's, PNG's or JPEG's size from its header, as kfxgen reads it.
fn read_image_size(data: &[u8]) -> Option<(u32, u32)> {
    let be16 = |i: usize| u32::from(u16::from_be_bytes([data[i], data[i + 1]]));
    if data.len() >= 10 && GIF_SIGNATURES.contains(&&data[..6]) {
        let w = u32::from(u16::from_le_bytes([data[6], data[7]]));
        let h = u32::from(u16::from_le_bytes([data[8], data[9]]));
        return (w != 0 && h != 0).then_some((w, h));
    }
    if data.len() >= 24 && data.starts_with(PNG_SIG) {
        let be32 = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        return Some((be32(16), be32(20)));
    }
    let i = jpeg_frame_at(data)?;
    Some((be16(i + 7), be16(i + 5)))
}

/// A GIF's first frame's width and height, from its image descriptor: after the header, the
/// global colour table and any extensions (each a label, then sub-blocks to an empty one).
/// None when the file ends first or something else stands there. Each step moves forward, so
/// the walk is linear in the file.
fn gif_frame_size(data: &[u8]) -> Option<(u32, u32)> {
    let flags = *data.get(10)?;
    let mut i = 13;
    if flags & 0x80 != 0 {
        i += 3 << ((flags & 7) + 1);
    }
    loop {
        match *data.get(i)? {
            0x2C => {
                let d = data.get(i + 5..i + 9)?;
                let le16 = |a: u8, b: u8| u32::from(u16::from_le_bytes([a, b]));
                return Some((le16(d[0], d[1]), le16(d[2], d[3])));
            }
            0x21 => {
                i += 2;
                loop {
                    let n = usize::from(*data.get(i)?);
                    i += 1 + n;
                    if n == 0 {
                        break;
                    }
                }
            }
            _ => return None,
        }
    }
}

/// `_jpeg_frame_at`: where a JPEG's frame header starts, when it is whole enough to state the
/// size.
fn jpeg_frame_at(data: &[u8]) -> Option<usize> {
    if !data.starts_with(b"\xff\xd8") {
        return None;
    }
    let (mut i, n) = (2, data.len());
    while i + 1 < n {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        // SOI, EOI and the restart markers stand alone.
        if matches!(marker, 0xD0..=0xD9) {
            i += 2;
            continue;
        }
        if i + 4 > n {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([data[i + 2], data[i + 3]]));
        if SOF_MARKERS.contains(&marker) {
            return (i + 9 <= n).then_some(i);
        }
        i += 2 + seg_len;
    }
    None
}

/// `_jpeg_components`: a JPEG's colour components (1 grey, 3 colour, 4 CMYK).
fn jpeg_components(data: &[u8]) -> Option<u8> {
    let i = jpeg_frame_at(data)?;
    data.get(i + 9).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_image_floors_as_calibre_does() {
        assert_eq!(fit_image(2400, 1200, 1920, 1920), Some((1920, 960)));
        assert_eq!(fit_image(1921, 7, 1920, 1920), Some((1920, 6)));
        assert_eq!(fit_image(1, 2000, 1920, 1920), Some((0, 1920)));
        assert_eq!(fit_image(1920, 1920, 1920, 1920), None);
        assert_eq!(qt_keep_aspect(1921, 7, 1920, 6), (1646, 6));
        assert_eq!(qt_keep_aspect(2400, 1200, 1920, 960), (1920, 960));
        assert_eq!(qt_keep_aspect(2000, 10, 1920, 9), (1800, 9));
        // Its shape is wider than the box's: the width fills the box, the height is floored.
        assert_eq!(qt_keep_aspect(10, 10, 5, 8), (5, 5));
        assert_eq!(qt_keep_aspect(7, 3, 5, 8), (5, 2));
    }

    #[test]
    fn gif_frame_size_reads_past_extensions_and_stops_at_the_end() {
        let mut gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00".to_vec();
        gif.extend([0, 0, 0, 0xFF, 0xFF, 0xFF]);
        // A comment extension of two sub-blocks, then the frame.
        gif.extend([0x21, 0xFE, 2, b'h', b'i', 1, b'!', 0]);
        gif.extend([0x2C, 0, 0, 0, 0, 0xAC, 0x0D, 0xAC, 0x0D, 0]);
        assert_eq!(gif_frame_size(&gif), Some((3500, 3500)));
        // Every cut before the frame's height ends, the descriptor's flags byte aside.
        for n in 0..gif.len() - 1 {
            assert_eq!(gif_frame_size(&gif[..n]), None, "{n}");
        }
        // The trailer where a frame should be.
        assert_eq!(gif_frame_size(&[&gif[..27], &[0x3B]].concat()), None);
    }

    fn png_of(chunks: &[(&[u8], &[u8])]) -> Vec<u8> {
        png_from_chunks(chunks.iter().copied())
    }

    const IHDR: &[u8] = b"\0\0\0\x03\0\0\0\x01\x08\x03\0\0\0";

    #[test]
    fn png_chunks_reads_to_iend_as_kfxgen_does() {
        let png = png_of(&[(b"IHDR", IHDR), (b"PLTE", &[1, 2, 3]), (b"IEND", b"")]);
        let kinds = |d: &[u8]| {
            png_chunks(d).map(|c| (c.iter()).map(|&(k, b)| (k.to_vec(), b.len())).collect())
        };
        let want: Vec<(Vec<u8>, usize)> = vec![
            (b"IHDR".to_vec(), 13),
            (b"PLTE".to_vec(), 3),
            (b"IEND".to_vec(), 0),
        ];
        assert_eq!(kinds(&png), Some(want.clone()));
        // Bytes after IEND are not read, and IEND's CRC may be missing.
        assert_eq!(kinds(&[&png[..], b"junk"].concat()), Some(want.clone()));
        assert_eq!(kinds(&png[..png.len() - 4]), Some(want));
        // Every shorter cut ends before IEND.
        for n in 0..png.len() - 4 {
            assert!(png_chunks(&png[..n]).is_none(), "{n}");
        }
        // A length past the end, the largest one a chunk can state, a zero-length chunk, no
        // IEND, and kinds matched by their bytes.
        let mut long = png.clone();
        long[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(png_chunks(&long).is_none());
        let empty = png_of(&[(b"IHDR", b""), (b"IEND", b"")]);
        assert_eq!(png_chunks(&empty).map(|c| c.len()), Some(2));
        assert!(png_chunks(&png_of(&[(b"IHDR", IHDR)])).is_none());
        assert!(png_chunks(&png_of(&[(b"IHDR", IHDR), (b"iend", b"")])).is_none());
    }

    #[test]
    fn a_palette_is_drawn_onto_white_in_its_chunks() {
        let plte: &[u8] = &[200, 0, 0, 0, 0, 200, 0, 160, 0];
        let flat = |trns: &[u8]| {
            flatten_palette(&[
                (b"IHDR", IHDR),
                (b"PLTE", plte),
                (b"tRNS", trns),
                (b"IDAT", b"anything"),
                (b"IEND", b""),
            ])
        };
        // kfxgen's recorded palette: clear red is white, half-clear blue (127, 127, 227), green
        // with no alpha as it was; no tRNS, the CRCs computed again, the pixels untouched.
        let mixed: &[u8] = &[255, 255, 255, 127, 127, 227, 0, 160, 0];
        let want = png_of(&[
            (b"IHDR", IHDR),
            (b"PLTE", mixed),
            (b"IDAT", b"anything"),
            (b"IEND", b""),
        ]);
        assert_eq!(flat(&[0, 128]), Some(want));
        // A tRNS longer than the palette: the extra alphas unused.
        assert_eq!(flat(&[0, 128, 255, 7]), flat(&[0, 128]));
        // All opaque, or empty: kept as it is.
        assert_eq!(flat(&[255, 255]), None);
        assert_eq!(flat(&[]), None);
        // No PLTE, or no tRNS (`trns` is another chunk).
        assert_eq!(flatten_palette(&[(b"tRNS", &[0])]), None);
        assert_eq!(flatten_palette(&[(b"PLTE", plte), (b"trns", &[0])]), None);
        // Every PLTE takes the first one's mixed colours; every tRNS goes.
        let two: [(&[u8], &[u8]); 4] = [
            (b"PLTE", &[10, 20, 30]),
            (b"tRNS", &[0]),
            (b"PLTE", &[1, 2, 3]),
            (b"tRNS", &[255]),
        ];
        let white: &[u8] = &[255, 255, 255];
        assert_eq!(
            flatten_palette(&two),
            Some(png_of(&[(b"PLTE", white), (b"PLTE", white)]))
        );
        // A PLTE of 4 bytes: only its whole colour mixed.
        assert_eq!(
            flatten_palette(&[(b"PLTE", &[10, 20, 30, 40]), (b"tRNS", &[0, 0])]),
            Some(png_of(&[(b"PLTE", &[255, 255, 255, 40])]))
        );
    }

    #[test]
    fn transparent_pixels_are_drawn_onto_white_as_qt_draws_them() {
        // kfxgen's recorded half-clear blue, a clear pixel and an opaque one.
        let rgba = vec![0, 0, 200, 128, 9, 9, 9, 0, 200, 0, 0, 255];
        let img = image::RgbaImage::from_raw(3, 1, rgba).unwrap();
        let out = onto_white(DynamicImage::ImageRgba8(img)).unwrap();
        assert_eq!(out.color(), image::ColorType::Rgb8);
        assert_eq!(out.as_bytes(), [127, 127, 227, 255, 255, 255, 200, 0, 0]);
        // Grey stays grey: kfxgen's recorded (60, alpha 128) is 157.
        let la = image::GrayAlphaImage::from_raw(2, 1, vec![60, 128, 7, 0]).unwrap();
        let out = onto_white(DynamicImage::ImageLumaA8(la)).unwrap();
        assert_eq!(
            (out.color(), out.as_bytes()),
            (image::ColorType::L8, &[157, 255][..])
        );
        // Qt rounds 152 × 229 / 255 = 136.5 down, and never past the alpha.
        assert_eq!(qt_mul_255(152, 229), 136);
        for c in 0..=255 {
            for a in 0..=255 {
                assert!(qt_mul_255(c, a) <= a, "{c} {a}");
            }
        }
        // 16 bits: premultiplied at 16, then rounded to 8; an alpha of 128 is 0 there.
        let wide = vec![10952, 11268, 11585, 128, 1000, 2000, 3000, 65535];
        let img = image::ImageBuffer::<image::Rgba<u16>, _>::from_raw(2, 1, wide).unwrap();
        let out = onto_white(DynamicImage::ImageRgba16(img)).unwrap();
        assert_eq!(out.as_bytes(), [255, 255, 255, 4, 8, 12]);
        assert_eq!(qt_mul_65535(65535, 65535), 65535);
        assert_eq!(qt_mul_65535(65535, 77), 77);
        let rounded = [
            (0, 0),
            (128, 0),
            (129, 1),
            (65406, 254),
            (65407, 255),
            (65535, 255),
        ];
        for (x, want) in rounded {
            assert_eq!(qt_div_257(x), want, "{x}");
        }
        // Alphas of 65,407 and up are 255 at 8 bits (Qt's rounding, as the 16-bit recordings
        // pin it): no transparent pixel, kept as it is.
        let near = vec![40000, 65407, 1, 65535];
        let img = image::ImageBuffer::<image::LumaA<u16>, _>::from_raw(2, 1, near).unwrap();
        assert!(onto_white(DynamicImage::ImageLumaA16(img)).is_none());
        // No alpha channel, and an alpha all 255.
        assert!(onto_white(DynamicImage::ImageRgb8(image::RgbImage::new(1, 1))).is_none());
        let opaque = image::RgbaImage::from_pixel(2, 2, [1, 2, 3, 255].into());
        assert!(onto_white(DynamicImage::ImageRgba8(opaque)).is_none());
    }

    #[test]
    fn a_png_that_could_not_hold_its_pixels_is_seen_from_its_header() {
        // A 10,000 × 10,000 header (`IHDR` of a 10,000-pixel square) of `depth` and `kind`, IDAT
        // chunks of `idat` bytes each, and `after` bytes after IEND.
        let png = |depth: u8, kind: u8, idat: &[usize], after: usize| {
            let side = 10_000u32.to_be_bytes();
            let ihdr = [&side[..], &side, &[depth, kind, 0, 0, 0]].concat();
            let bodies: Vec<Vec<u8>> = idat.iter().map(|&n| vec![0; n]).collect();
            let mut chunks: Vec<(&[u8], &[u8])> = vec![(b"IHDR", &ihdr)];
            chunks.extend(bodies.iter().map(|b| (&b"IDAT"[..], &b[..])));
            chunks.push((b"IEND", b""));
            let mut out = png_of(&chunks);
            out.resize(out.len() + after, 0);
            out
        };
        // RGBA is 400 MB of rows: under 388 KB of IDAT can't inflate to it, whatever follows
        // IEND; IDAT in several chunks counts whole.
        let mp = 100_000_000;
        assert!(png_cannot_hold(&png(8, 6, &[100], 400_000), mp));
        assert!(png_cannot_hold(&png(8, 6, &[380_000], 0), mp));
        assert!(!png_cannot_hold(&png(8, 6, &[390_000], 0), mp));
        assert!(!png_cannot_hold(&png(8, 6, &[200_000, 190_000], 0), mp));
        // One bit a pixel: 12.5 MB of rows, from about 12.1 KB up.
        assert!(png_cannot_hold(&png(1, 3, &[12_000], 0), mp));
        assert!(!png_cannot_hold(&png(1, 3, &[12_200], 0), mp));
        // An IDAT whose length runs past the end counts the bytes there are.
        let mut cut = png(8, 6, &[390_000], 0);
        cut.truncate(cut.len() - 100_000);
        assert!(png_cannot_hold(&cut, mp));
        // Deflate's best on zeros stays within the bound, so a real picture is never taken for
        // one that can't hold its pixels.
        let rows = vec![0u8; 4_000_000];
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut z, &rows).unwrap();
        let packed = z.finish().unwrap();
        assert!(rows.len() <= 1032 * packed.len(), "{}", packed.len());
        // A colour type that does not exist is left to the decoder.
        assert!(!png_cannot_hold(&png(8, 5, &[], 0), u64::MAX));
    }

    #[test]
    fn a_palette_whose_length_is_not_a_multiple_of_3_is_seen_from_its_chunks() {
        let ihdr = |kind: u8| [&[0, 0, 0, 4, 0, 0, 0, 2][..], &[8, kind, 0, 0, 0]].concat();
        let with = |kind: u8, plte: &[u8]| {
            png_of(&[(b"IHDR", &ihdr(kind)), (b"PLTE", plte), (b"IEND", b"")])
        };
        for n in [1, 2, 4, 5, 7, 766] {
            assert!(png_palette_unreadable(&with(3, &vec![9; n])), "{n}");
        }
        for n in [0, 3, 768] {
            assert!(!png_palette_unreadable(&with(3, &vec![9; n])), "{n}");
        }
        // Only a palette picture's: an RGB picture's suggested palette is not read as one.
        assert!(!png_palette_unreadable(&with(2, &[9; 4])));
        // Seen with no IEND, and with a length past the end (its stated length counts).
        let mut cut = with(3, &[9; 6]);
        cut.truncate(cut.len() - 12);
        assert!(!png_palette_unreadable(&cut));
        cut[8 + 25..8 + 25 + 4].copy_from_slice(&1_000u32.to_be_bytes());
        assert!(png_palette_unreadable(&cut));
        // Nothing after IEND is read.
        let after = [&with(3, &[9; 3])[..], &with(3, &[9; 4])[8..]].concat();
        assert!(!png_palette_unreadable(&after));
    }

    #[test]
    fn compressed_extras_are_taken_out_of_what_is_decoded() {
        let ihdr: &[u8] = &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        let plain = png_of(&[(b"IHDR", ihdr), (b"IDAT", b"rows"), (b"IEND", b"")]);
        assert!(matches!(png_for_decoding(&plain), Cow::Borrowed(_)));
        // Between IHDR and the first IDAT they go; after it, they stay.
        let full = png_of(&[
            (b"IHDR", ihdr),
            (b"iCCP", b"p\0\0zz"),
            (b"tEXt", b"k\0v"),
            (b"zTXt", b"k\0\0zz"),
            (b"iTXt", b"k\0\0\0\0\0zz"),
            (b"IDAT", b"ro"),
            (b"iCCP", b"p\0\0zz"),
            (b"IDAT", b"ws"),
            (b"zTXt", b"k\0\0zz"),
            (b"IEND", b""),
        ]);
        let kept = png_of(&[
            (b"IHDR", ihdr),
            (b"tEXt", b"k\0v"),
            (b"IDAT", b"ro"),
            (b"iCCP", b"p\0\0zz"),
            (b"IDAT", b"ws"),
            (b"zTXt", b"k\0\0zz"),
            (b"IEND", b""),
        ]);
        assert_eq!(*png_for_decoding(&full), kept);
        // Where each chunk starts: 8 + 25 for IHDR, 17 for the iCCP, 15 for tEXt, 17 for zTXt.
        let (iccp, itxt) = (33, 33 + 17 + 15 + 17);
        // A chunk before IHDR: the whole file as it is.
        let before = [
            PNG_SIG,
            &full[iccp..iccp + 17],
            &full[8..iccp],
            &full[iccp + 17..],
        ]
        .concat();
        assert_eq!(&before[12..16], b"iCCP");
        assert!(matches!(png_for_decoding(&before), Cow::Borrowed(_)));
        // A chunk running past the end is passed on as it is: cut 4 bytes into the iTXt's CRC
        // (20 bytes whole); the iCCP and zTXt before it still go.
        let cut = &full[..itxt + 16];
        let want = [&kept[..33 + 15], &full[itxt..itxt + 16]].concat();
        assert_eq!(*png_for_decoding(cut), want);
        // Not a PNG: as it is.
        assert!(matches!(png_for_decoding(b"GIF89a"), Cow::Borrowed(_)));
    }

    #[test]
    fn header_readers_stop_at_the_end_of_a_cut_file() {
        for n in 0..12 {
            let cut = &b"\xff\xd8\xff\xc0\x00\x11\x08\x00\x10\x00\x18\x04"[..n];
            assert_eq!(jpeg_frame_at(cut), (n >= 11).then_some(2));
            let _ = read_image_size(cut);
            let _ = jpeg_components(cut);
        }
        // A segment length that runs past the end.
        assert_eq!(jpeg_frame_at(b"\xff\xd8\xff\xe0\xff\xff"), None);
    }
}
