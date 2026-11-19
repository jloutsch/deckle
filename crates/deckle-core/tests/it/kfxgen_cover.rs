// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnail step finds the cover in kfxgen's KFX (native KFX design, Goals 5), and what
//! Deckle reads from a finished KFX reads the built-in converter's once `kfx_to_kfx` finished
//! it: details, cover, thumbnail, text.

use deckle_kfx::convert::{CdeType, ConvertOptions, kfx_to_kfx};

#[test]
fn kfxgen_golden_cover_extracts() {
    let bytes = std::fs::read(deckle_kfx::fixtures::kfxgen("golden/with_cover.kfx")).unwrap();
    assert!(deckle_core::thumbnail::cover_jpeg_from_kfx(&bytes).is_some());
}

#[test]
fn finished_kfxgen_goldens_read_back() {
    let asin = deckle_kfx::metadata::generate_asin(b"urn:test:finished");
    let opts = ConvertOptions {
        cde_type: CdeType::Ebok,
        asin: Some(asin.clone()),
        title: Some("A Title".into()),
        authors: Some(vec!["Ann Writer".into()]),
        language: Some("en".into()),
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let mut covers = 0;
    for name in ["minimal", "with_cover", "body_images", "table_cells"] {
        let bytes =
            std::fs::read(deckle_kfx::fixtures::kfxgen(&format!("golden/{name}.kfx"))).unwrap();
        let out = kfx_to_kfx(&bytes, &opts).unwrap();
        let k = deckle_core::inspect::inspect_kfx(&out.bytes).unwrap();
        assert_eq!(k.info.title, "A Title", "{name}");
        let authors: Vec<_> = k.info.creators.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(authors, ["Writer, Ann"], "{name}");
        assert_eq!(k.info.language, "en", "{name}");
        assert_eq!(k.cde_type.as_deref(), Some("EBOK"), "{name}");
        assert_eq!(k.asin.as_deref(), Some(asin.as_str()), "{name}");
        let cover = deckle_core::thumbnail::cover_jpeg_from_kfx(&out.bytes);
        assert_eq!(
            cover,
            deckle_core::thumbnail::cover_jpeg_from_kfx(&bytes),
            "{name}"
        );
        assert_eq!(cover, k.cover, "{name}");
        if let Some(cover) = cover {
            let thumb =
                deckle_core::thumbnail::render(&cover, deckle_core::thumbnail::THUMBNAIL_HEIGHT);
            assert!(thumb.is_ok_and(|t| !t.is_empty()), "{name}");
            covers += 1;
        }
        let (runs, end) = deckle_kfx::text::content_runs(&out.bytes).unwrap();
        assert!(!runs.is_empty() && end > 0, "{name}");
        assert!(out.pages.is_some_and(|p| p > 0), "{name}");
    }
    assert_eq!(covers, 1, "with_cover has the one cover");
}
