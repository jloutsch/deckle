// SPDX-License-Identifier: GPL-3.0-only
//! Helpers the CSS tests share: the cascade fixture books, each spine file's stylesheets in
//! Calibre's order, and the dumps `read_book` is compared with ([`check_book`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering::Relaxed;

use deckle_kfx::epub_zip::{EpubReader, percent_decode};
use deckle_kfx::fixtures;
use deckle_kfxgen::book::{self, file_sheets};
use deckle_kfxgen::css::{Decls, Sheet};
use deckle_kfxgen::dom::{Dom, NodeId};
use deckle_kfxgen::epub::read_package;
use serde_json::Value;

/// The test binary's allocator: the system's, counting the bytes each thread asks for, so a
/// cost test can bound the memory a call copies ([`allocated_by`]) or holds at once
/// ([`peak_by`]) without timing it.
struct Counting;

thread_local! {
    static ALLOCATED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The bytes this thread holds: what it allocated less what it freed.
    static LIVE: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    /// The most [`LIVE`] has been since [`peak_by`] last set it.
    static PEAK: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// The bytes every thread holds together, and the most they have been since
/// [`process_peak_by`] last set it: a conversion on a thread of its own is counted too.
static ALL_LIVE: AtomicI64 = AtomicI64::new(0);
static ALL_PEAK: AtomicI64 = AtomicI64::new(0);

fn count(bytes: usize) {
    let now = ALL_LIVE.fetch_add(bytes as i64, Relaxed) + bytes as i64;
    if now > ALL_PEAK.load(Relaxed) {
        ALL_PEAK.fetch_max(now, Relaxed);
    }
    // `try_with`: a thread being torn down has no counter left; its bytes are not counted.
    let _ = ALLOCATED.try_with(|c| c.set(c.get().saturating_add(bytes as u64)));
    let _ = LIVE.try_with(|live| {
        live.set(live.get().saturating_add(bytes as i64));
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(live.get())));
    });
}

fn uncount(bytes: usize) {
    ALL_LIVE.fetch_sub(bytes as i64, Relaxed);
    let _ = LIVE.try_with(|live| live.set(live.get().saturating_sub(bytes as i64)));
}

// SAFETY: every call goes straight to `System` with the same arguments; counting touches only
// thread-local `Cell`s and two atomics, which do not allocate.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller's contract for `alloc`, passed on.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller's contract for `alloc_zeroed`, passed on.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new: usize) -> *mut u8 {
        count(new.saturating_sub(layout.size()));
        uncount(layout.size().saturating_sub(new));
        // SAFETY: the caller's contract for `realloc`, passed on.
        unsafe { std::alloc::System.realloc(ptr, layout, new) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        uncount(layout.size());
        // SAFETY: the caller's contract for `dealloc`, passed on.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// `f()`, and the bytes this thread allocated while it ran (frees not subtracted).
pub fn allocated_by<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = ALLOCATED.with(std::cell::Cell::get);
    let got = f();
    (got, ALLOCATED.with(std::cell::Cell::get) - before)
}

/// `f()`, and the most bytes this thread held at once while it ran, above what it held before.
/// Memory one thread allocates and another frees is counted against the one that frees it, so
/// `f` should allocate and free on this thread (the converter does).
pub fn peak_by<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = LIVE.with(std::cell::Cell::get);
    PEAK.with(|p| p.set(before));
    let got = f();
    let peak = PEAK.with(std::cell::Cell::get);
    (got, u64::try_from(peak - before).unwrap_or(0))
}

/// `f()`, and the most bytes all the process's threads held at once while it ran, above what
/// they held before: live heap bytes (allocated less freed), not resident memory. A `realloc`
/// counts as its change of size, so a vector that moves as it grows or shrinks, holding the
/// old and the new at once for an instant, can briefly hold more than this says. Other tests
/// running at the same time are counted too, so a test that bounds this runs alone
/// (`--test-threads=1`).
pub fn process_peak_by<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = ALL_LIVE.load(Relaxed);
    ALL_PEAK.store(before, Relaxed);
    let got = f();
    let peak = ALL_PEAK.load(Relaxed);
    (got, u64::try_from(peak - before).unwrap_or(0))
}

/// Sources recorded and committed but left out of the walks over every source, with why.
/// `deep_nesting` holds files 201 and 300 levels deep: the port's reader refuses the second,
/// which Calibre cuts at 256 levels, and reading a file past about 133 levels recurses in
/// roxmltree past a debug build's 2 MiB test thread and aborts the binary. `deep_nesting.rs`
/// makes the comparisons those walks make (all but `css_sheet.rs`'s), on a large stack, with
/// that file cut as Calibre cuts it. A new walk over [`BOOKS`] or `sources()` skips these
/// silently: give it its twin in `deep_nesting.rs`.
pub const SET_ASIDE: &[(&str, &str)] = &[(
    "deep_nesting",
    "the reader refuses its 300-level file, and a debug build's reader overflows a test \
     thread past about 133 levels; compared in deep_nesting.rs",
)];

/// Whether `name` is one of [`SET_ASIDE`].
pub fn set_aside(name: &str) -> bool {
    SET_ASIDE.iter().any(|(n, _)| *n == name)
}

/// How long a cost test may take. Debug builds run several times slower and share the machine
/// with other test threads; 30 s still fails a quadratic loop (the ones found took 19 to 106 s).
pub const COST_LIMIT: std::time::Duration =
    std::time::Duration::from_secs(if cfg!(debug_assertions) { 30 } else { 5 });

/// Every book under `fixtures/kfxgen/cascade/` but [`SET_ASIDE`].
pub const BOOKS: [&str; 26] = [
    "cell_trailing_id",
    "comments_in_tree",
    "contents_under_entries",
    "css_quirks",
    "directions",
    "fake_margins",
    "fonts",
    "frames",
    "horizontal_blocks",
    "inline_blocks",
    "link_colours",
    "link_greys",
    "lists",
    "malformed",
    "marks",
    "navigation",
    "no_toc",
    "notes",
    "package_more",
    "package_quirks",
    "refused_selector",
    "rtl",
    "span_margins",
    "transparent_pngs",
    "unreadable_values",
    "vertical",
];

/// A cascade fixture book: its EPUB and its dump.
pub struct Book {
    pub zip: EpubReader,
    /// The manifest's stylesheets, as paths from the EPUB root.
    pub css_items: std::collections::HashSet<String>,
    /// The linked sheets its files have read, as `read_book` keeps them.
    pub linked: book::LinkedSheets,
    /// Spine href → `NNN`, the dump's name for the file (`files.json`).
    pub files: BTreeMap<String, String>,
    /// `fixtures/kfxgen/cascade/<book>`.
    pub dir: PathBuf,
}

impl Book {
    pub fn open(name: &str) -> Book {
        let dir = fixtures::kfxgen(&format!("cascade/{name}"));
        let files =
            serde_json::from_slice(&std::fs::read(dir.join("files.json")).unwrap()).unwrap();
        let mut zip = EpubReader::open(&fixtures::kfxgen(&format!("sources/{name}.epub"))).unwrap();
        let pkg = read_package(&mut zip).unwrap();
        let css_items = book::stylesheets(&pkg);
        Book {
            zip,
            css_items,
            linked: book::LinkedSheets::default(),
            files,
            dir,
        }
    }

    /// A spine file's bytes.
    pub fn read(&mut self, href: &str) -> Vec<u8> {
        self.zip
            .read_bytes(href)
            .or_else(|_| self.zip.read_bytes(&percent_decode(href)))
            .unwrap()
    }

    /// The stylesheets of the spine file `href`, whose tree is `dom` ([`file_sheets`]).
    pub fn sheets(&mut self, href: &str, dom: &Dom) -> Vec<Sheet> {
        file_sheets(&mut self.zip, &self.css_items, &mut self.linked, href, dom).unwrap()
    }
}

/// The `@font-face` rules of `sheets`, in order.
pub fn font_faces(sheets: &[Sheet]) -> Vec<Decls> {
    sheets.iter().flat_map(|s| s.font_face.clone()).collect()
}

/// A dump's JSON file.
pub fn read_json(path: &Path) -> Value {
    serde_json::from_slice(
        &std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
    )
    .unwrap()
}

/// An element path as the dumps write it.
pub fn path_of(v: &Value) -> Vec<u32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|i| i.as_u64().unwrap() as u32)
        .collect()
}

/// The element at `path` (element-child indexes from the root, comments not counted), if there
/// is one.
pub fn find(dom: &Dom, path: &[u32]) -> Option<NodeId> {
    let mut n = dom.root();
    for &i in path {
        let i = i as usize;
        let kids = dom.children(n);
        n = match kids.get(i) {
            // No comment before it.
            Some(&c) if !dom.is_comment(c) && dom.index_in_parent(c) == i => c,
            _ => kids
                .iter()
                .copied()
                .filter(|&c| !dom.is_comment(c))
                .nth(i)?,
        };
    }
    Some(n)
}

/// Refuses dumps made with another Calibre, or outside UTC: `dir/TOOLS` must name Calibre
/// 9.18.0 and `TZ: UTC` (`tools/ref/kfxgen_models.sh`, `record_tools` and
/// `record_cascade_run`).
pub fn check_tools(dir: &Path) -> Result<(), String> {
    let file = dir.join("TOOLS");
    let tools = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !tools
        .lines()
        .any(|l| l == "calibre: ebook-convert (calibre 9.18.0)")
    {
        return Err(format!(
            "{}: not made with calibre 9.18.0:\n{tools}",
            file.display()
        ));
    }
    if !tools.lines().any(|l| l == "TZ: UTC") {
        return Err(format!("{}: not made in UTC:\n{tools}", file.display()));
    }
    Ok(())
}

/// One book's cascade dump (`tools/ref/kfxgen_hook/book_dump.py`).
pub struct Dump {
    /// The book's name: a fixture's (`css_quirks`) or a corpus book's (`pg11`).
    pub name: String,
    /// The folder holding `oeb.json`, `files.json`, `dom/`, `styles/` and `rules/`.
    pub dir: PathBuf,
    /// Spine href → `NNN`.
    pub files: BTreeMap<String, String>,
    /// Calibre's user-agent rules as the run dumped them.
    pub ua_rules: PathBuf,
}

impl Dump {
    fn new(name: &str, dir: PathBuf, ua_rules: PathBuf) -> Dump {
        Dump {
            name: name.to_owned(),
            files: serde_json::from_value(read_json(&dir.join("files.json"))).unwrap(),
            dir,
            ua_rules,
        }
    }

    /// The dump of the fixture book `name`, under `fixtures/kfxgen/cascade/`, whose
    /// user-agent rules the fixture books share.
    pub fn fixture(name: &str) -> Dump {
        Dump::new(
            name,
            fixtures::kfxgen(&format!("cascade/{name}")),
            fixtures::kfxgen("cascade/ua_rules.json"),
        )
    }

    /// The dump of the corpus book `name` in the corpus folder `root` (`--corpus` writes
    /// `<book>/cascade`, with its own user-agent rules).
    pub fn corpus(root: &Path, name: &str) -> Dump {
        let dir = root.join(name).join("cascade");
        let ua = dir.join("ua_rules.json");
        Dump::new(name, dir, ua)
    }

    /// The dump's name for the spine file `href`.
    pub fn nnn(&self, href: &str) -> &str {
        self.files
            .get(href)
            .unwrap_or_else(|| panic!("{}: {href} is not in files.json", self.name))
    }

    /// `<kind>/<NNN>.json` of the spine file `href` (`styles` or `rules`).
    pub fn json(&self, kind: &str, href: &str) -> Value {
        read_json(&self.dir.join(format!("{kind}/{}.json", self.nnn(href))))
    }

    /// `dom/<NNN>.xhtml` of the spine file `href`.
    pub fn xhtml(&self, href: &str) -> String {
        std::fs::read_to_string(self.dir.join(format!("dom/{}.xhtml", self.nnn(href)))).unwrap()
    }
}

/// What the comparisons of one run found: failures, what was compared, and the allow-list
/// entries that were needed.
#[derive(Default)]
pub struct Tally {
    pub failures: Vec<String>,
    /// The books compared.
    pub books: BTreeSet<String>,
    pub files: usize,
    /// Book rules of the first cascade.
    pub rules: usize,
    pub font_faces: usize,
    /// Chapter marks in the dumps.
    pub marks: usize,
    /// Elements whose declared styles were compared.
    pub elements: usize,
    /// Computed values compared.
    pub values: usize,
    /// Allow-list entries used, by their section and key.
    pub allowed_used: BTreeSet<String>,
}

impl Tally {
    /// Fails with every mismatch, and with every allow-list entry for a compared book that
    /// nothing needed (so the entry goes when the port catches up). `allowed` lists every
    /// entry as (book, key) with the key [`Tally::allowed_used`] records.
    pub fn assert_clean(&self, allowed: &[(String, String)]) {
        assert!(
            self.failures.is_empty(),
            "{}\n{} mismatches",
            self.failures.join("\n"),
            self.failures.len()
        );
        for (book, key) in allowed {
            assert!(
                !self.books.contains(book) || self.allowed_used.contains(key),
                "{key} is allowed but matches: take it out"
            );
        }
    }
}

/// Every allow-list entry of the four comparisons, as (book, key).
pub fn allowed() -> Vec<(String, String)> {
    let mut out = crate::epub::allowed();
    out.extend(crate::css_flatten::allowed());
    out.extend(crate::css_style::allowed());
    out
}

/// `read_book`'s result for `book` against its dump at four levels: the book view (Task 3),
/// the element tree and first-pass rules (Task 8), the declared styles (Task 9) and the
/// computed values (Task 10).
pub fn check_book(got: &book::Book, dump: &Dump, tally: &mut Tally) {
    tally.books.insert(dump.name.clone());
    crate::epub::check_oeb(got, dump, tally);
    crate::css_cascade::check_tree_and_rules(got, dump, tally);
    crate::css_flatten::check_specified(got, dump, tally);
    crate::css_style::check_computed(got, dump, tally);
}
