// SPDX-License-Identifier: GPL-3.0-or-later
//! How much memory finishing a large KFX takes: a measurement, in its own binary because it
//! counts every allocation of the process. Run alone, in a release build:
//!
//! ```text
//! cargo test --release -p deckle-kfx --test finish_memory -- --ignored --nocapture --test-threads=1
//! ```
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use deckle_kfx::container::{WriteOptions, read_kfx, write_kfx};
use deckle_kfx::convert::{CdeType, ConvertOptions, kfx_to_kfx};
use deckle_kfx::ion::Value;

/// Live heap bytes of the process, and the most held at once since the last reset.
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn grow(n: usize) {
    let live = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call is passed on to `System` unchanged; the counting uses two atomics, which do
// not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        // SAFETY: the caller's contract for `alloc`, passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        // SAFETY: the caller's contract for `alloc_zeroed`, passed on.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        grow(new.saturating_sub(layout.size()));
        LIVE.fetch_sub(layout.size().saturating_sub(new), Relaxed);
        // SAFETY: the caller's contract for `realloc`, passed on.
        unsafe { System.realloc(ptr, layout, new) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: the caller's contract for `dealloc`, passed on.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// A model fixture's KFX (kfxgen's output) with its pictures (`$417`) made `pictures` bytes in
/// all and its fonts (`$418`) `fonts` bytes in all: a large book of the same shape.
fn enlarged(model: &str, pictures: usize, fonts: usize) -> Vec<u8> {
    let path = deckle_kfx::fixtures::kfxgen(&format!("models/{model}/expected.kfx"));
    let mut doc = read_kfx(&std::fs::read(path).unwrap()).unwrap();
    for (ftype, total) in [("$417", pictures), ("$418", fonts)] {
        let n = doc.fragments.all(&ftype.into()).count();
        assert!(total == 0 || n > 0, "{model} has no {ftype}");
        for f in doc
            .fragments
            .iter_mut()
            .filter(|f| f.ftype.as_str() == ftype)
        {
            f.value = Value::Blob(vec![0x5a; total / n]);
        }
    }
    write_kfx(&doc, &WriteOptions::from_doc(&doc)).unwrap()
}

/// The most heap `kfx_to_kfx` holds at once above what was held before, the input included in
/// what was held before, and that as a multiple of the input.
fn finish_peak(bytes: &[u8]) -> (usize, f64) {
    let opts = ConvertOptions {
        cde_type: CdeType::Ebok,
        asin: Some("B0TESTDECK".into()),
        approximate_pages: Some(None),
        ..ConvertOptions::default()
    };
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let out = kfx_to_kfx(bytes, &opts).unwrap();
    let peak = PEAK.load(Relaxed) - before;
    drop(out);
    (peak, peak as f64 / bytes.len() as f64)
}

/// Finishing holds the book's data about twice beside the input: the fragments read from it,
/// then the KFX written from them.
#[test]
#[ignore = "a measurement, for a release build, run alone"]
fn finishing_a_64_mib_picture_book_holds_it_about_twice() {
    let bytes = enlarged("with_cover", 64 << 20, 0);
    let (peak, ratio) = finish_peak(&bytes);
    eprintln!(
        "64 MiB of pictures: KFX {} MB, finish peak above input {} MB ({ratio:.2}x)",
        bytes.len() / 1_000_000,
        peak / 1_000_000
    );
    assert!(ratio <= 2.2, "{ratio:.2}x the input");
}

/// The first model fixture whose KFX has both pictures and fonts.
fn model_with_pictures_and_fonts() -> String {
    let mut dirs: Vec<_> = std::fs::read_dir(deckle_kfx::fixtures::kfxgen("models"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .find(|d| {
            let Ok(bytes) = std::fs::read(d.join("expected.kfx")) else {
                return false;
            };
            let doc = read_kfx(&bytes).unwrap();
            ["$417", "$418"]
                .iter()
                .all(|t| doc.fragments.all(&(*t).into()).next().is_some())
        })
        .map(|d| d.file_name().unwrap().to_string_lossy().into_owned())
        .expect("a model with pictures and fonts")
}

/// The largest book the built-in converter makes: 256 MiB of pictures and 256 MiB of fonts.
#[test]
#[ignore = "a measurement, for a release build, run alone"]
fn finishing_the_largest_book_holds_it_about_twice() {
    let bytes = enlarged(&model_with_pictures_and_fonts(), 256 << 20, 256 << 20);
    let (peak, ratio) = finish_peak(&bytes);
    eprintln!(
        "256 MiB of pictures and 256 MiB of fonts: KFX {} MB, finish peak above input {} MB \
         ({ratio:.2}x)",
        bytes.len() / 1_000_000,
        peak / 1_000_000
    );
    assert!(ratio <= 2.2, "{ratio:.2}x the input");
}
