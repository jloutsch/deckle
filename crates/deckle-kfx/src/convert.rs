// SPDX-License-Identifier: GPL-3.0-or-later
//! KPF → monolithic KFX, end to end, and a monolithic KFX finished the same way.

use std::path::Path;

use crate::container::{KfxDoc, WriteOptions, write_kfx, write_kfx_owned};
use crate::fixup::{
    Book, add_approximate_pages, create_content_fragments, create_position_and_location_maps,
    fix_navigation, fix_structural, rebuild,
};
use crate::kpf::read_kpf;
pub use crate::metadata::CdeType;
use crate::metadata::Metadata;

#[derive(Clone, Debug)]
pub struct ConvertOptions {
    pub cde_type: CdeType,
    pub asin: Option<String>,
    pub title: Option<String>,
    pub authors: Option<Vec<String>>,
    pub language: Option<String>,
    /// See [`Metadata::exact_language`].
    pub exact_language: bool,
    /// `None`: no page list; `Some(None)`: kfxlib auto density; `Some(Some(n))`: aim for n pages.
    pub approximate_pages: Option<Option<u32>>,
    pub container_id: Option<String>,
    pub creator: Option<String>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions {
            cde_type: CdeType::Pdoc,
            asin: None,
            title: None,
            authors: None,
            language: None,
            exact_language: false,
            approximate_pages: None,
            container_id: None,
            creator: None,
        }
    }
}

#[derive(Debug)]
pub struct ConvertOutput {
    pub bytes: Vec<u8>,
    pub pages: Option<u32>,
    pub warnings: Vec<String>,
    /// The book's `asset_id` metadata (Word Wise sidecars name it as `acr`).
    pub asset_id: String,
}

impl ConvertOutput {
    /// kfxlib warns above 16 MiB; some devices lock up.
    pub fn size_warning(len: usize) -> Option<String> {
        if len > crate::container::MAX_KFX_CONTAINER_SIZE {
            Some(format!(
                "KFX is {:.1} MB; some devices lock up above 16 MB",
                len as f64 / 1_000_000.0
            ))
        } else {
            None
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    #[error(transparent)]
    Kpf(#[from] crate::kpf::KpfError),
    #[error(transparent)]
    Fixup(#[from] crate::fixup::FixupError),
    #[error(transparent)]
    Metadata(#[from] crate::metadata::MetadataError),
    #[error(transparent)]
    Container(#[from] crate::container::ContainerError),
}

pub fn default_creator() -> String {
    format!("deckle-{}", env!("CARGO_PKG_VERSION"))
}

/// Converts a KPF file to monolithic KFX bytes.
pub fn kpf_to_kfx(kpf: &Path, opts: &ConvertOptions) -> Result<ConvertOutput, ConvertError> {
    let (container_id, creator) = identifiers(opts);
    let kpf = read_kpf(kpf)?;
    let mut book = Book::from_kpf(kpf, &container_id);
    fix_structural(&mut book)?;
    fix_navigation(&mut book);
    let has_text = create_content_fragments(&mut book);
    create_position_and_location_maps(&mut book, has_text)?;
    finish(book, opts, &container_id, creator, Write::Copy)
}

/// Finishes a monolithic KFX, such as the built-in converter's, the way [`kpf_to_kfx`]
/// finishes a KPF: metadata, approximate pages, a fresh container id and asset id. Its
/// structure, positions and navigation are a KFX's already, so the KPF fix-ups are skipped.
/// A page list the book has is kept; `approximate_pages` adds one to a book without.
pub fn kfx_to_kfx(bytes: &[u8], opts: &ConvertOptions) -> Result<ConvertOutput, ConvertError> {
    let (container_id, creator) = identifiers(opts);
    let book = Book::from_kfx(bytes, &container_id)?;
    // A KFX that reads but lacks one of these is damaged: the caller ships its fallback rather
    // than a book without its content, positions or navigation. kfxgen writes each in every
    // book. Not `$145`: a book whose every paragraph holds an inline picture, or that is only
    // pictures, keeps its text (if any) in the storylines' `$146` lists and has none.
    for (ftype, what) in REQUIRED_FRAGMENTS {
        if book.fragments.all(&ftype.into()).next().is_none() {
            // In words only: the error reaches a book's row.
            return Err(crate::container::ContainerError::Malformed(format!(
                "the KFX has no {what}"
            ))
            .into());
        }
    }
    finish(book, opts, &container_id, creator, Write::HandOver)
}

/// The fragments [`kfx_to_kfx`] needs in a book (by fragment type), and what each is called
/// when one is missing.
const REQUIRED_FRAGMENTS: [(&str, &str); 7] = [
    ("$538", "document data"),
    ("$260", "sections"),
    ("$259", "storylines"),
    ("$264", "position map"),
    ("$265", "position id map"),
    ("$550", "location map"),
    ("$389", "navigation"),
];

/// The container id and creator a conversion writes.
fn identifiers(opts: &ConvertOptions) -> (String, String) {
    let container_id = opts
        .container_id
        .clone()
        .unwrap_or_else(crate::fixup::new_container_id);
    let creator = opts.creator.clone().unwrap_or_else(default_creator);
    (container_id, creator)
}

/// How [`finish`] writes the book: from a copy of its fragments ([`write_kfx`]), or handing
/// them over ([`write_kfx_owned`]: the same bytes, without the fragments and the KFX both
/// held whole).
enum Write {
    Copy,
    HandOver,
}

/// What both conversions do once the book is a KFX's fragments: metadata, approximate pages,
/// rebuild, write, asset id and the size warning.
fn finish(
    mut book: Book,
    opts: &ConvertOptions,
    container_id: &str,
    creator: String,
    write: Write,
) -> Result<ConvertOutput, ConvertError> {
    let md = Metadata {
        title: opts.title.clone(),
        authors: opts.authors.clone(),
        cde_type: Some(opts.cde_type),
        asin: opts.asin.clone(),
        language: opts.language.clone(),
        exact_language: opts.exact_language,
        cover_jpeg: None,
    };
    crate::metadata::apply(&mut book, &md)?;
    let pages = match opts.approximate_pages {
        Some(desired) => Some(add_approximate_pages(&mut book, desired)?),
        None => None,
    };
    rebuild(&mut book, container_id, &creator)?;
    let asset_id = book
        .title_metadata("asset_id")
        .and_then(crate::ion::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| book.container_id.clone());
    let write_opts = WriteOptions {
        container_id: book.container_id.clone(),
        creator: creator.clone(),
        package_version: String::new(),
    };
    let bytes = match write {
        Write::Copy => {
            let doc = KfxDoc {
                symtab: book.symtab.clone(),
                fragments: book.fragments.clone(),
                container_id: book.container_id.clone(),
                creator,
                package_version: String::new(),
            };
            write_kfx(&doc, &write_opts)?
        }
        Write::HandOver => {
            let doc = KfxDoc {
                symtab: book.symtab.clone(),
                fragments: std::mem::take(&mut book.fragments),
                container_id: book.container_id.clone(),
                creator,
                package_version: String::new(),
            };
            write_kfx_owned(doc, &write_opts)?
        }
    };
    let mut warnings = book.warnings;
    if let Some(w) = ConvertOutput::size_warning(bytes.len()) {
        warnings.push(w);
    }
    Ok(ConvertOutput {
        bytes,
        pages,
        warnings,
        asset_id,
    })
}
