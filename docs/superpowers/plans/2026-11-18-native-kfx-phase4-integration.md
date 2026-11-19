# Native KFX phase 4: the built-in converter in the app (opt-in, beta)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reflowable EPUB becomes a Kindle book inside Deckle, with no Kindle Previewer, when the owner chooses the built-in converter or has no Previewer.

**Architecture:** Part A makes `crates/deckle-kfxgen` safe to call on a stranger's EPUB: one entry point that runs on its own thread with a time limit, a memory ceiling, and warnings returned with errors. Part B adds a `kindle_converter` setting, a finish step for KFX input in `deckle-kfx`, a native branch in `deckle-core`'s pipeline and queue, and removes the "needs Previewer" checks for reflowable books in the CLI and the app.

**Tech stack:** Rust workspace (`deckle-kfxgen`, `deckle-kfx`, `deckle-core`, `deckle-cli`, `deckle-app`, `deckle-limits`), React/TypeScript under `apps/desktop`. No new dependency.

**Spec:** `docs/superpowers/specs/2026-11-10-native-kfx-design.md` ("Integration (phase 4)", "Unsupported content"). Gates: `docs/superpowers/notes/2026-11-17-native-kfx-phase3-outcome.md` ("Before phase 4 calls `convert`", "Gates for phase 4 this move added").

## Decisions this plan makes (the owner can change any before execution)

1. **Memory ceiling: 1 GiB peak** for the largest book the built-in converter accepts (today 2.84 GB). Reached by not copying chapters and by lowering limits (Task 5).
2. **Time limit: 300 seconds** per conversion; past it the book is refused with a message. No user-facing cancel button in this phase.
3. **The setting has three values, default `previewer`.** `previewer` means "Kindle Previewer when it is found, the built-in converter otherwise" (the spec's phase 4 default). `native` always uses the built-in converter for reflowable books. `auto` uses the built-in converter and falls back to Previewer, when found, for a book it refuses.
4. **Deferred to phase 5 (differs from the spec):** converting unsupported content "as its text/alt text" does not exist in the converter. In phase 4 a book with unsupported content is refused with a message naming the feature (or goes to Previewer under `auto`/`previewer` when found).
5. **The run lock stays.** `run_lock()` (`deckle-cli/src/lib.rs:2893`) also keeps the press worker and `digest run` apart, so it is not dropped for built-in runs (differs from the spec).
6. **`normalize` runs unchanged before the built-in converter.** Task 9 proves the three Previewer-oriented steps are harmless for it.
7. **Out of scope:** the shipped picture loader `deckle_core::image_cap` (subject of a private report to the maintainer); the resolver speed cache; fixed layout; math.
8. **Open, the owner's:** `deckle-kfxgen` is GPL-3.0-only and the workspace is GPL-3.0-or-later, so linked binaries are effectively GPL-3.0-only. No licence field is changed by this plan.

## Global Constraints

- Nothing is pushed, merged to another branch or published. Commits are local, on `feat/native-kfx-phase4` (branched from `feat/native-kfx-converter`).
- Input is a stranger's EPUB: no panic, no unbounded loop, memory or time reaches the caller. Every new copy a book can enlarge is charged to an existing limit.
- `cargo test -p deckle-kfxgen -- --test-threads=4` stays green with no fixture changed: Part A changes no output. No Calibre run, no re-recording, no network.
- Agents read only `fixtures/` and the nine Gutenberg EPUBs. No agent reads, lists or runs anything over any other book collection, `SECURITY-*.md`, or `crates/deckle-core/src/image_cap.rs` for the purpose of changing it.
- Smallest complete change. TDD: the failing test first. No new dependency, no new abstraction a task does not need.
- A deliberate difference from kfxgen goes in `crates/deckle-kfxgen/DIVERGENCES.md`; a changed limit goes in `docs/books.md` "Size limits" in the same commit.
- User-visible wording: plain, no marketing words; the built-in converter is called "built-in converter (beta)".
- Before each commit: `cargo fmt --check`, `cargo clippy --workspace --all-targets`, the touched crates' tests; for Tasks 11-12 also `cd apps/desktop && pnpm build && pnpm test`.
- Build env: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" CARGO_TARGET_DIR=<repo>/target`; `touch` the crate's `lib.rs` before a verification run (the target folder is shared).

## Review Focus

1. A book the built-in converter refuses (`Unsupported`, `TooLarge`, `TimedOut`) under each setting, with and without Previewer: the owner gets the Previewer result or one clear message, never a silent stop of the send thread (`deckle-app/src/commands.rs:1568` is detached).
2. A queue written by an older Deckle (`book.kpf` entries) still finishes; a `book.kfx` entry read by an older Deckle ships its `fallback.kfx`.
3. A fixed-layout EPUB under `native` or `auto` with no Previewer keeps today's error text.
4. Two built-in conversions at once (two sends, or a send during `digest run`): no shared temp file, no lock wait, each within the memory ceiling.
5. Everything that reads Deckle's KFX on built-in output after `kfx_to_kfx`: text runs, cover thumbnail, pages, ASIN/EBOK, X-Ray and Word Wise positions.

---

## Part A: the converter is safe to call

### Task 1: Warnings come back with an error, and are bounded

**Files:** `crates/deckle-kfxgen/src/convert/mod.rs`, `convert/chapters.rs`, `convert/assemble.rs:271,295`; `tests/it/convert_book.rs`.

**Interfaces:**
- Produces: `pub fn convert_into(path: &Path, opts: &ConvertOptions, warnings: &mut Vec<String>) -> Result<Model, Error>`; `convert` stays, as a wrapper. `pub const MAX_WARNINGS: usize = 1_000` and `MAX_WARNING_CHARS: usize = 200` in `deckle-limits`.

- [ ] **Step 1:** Tests: a book whose only shown file fails to parse returns `Error::NoContent` and `warnings` holds the "parse failed" line; a 20 MB NCX of dropped entries gives at most `MAX_WARNINGS` warnings, each at most `MAX_WARNING_CHARS` characters plus "…", the last one "and N more". Run: FAIL.
- [ ] **Step 2:** Implement. A title in a warning is cut at `MAX_WARNING_CHARS` characters; past `MAX_WARNINGS` only a count is kept.
- [ ] **Step 3:** PASS; whole crate suite green. Commit.

### Task 2: Less memory for the same book

**Files:** `convert/mod.rs:106-120`, `convert/chapters.rs:226`, `convert/blocks/mod.rs:168`, `convert/blocks/walk.rs` (`walk_element`), `epub/package.rs` (`string_value` sites, `:1082`); tests beside them.

**Interfaces:**
- Produces: consuming `into_py(self)` on `Chapter` and its blocks (the borrowing `to_py` is removed if nothing else calls it); `ExtractOptions.blocks_left: usize`.

- [ ] **Step 1:** Tests: (a) a release-only ignored test: 8 files of 20,000 paragraphs through `convert` peaks under 600 MB (today 854 MB), measured with the allocator counter the suite already uses; (b) a file that passes `MAX_BOOK_BLOCKS` is refused inside that file, having walked at most `MAX_BOOK_BLOCKS + 1` blocks; (c) an OPF larger than `MAX_CONTENT_FILE_BYTES` is refused before parsing; (d) metadata nested 200 deep with 100 KB of text allocates under 10× its size. Run: FAIL.
- [ ] **Step 2:** Implement: move values into the model; drop the book and OPF once the note keys are taken; count blocks in the walk; size-check the OPF; bound `string_value` by the entry's bytes.
- [ ] **Step 3:** PASS; suite and corpus (`--ignored`, 17/17) unchanged. Commit.

### Task 3: A conversion that runs too long stops

**Files:** new `crates/deckle-kfxgen/src/cancel.rs`; check sites `book.rs:188,219`, `dom/parse.rs:660`, `convert/chapters.rs:334`, `convert/blocks/walk.rs:693`, the three scans in `convert/notes.rs`, `convert/images.rs:107`, the font loop, `generate/skeleton.rs:214`; `deckle-limits`.

**Interfaces:**
- Produces: `pub(crate) fn cancel::check() -> Result<(), TimedOut>` (reads a thread-local deadline; looks at the clock once every 256 calls); `pub(crate) fn cancel::with_deadline<T>(d: Duration, f: impl FnOnce() -> T) -> T`; a `TimedOut` variant on `book::Error`, `convert::Error` and `GenerateError`; `deckle_limits::MAX_CONVERT_SECONDS: u64 = 300`.

- [ ] **Step 1:** Tests: with a 50 ms deadline, each of five slow shapes (240,000 `<a id>` elements; a 20,000-row table; 500 drawn 1,920-pixel PNGs; a 30 MB HTML file, and one of tags with 256 attributes each; 2,000 chapters in the generator) returns `TimedOut` within 2 s; with no deadline set, `check()` is a no-op and the suite's outputs are unchanged. Run: FAIL.
- [ ] **Step 2:** Implement. No public signature gains a parameter.
- [ ] **Step 3:** PASS. Add the row "EPUB to KFX: time for one book | 300 seconds" to `docs/books.md` and replace its sentence "How long EPUB to KFX takes is not limited yet". Commit.

### Task 4: One entry point, on its own thread

**Files:** new `crates/deckle-kfxgen/src/run.rs`; `src/lib.rs`; `tests/it/run.rs`.

**Interfaces:**
- Consumes: `convert_into` (Task 1), `cancel::with_deadline` (Task 3), `generate`.
- Produces:
  ```rust
  pub struct Native { pub bytes: Vec<u8>, pub warnings: Vec<String> }
  pub enum Refusal { Unsupported { feature: String, file: String }, TooLarge { what: String },
                     TimedOut, NoContent, Invalid(String) }
  pub struct Failure { pub refusal: Refusal, pub warnings: Vec<String> }
  pub fn epub_to_kfx(epub: &Path, opts: &ConvertOptions) -> Result<Native, Failure>
  ```
  `Refusal: Display` gives one plain sentence. `epub_to_kfx` sets `disable_approximate_pages: true` itself, runs on a new thread with a 64 MiB stack and the `MAX_CONVERT_SECONDS` deadline, and turns a panic into `Refusal::Invalid("the built-in converter stopped on this book")`.

- [ ] **Step 1:** Tests: a fixture source converts to the bytes `generate(convert(..))` gives; a 257-level file converts when called from a 2 MiB thread in a debug build; a 300-level file is `TooLarge`; a deliberately panicking test hook gives `Invalid`, and the calling thread continues; `math` fixture gives `Unsupported { feature: "math", .. }` with warnings kept. Run: FAIL.
- [ ] **Step 2:** Implement. Map every `book::Error`, `convert::Error` and `GenerateError` variant to a `Refusal` in one `From` each.
- [ ] **Step 3:** PASS. Commit.

### Task 5: The largest accepted book peaks under 1 GiB

**Files:** `crates/deckle-limits/src/lib.rs`; `docs/books.md`; `crates/deckle-kfxgen/DIVERGENCES.md`; `tests/it/` cost tests; the outcome note (a dated addendum).

- [ ] **Step 1:** Write ignored release tests that build each worst shape at its limit and assert peak resident memory under 1 GiB through `epub_to_kfx`: one-word paragraphs at `MAX_BOOK_BLOCKS` (plain, and with a margin span each); elements at `MAX_BOOK_DOM_NODES`; HTML at `MAX_BOOK_CONTENT_BYTES`; declarations at `MAX_BOOK_CASCADE_DECLS`; one file at `MAX_CONTENT_FILE_BYTES` of attributes; note keys under 64 bytes (gate 2); vertical marks at the node limit (gate 7); and one book at all of the lowered limits together. Run: FAIL (2.4 to 2.8 GB today).
- [ ] **Step 2:** Lower the constants until each passes, starting from: `MAX_BOOK_BLOCKS` 175,000; `MAX_BOOK_DOM_NODES` 900,000; `MAX_BOOK_CONTENT_BYTES` 128 MiB; `MAX_BOOK_CASCADE_DECLS` 1,500,000; `MAX_CONTENT_FILE_BYTES` 16 MiB. For gate 2, count held copies (segments and keys) against `MAX_BOOK_TEXT_BUDGET` in bytes. Keep each limit as high as the 1 GiB test allows; record the measured peak and time beside it.
- [ ] **Step 3:** Confirm no fixture or corpus book is refused (largest corpus figures are under 1% of every limit). Update every changed row in `docs/books.md` and the refusal inputs in `DIVERGENCES.md`. PASS. Commit.

## Part B: the app uses it

### Task 6: Finish a KFX the way a KPF is finished

**Files:** `crates/deckle-kfx/src/fixup/mod.rs`, `src/convert.rs`; `crates/deckle-kfx/tests/it/kfxgen_input.rs`.

**Interfaces:**
- Produces: `impl Book { pub fn from_kfx(bytes: &[u8], container_id: &str) -> Result<Book, ContainerError> }`; `pub fn kfx_to_kfx(bytes: &[u8], opts: &ConvertOptions) -> Result<ConvertOutput, ConvertError>` running steps 1 and 8-12 of `kpf_to_kfx` (metadata, approximate pages, rebuild, write, asset id, size warning). The shared steps are one private function both call.

- [ ] **Step 1:** Tests, over every `fixtures/kfxgen/golden/*.kfx`: the output reads back with `read_kfx`; `content_runs` gives the same runs and length as on the input; title, authors, language, CDE type and ASIN set in `ConvertOptions` are read back; with `approximate_pages: Some(None)` a book without a page list gains one and a book with its own keeps it; converting the output a second time changes nothing but the container id. Run: FAIL.
- [ ] **Step 2:** Implement.
- [ ] **Step 3:** PASS, and the same checks on the nine corpus books' built-in output (ignored test, opt-in corpus). Commit.

### Task 7: The pipeline can prepare a book without Previewer

**Files:** `crates/deckle-core/Cargo.toml` (depend on `deckle-kfxgen`), `src/pipeline.rs` (`RunOptions`, `prepare_with:302-423`, `Prepared`), every `RunOptions` literal (11 non-test, about 30 test); `tests/it/pipeline.rs`.

**Interfaces:**
- Consumes: `deckle_kfxgen::epub_to_kfx` (Task 4).
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "lowercase")]
  pub enum KindleConverter { #[default] Previewer, Native, Auto }
  pub enum Route { Native, Previewer }
  pub fn route(c: KindleConverter, fixed_layout: bool, previewer_found: bool) -> Result<Route, String>
  ```
  `RunOptions.kindle_converter: KindleConverter`. `Prepared.kpf` is renamed `Prepared.book: PathBuf` with `Prepared.kind: BookKind { Kpf, Kfx }`; `RunReport.kpf` keeps its JSON name.

- [ ] **Step 1:** Tests: `route` for all 12 combinations (fixed layout always `Previewer`, or today's "not installed" error when not found; reflowable: `Previewer`+found → `Previewer`, every other case → `Native`); `prepare` of `fixtures/kfxgen/sources/<a small source>.epub` with `Native` and `DECKLE_PREVIEWER=<missing>` gives a `Prepared` of kind `Kfx` with a `convert` stage and `convert:`-prefixed warnings; under `Auto` with the fake Previewer, a `math` source falls back to the fake's KPF with the warning "convert: the built-in converter can't do math yet; used Kindle Previewer"; under `Native` the same book fails with "convert: …math…"; a fixed-layout EPUB with no Previewer keeps today's error text exactly. Run: FAIL.
- [ ] **Step 2:** Implement: `previewer::locate` moves after `inspect` and its failure is an error only when `route` needs Previewer; the built-in branch calls `epub_to_kfx` on the normalized EPUB and writes `book.kfx` in the work folder; `Failure.warnings` are kept on the report in both outcomes.
- [ ] **Step 3:** PASS; the existing fake-Previewer tests unchanged. Commit.

### Task 8: The queue and the finish step take a KFX

**Files:** `crates/deckle-core/src/queue.rs:360-374,622-642,650`, `src/pipeline.rs` (`finish_with:806-838`, `fallback_kfx:1127`, `is_mobi:974`).

**Interfaces:**
- Consumes: `kfx_to_kfx` (Task 6), `Prepared.kind` (Task 7).

- [ ] **Step 1:** Tests: `run` end to end with `Native` delivers a `.kfx` to a folder whose `content_runs` are non-empty, whose cover thumbnail decodes, which has pages for `--pages auto`, and whose ASIN and CDE type are the requested ones; X-Ray and Word Wise sidecars are written for it; a queued `Kfx` entry is stored as `book.kfx`, loads, and finishes at push; a hand-written `book.kpf` entry still finishes; an entry with both files prefers `book.kfx`; `PREPARED_VERSION` is unchanged and an entry with only `book.kfx` fails `load_prepared` in the old shape with the fallback shipped (test the fallback path with a corrupt `book.kfx`). Run: FAIL.
- [ ] **Step 2:** Implement: `finish_with` dispatches on `kind` after the `is_mobi` check.
- [ ] **Step 3:** PASS. Commit.

### Task 9: `normalize` before the built-in converter

**Files:** `crates/deckle-core/tests/it/pipeline.rs` (new tests); `src/normalize.rs` only if a test fails.

- [ ] **Step 1:** Tests, each through `prepare` with `Native`: a PNG cover re-encoded to JPEG by `normalize` is the built-in output's cover; a 4,000-pixel picture downscaled by `normalize` is the size the built-in converter would have fitted it to; a book with no nav and no NCX gets contents entries from the synthesized nav; pop-up notes written by `normalize` (`epub:type="noteref"`) are pop-up notes in the built-in output (`deckle-kfxgen/src/convert/notes.rs` recognises them).
- [ ] **Step 2:** For each failing test, the smallest change: skip that step when the route is `Native`, or fix the markup `normalize` writes. Record each decision in one line in `docs/how-it-works.md`.
- [ ] **Step 3:** PASS. Commit.

### Task 10: The command line stops requiring Previewer for reflowable books

**Files:** `crates/deckle-cli/src/cli.rs` (flags), `src/lib.rs:312,652,2282,2470,3303-3335,3420,3463,6336`, `src/inbox.rs:66-79`, `src/cookbook_delivery.rs:242,393`; `tests/it/`.

**Interfaces:**
- Produces: `#[derive(ValueEnum)] enum ConverterArg { Previewer, Native, Auto }` with `--converter` on `run`, `convert`, `kindle upgrade`, `library reprocess`, `digest run`; `fn converter(flag: Option<ConverterArg>) -> KindleConverter` reading the flag, else the environment variable `DECKLE_KINDLE_CONVERTER`, else the default. Inbox, cookbook, morgue and the daemon call `converter(None)`.

- [ ] **Step 1:** Tests with `DECKLE_PREVIEWER=<missing>`: `deckle run book.epub --to <folder>` writes a `.kfx`; `deckle convert book.epub` writes a `.kfx`; `digest run` makes a Kindle copy; the inbox converts a dropped EPUB; a cookbook rebuild succeeds; `--converter previewer` with Previewer missing still uses the built-in converter for a reflowable book and says so once on stderr; a fixed-layout EPUB keeps the "not installed" error; `DECKLE_KINDLE_CONVERTER=bogus` is an error naming the three values. Run: FAIL.
- [ ] **Step 2:** Implement: each listed site asks `route` and locates Previewer only when it is needed. `run_lock()` is unchanged.
- [ ] **Step 3:** PASS; `docs/cli.md` gains the flag and the variable. Commit.

### Task 11: The app's setting and wording

**Files:** `crates/deckle-app/src/commands.rs` (`Settings:76-118`, `run_books_with:1130`, `set_settings_masked:1536`), `src/daily.rs:716` (spawned `digest run`), `src/capabilities.rs`; `apps/desktop/src/types.ts:204-209,290`, `settings/Sending.tsx:17-93`, `App.tsx:518-529,682-686,893`, `settingsIndex.ts:31,102-113`, `web/gates.ts:4`, `ExportFolders.tsx:105`.

**Interfaces:**
- Produces: `Settings.kindle_converter: String` (`"previewer" | "native" | "auto"`, default `"previewer"`, unknown values read as the default); the TS union on `Settings`; the app sets `DECKLE_KINDLE_CONVERTER` on every CLI process it spawns.

- [ ] **Step 1:** Rust tests: the setting round-trips and reaches `RunOptions`; web mode may change it (it names no program); a spawned `digest run` receives the variable. Frontend tests: with Previewer not found, Send is enabled for an EPUB and disabled only for a fixed-layout book; the header pill and the setup checklist no longer say books can't be converted; the Sending card shows the three choices. Run: FAIL.
- [ ] **Step 2:** Implement. Wording (literals; these views are not on `t()`): choices "Kindle Previewer when installed", "Built-in converter (beta)", "Built-in converter, then Kindle Previewer for books it can't do"; card text when Previewer is missing: "Kindle Previewer wasn't found. Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books."; stage label `convert`: "Converting"; `PREVIEWER_REASON`: "Fixed-layout books need Kindle Previewer, which doesn't run on Linux."
- [ ] **Step 3:** PASS (`pnpm build && pnpm test`, Rust tests). Commit.

### Task 12: Documents and the whole run

**Files:** `README.md:274-287,374,417`; `docs/docker.md:17-18,191,199`; `docs/readers.md:16,35`; `docs/books.md:8,46`; `docs/how-it-works.md:5`; `docs/daily.md` (the Previewer lines); `CHANGELOG.md` (*Unreleased*); the spec (a dated note of decisions 3-5 above); a new `docs/superpowers/notes/2026-11-18-native-kfx-phase4-outcome.md`.

- [ ] **Step 1:** Update each document to what is true now: Kindle conversion works on Linux and in Docker with the built-in converter (beta); Previewer is optional, needed for fixed layout; what the built-in converter refuses (math, SVG pictures, WOFF2 fonts, the table cases in issues #100, #102, #107, preformatted text #101) and what the owner sees; the 300-second and 1 GiB figures. *What goes online*: no new network call. CHANGELOG: one entry in the existing style.
- [ ] **Step 2:** Full run: `cargo fmt --check`; `cargo clippy --workspace --all-targets`; `cargo nextest run --workspace` (or `cargo test --workspace`); `pnpm build && pnpm test`; the release `--ignored` run with the corpus. Record: the nine books through `deckle run --converter native --to <folder>` in a release build: total time (goal: under 39 s) and each text-only book (goal: under 2 s).
- [ ] **Step 3:** Outcome note: what shipped, the measured limits, every gate from the two gate lists with "closed in task N", "carried, documented" or "phase 5", and the phase 5 list (device sign-off on a real Kindle, alt-text fallback, the resolver cache, `auto` as default). Commit.

## After the last task

The owner tries one built-in book on a real Kindle (cover, contents, a footnote, page numbers, X-Ray if enabled) before the beta is described to anyone as usable. That check is the owner's, not an agent's.
