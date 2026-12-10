# Native KFX phase 5: text in place of unsupported content, speed, and `auto` as the default

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A book with math is made by the built-in converter when Kindle Previewer is missing, large books convert several times faster, the phase 3 and 4 leftovers are closed, and, once the owner has checked a built-in book on a real Kindle, `auto` becomes the default.

**Architecture:** Part A adds one `ConvertOptions` switch that writes math and data-URI pictures as their text or alt text, and has `deckle-core` convert again with it when Previewer is missing. Part B keeps each parsed stylesheet once per book and each node's resolved style once per file. Part C closes two leftovers. Part D is the owner's device check, then the default switch, with a one-time question for owners upgrading from a Deckle that saved `previewer`.

**Tech stack:** Rust workspace (`deckle-kfxgen`, `deckle-core`, `deckle-cli`, `deckle-app`), React/TypeScript under `apps/desktop`. No new dependency.

**Spec:** `docs/superpowers/specs/2026-11-10-native-kfx-design.md` ("Unsupported content", "Integration", the phase table). The phase 5 list: `docs/superpowers/notes/2026-11-18-native-kfx-phase4-outcome.md` ("Phase 5", line 266).

## Decisions this plan makes (the owner can change any before execution)

1. **What is written as text.** Math (`<math>`, inline and block) becomes its `alttext` attribute, or its text when that is empty. An `<img>` with a `data:` address becomes its `alt` text, or nothing when that is empty. Still refused, with today's messages: SVG pictures, `data:` pictures in SVG or CSS backgrounds, WOFF2 fonts, tables holding `epub:switch`, list numbers too large. None of those has text to put in its place.
2. **When text is used.** Only when Previewer is missing and the setting is not `native`. That covers `auto`, and the current default when Previewer is missing. With Previewer found, `auto` sends the book to Previewer as it does today. `native` refuses as it does today.
3. **How.** `deckle-core` converts a second time with the switch on, and only after a refusal that names math or `data:` pictures. A book with no such content is converted once, as now.
4. **Gate 4 (`fit_image` at Calibre 9.18) is closed with no code change.** Checked on 2026-12-09: between calibre `ca05b8602e3e` (8.12) and `v9.18.0`, `fit_image` in `src/calibre/__init__.py` and `scale_image` in `src/calibre/utils/img.py` differ only in formatting and type hints. Task 6 records this.
5. **Default switch scope, and the question on upgrade (the owner's choice, 2026-12-09).** Only an unset setting changes meaning: new installs get `auto`. A `kindle_converter` word already saved in the app's `settings.json` stays. The app has written `"previewer"` for everyone who saved settings once, so on the first start after the upgrade the app asks those owners once whether to use the built-in converter (Task 9). It asks only when Previewer is found, because without Previewer the built-in converter already makes their books. The command line asks nothing; its help and the CHANGELOG say the default changed.

   **Corrected after the final review (2026-12-09).** The premise "the app has written `previewer` for everyone who saved settings once" was wrong: `kindle_converter` was added in 6082c38a, which no release contains, so no released Deckle ever saved it. Every upgrader's `settings.json` lacks the key, it read as `auto`, the question never showed, and Previewer owners were switched without being asked. What replaced it: a `settings.json` that exists but has no `kindle_converter` reads as `previewer`, in the app (a field-level serde default) and in the command line's `app_converter`. No file at all (a new install) and `Settings::default()` stay `auto`. So an upgrader keeps Previewer, and with Previewer found, is asked once; the command line and scheduled papers follow the same reading of the file.
6. **The Kindle-copy hold** (`deckle-cli/src/lib.rs:1260`: no Previewer and no Kindle known, so no Kindle copy) applies to every setting except `native`. Under the new default, a home with only a Kobo then gets what it got before. This changes the phase 4 ruling that `auto` always makes the copy.
7. **Order.** Parts A to C need nothing from the owner. Tasks 8 and 9 (the default, and the question on upgrade) wait for the owner's results from Task 7.

## Global Constraints

- Nothing is pushed. Commits are local, on `feat/native-kfx-phase5` (worktree `.claude/worktrees/phase5`, branched from `fix/kfxgen-gate-rules` dc5fffbf).
- Input is a stranger's EPUB: no panic, no unbounded loop, memory or time reaches the caller. Text written in place of math counts against the existing text and run limits like any other text.
- With the new switch off, output is byte-identical: `cargo nextest run -p deckle-kfxgen` stays green with no fixture changed, and no Calibre run or re-recording is needed.
- Agents read only `fixtures/` and the nine Gutenberg EPUBs in `gutenberg/`. No agent reads, lists or runs anything over any other book collection.
- Smallest complete change. TDD: the failing test first. No new abstraction a task does not need.
- A deliberate difference from kfxgen goes in `crates/deckle-kfxgen/DIVERGENCES.md`, and a changed limit goes in `docs/books.md` "Size limits", in the same commit.
- User-visible wording is plain. The converter is "the built-in converter (beta)". README, `docs/`, CHANGELOG (Unreleased) and spec notes change in the same commit as the behaviour.
- Before each commit, run `cargo fmt --check`, `cargo clippy --workspace --all-targets`, and the touched crates' `cargo nextest run`. For Tasks 8 and 9 also run `cd apps/desktop && pnpm build && pnpm test`.
- Build env: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"`. Timing tests are `#[ignore]` and run with `cargo test --release -p deckle-kfxgen --test it -- --ignored --test-threads=1 --exact <mod>::<name> --nocapture`.

## Review Focus

1. **Math inside other structures**, such as a table cell, list item, link, heading or footnote: its text lands there without a new refusal. Pinned in Task 1, Step 1.
2. **Under `native`, a math book is still refused** with today's message, and under `auto` with Previewer found it still goes to Previewer. Pinned in Task 3, Step 1.
3. **A `<math>` holding a megabyte of text** is refused by the existing text limit, not written. Pinned in Task 1, Step 1.
4. **The same sheet reached by two different hrefs** (`../css/a.css` and `css/a.css`), or linked twice in one file: one parse, the same cascade as today. Pinned in Task 4, Step 1.
5. **The resolver cache's memory at the node limit** stays under the 1 GiB ceiling. Pinned in Task 5, Step 4.

---

## Part A: text in place of unsupported content

### Task 1: Math as its text when asked

**Files:** `crates/deckle-kfxgen/src/convert/options.rs`, `convert/inline.rs:1198`, `convert/blocks/walk.rs:910`, `convert/mod.rs:105,194`; `tests/it/convert_inline.rs`, `tests/it/run.rs`.

**Interfaces:**
- Produces: `ConvertOptions.unsupported_as_text: bool` (default `false`).
- Produces: `pub const AS_TEXT: &[&str] = &["math", DATA_URI]` in `convert/mod.rs`, re-exported from the crate root. These are the refusal features the switch replaces.
- Produces: the warning `"math written as its text in {n} places: the built-in converter can't draw math yet"`, once per book, through `convert::warn`.

- [ ] **Step 1:** Write the tests in `convert_inline.rs`:
  - `math_becomes_its_alttext_when_asked`: `<p>x <math alttext="a+b"><mi>a</mi><mo>+</mo><mi>b</mi></math> y</p>` gives the paragraph text `x a+b y`.
  - `math_without_alttext_becomes_its_text`: the same with no `alttext` gives `x a+b y`.
  - `block_math_becomes_its_own_paragraph`: `<math display="block" alttext="E=mc^2">…</math>` between two paragraphs gives three paragraphs, the middle one `E=mc^2`.
  - `math_in_a_cell_a_list_a_link_and_a_heading_becomes_text`: one book with each placement converts, and each text is present.
  - `a_megabyte_of_math_text_is_too_large`: a `<math>` with 1 MB of `<mn>` text returns the same `TooLarge` refusal as 1 MB of plain paragraph text.
  - `math_is_still_refused_by_default`: the existing `math_is_refused_by_name` stays as it is.
  
  In `run.rs`, add `math_as_text_says_so_once`: two math elements give exactly one warning, `math written as its text in 2 places: …`.
- [ ] **Step 2:** Run: `cargo nextest run -p deckle-kfxgen -E 'test(math)'`. Expected: the new tests FAIL, and `math_is_refused_by_name` passes.
- [ ] **Step 3:** Implement. At both refusal sites, when `opts.unsupported_as_text` is set, read the `<math>` node's `alttext` (trimmed). If it is empty, use its `itertext` with whitespace collapsed, and emit that as an ordinary text run. Count each one in a per-file `Cell<usize>` held by the walk's existing context. `convert_into` sums the counts into the one warning. At `walk.rs:910`, keep the `<math>` node found inside `any()` instead of only its presence.
- [ ] **Step 4:** Run the tests: PASS. Then the whole crate: `cargo nextest run -p deckle-kfxgen`, green with no fixture changed.
- [ ] **Step 5:** Add a `DIVERGENCES.md` entry: with the switch on, math is written as text, where kfxgen draws it as an image. Commit `feat(kfxgen): write math as its text when asked`.

### Task 2: `data:` pictures as their alt text when asked

**Files:** `convert/inline.rs:1450-1454`; `tests/it/convert_inline.rs`.

**Interfaces:**
- Consumes: `ConvertOptions.unsupported_as_text` and the counting from Task 1.
- Produces: the warning `"pictures with data: addresses written as their alt text in {n} places"`.

- [ ] **Step 1:** Write the tests:
  - `a_data_uri_picture_becomes_its_alt_when_asked`: `<p>a <img src="data:image/png;base64,AAAA" alt="a map"/> b</p>` gives `a a map b`.
  - `a_data_uri_picture_with_no_alt_is_left_out_when_asked`: the same with no `alt` gives `a  b`, and the warning still counts it.
  - `svg_and_css_data_pictures_are_still_refused_when_asked`: `an_svg_of_shapes_only_is_refused_by_name` and the CSS background case give the same refusals with the switch on.
- [ ] **Step 2:** Run: the new tests FAIL.
- [ ] **Step 3:** Implement. Move the `alt` read above the refusal. With the switch on, write the alt as text and count it. Change no other `DATA_URI` site.
- [ ] **Step 4:** PASS, and the crate is green. Add a `DIVERGENCES.md` line. Commit `feat(kfxgen): write data: pictures as their alt text when asked`.

### Task 3: Convert again with text when Previewer is missing

**Files:** `crates/deckle-core/src/pipeline.rs:516-575,639-650`; `crates/deckle-core/tests/it/pipeline.rs`; `docs/books.md`, `README.md` (the Books section's converter lines), `CHANGELOG.md`, the spec's "Unsupported content" (a dated note).

**Interfaces:**
- Consumes: `deckle_kfxgen::AS_TEXT`, `ConvertOptions.unsupported_as_text`.
- Produces: `fn built_in(normalized: &Path, out: &Path, opts: &ConvertOptions) -> Result<Vec<String>, deckle_kfxgen::Failure>`. Today's callers pass `&ConvertOptions::default()`.

- [ ] **Step 1:** Write the tests, following the pattern of `each_refusal_names_its_reason_when_previewer_is_tried` (`pipeline.rs:1556`) for a missing Previewer:
  - `a_math_book_without_previewer_is_made_with_its_math_as_text`: under `auto` and under `previewer` (Previewer missing), the result is `Ok`, the KFX holds the alt text, and the warnings hold the "math written as its text" line.
  - `under_native_a_math_book_is_still_refused`: under `native` with Previewer missing, the error is today's text naming math.
  - `under_auto_with_previewer_a_math_book_still_goes_to_previewer`: the existing behaviour with `located` `Ok`.
  - `a_book_refused_for_svg_is_not_converted_twice`: an SVG refusal under `auto` without Previewer returns today's refusal, and `built_in` ran once, counted by a `#[cfg(test)]` static `AtomicUsize` in `pipeline.rs` that `built_in` increments.
- [ ] **Step 2:** Run: `cargo nextest run -p deckle-core -E 'test(math) | test(converted_twice)'`. The new tests FAIL.
- [ ] **Step 3:** Implement in `convert()`, in the branch that ends at `pipeline.rs:542`. Convert again with the switch on only when all of these hold: Previewer is missing; the setting is not `Native` (`auto` is true, or `route` was taken because the default stood in); and the refusal is `Refusal::Unsupported { feature, .. }` with `feature` in `AS_TEXT`. Keep the first run's warnings and add the second run's. If the second run is refused, return its refusal.
- [ ] **Step 4:** PASS. Then `cargo nextest run -p deckle-core -p deckle-cli`, green.
- [ ] **Step 5:** Update the docs:
  - `docs/books.md`: what is written as text, when, and what is still refused.
  - README: one line in the Kindle section.
  - CHANGELOG, Unreleased: "Without Kindle Previewer, a book with math is made by the built-in converter, with each formula written as its text."
  - The spec: a dated note.
  
  Commit `feat(core): make a book with math without Previewer, writing the math as text`.

## Part B: speed

### Task 4: Each stylesheet parsed once per book

**Files:** `crates/deckle-kfxgen/src/book.rs:200-244,306-410`; `tests/it/convert_book.rs` (or the test file `file_sheets` is tested from).

**Interfaces:**
- Produces: a book-level `sheets: HashMap<String, Rc<css::Sheet>>` keyed by the sheet's resolved zip path. It is created in `read_book` beside `css_items` and passed to `file_sheets`.

- [ ] **Step 1:** Write the tests:
  - `a_sheet_linked_by_two_hrefs_is_parsed_once_and_cascades_as_before`: two files link one sheet as `../css/a.css` and `css/a.css`, and one file links it twice. The cascade for every element equals the output of commit dc5fffbf; compare `resolve` values for a fixed element list. Count parses through a `#[cfg(test)]` counter: 1.
  - `a_sheet_over_one_files_budget_is_still_refused_in_that_file`: today's budget refusal, unchanged.
  - `#[ignore]` `two_thousand_files_linking_a_9_mb_sheet_cost`: under 3 s in release. Phase 2 measured 22.5 s.
- [ ] **Step 2:** Run: the count test FAILS (2,000 parses), and the timing test FAILS.
- [ ] **Step 3:** Implement. Parse on first use and keep the `Rc<Sheet>` by resolved path. On each later use, charge the file's `Budget` exactly as today (same calls, same amounts, same order among that file's sheets), and give the rules indexes starting at that file's `next` (re-index a copy of the rule order, not the parsed rules). `sheet.page` stays cleared as today.
- [ ] **Step 4:** PASS. The crate is green with no fixture changed. Check peak memory with `/usr/bin/time -l` on the timing test: it must not exceed today's figure for the same input. Run it once on dc5fffbf for the baseline.
- [ ] **Step 5:** Mark p2-3 closed in the phase 5 outcome note (written in Task 7). Commit `perf(kfxgen): parse each stylesheet once per book`.

### Task 5: The resolver keeps each node's values

**Files:** `crates/deckle-kfxgen/src/convert/resolver.rs:306-333,370-514`; `tests/it/convert_resolver.rs`, `tests/it/ceiling.rs`.

**Interfaces:**
- Produces: inside `Resolver`, `values: Box<[OnceCell<Option<Rc<Values>>>]>` sized `dom.node_count()`, where `Values` holds what `resolve` builds today. `resolve(n)` keeps its signature and return type. `Resolved` holds an `Rc<Values>` and is still charged at each read by `get` and `to_py`, so budgets see the same charges.

- [ ] **Step 1:** Write the tests:
  - `#[ignore]` `a_hundred_thousand_anchors_resolve_in_time`: one file of 100,000 `<a id>` converts in under 1.2 s in release. Phase 3 measured 3.34 s.
  - `a_node_resolved_twice_gives_equal_values`: for a fixed element list, two `resolve` calls give equal `to_py` output.
  - The existing `a_long_first_letter_rule_is_too_large` (`convert_resolver.rs:612`) stays unchanged: the budget still stops after 450 to 501 resolutions.
- [ ] **Step 2:** Run: the timing test FAILS.
- [ ] **Step 3:** Implement. Compute the values the first time a node is resolved, and later calls reuse them. A `behind()` raise (`Ok(None)`) is cached as `None`. An `Err` is not cached.
- [ ] **Step 4:** PASS. Run `ceiling::anchors_at_the_node_limit` and the other memory-ceiling tests in `ceiling.rs`. Peak must stay under 1 GiB. If it doesn't, clear `values` when the block walk leaves each child of `<body>`, and run again.
- [ ] **Step 5:** The crate is green with no fixture changed. Mark gate 1 closed in the outcome note. Commit `perf(kfxgen): resolve each node's style once`.

## Part C: leftovers

### Task 6: The two-point colour, the nesting sentence, and the `fit_image` record

**Files:** `crates/deckle-kfxgen/src/css/value.rs:146,217`, `DIVERGENCES.md:511-517`, `NOTICE:131-134`, `docs/books.md:36`; `tests/it/convert_inline_style.rs`.

- [ ] **Step 1:** Find where Calibre drops `hsl(1.2.3, 50%, 50%)`. On 2026-12-09, `css_parser.parseString(..., validate=True)` in calibre 9.20 (`/Applications/calibre.app`, `calibre-debug -c`) kept the declaration as written. So the drop happens later, in Calibre's conversion. Run the `DIVERGENCES.md` case through `tools/ref/kfxgen_models.sh` and record the step that drops it and the colour kfxgen writes.
- [ ] **Step 2:** If kfxgen's paragraph is red, write `a_colour_holding_a_two_point_number_is_dropped`: `.r { color: red } .h { color: hsl(1.2.3, 50%, 50%) }` with `<div class="r"><p class="h">a</p></div>` gives a red paragraph, and the same for `rgba(0, 0, 200, 1.2.3)`. Run: FAIL. In `value.rs:146`, drop the declaration when a colour function holds two Number tokens with no comma or space between them. PASS. Remove the `DIVERGENCES.md` entry. If Step 1 shows kfxgen also writes black, change only the `DIVERGENCES.md` entry, to say so.
- [ ] **Step 3:** In `docs/books.md:36`, change "more than 256 levels" to "more than 257 levels". The figure comes from `tests/it/deep_nesting.rs:469-472`: 257 converts and 258 is refused.
- [ ] **Step 4:** In `NOTICE:131-134`, add: "Compared with v9.18.0 on 2026-12-09: unchanged apart from formatting and type hints."
- [ ] **Step 5:** The crate is green. Commit `fix(kfxgen): the two-point colour, the nesting figure, and fit_image at 9.18`.

## Part D: the owner's check and the default

### Task 7: Sign-off kit

**Files:** `docs/superpowers/notes/2026-12-09-native-kfx-phase5-outcome.md` (new).

- [ ] **Step 1:** Make two books into `.claude/signoff/` (git-ignored):
  - `deckle run gutenberg/<a book with footnotes>.epub --to .claude/signoff --converter native`;
  - a small EPUB with two math formulas and a `data:` picture, made in `.claude/signoff/`, run with `--converter auto --previewer /nonexistent` (a path that isn't a program reads as Previewer missing: `previewer.rs:153`).
- [ ] **Step 2:** Write the outcome note with the owner's checklist, one line each:
  - cover;
  - contents;
  - a footnote opens and returns;
  - page numbers;
  - X-Ray, if enabled;
  - the math book shows each formula as text;
  - the Kindle's "About this book" or the file's details, which show kfxgen's `book_id`, publisher "kfxgen" when the EPUB has none, and the KPR 3.98.0 audit entry;
  - a book in `en-GB` and one in `de-AT` both open, with the language right.
  
  Add test #88 for the desktop app, with a Kobo, PocketBook or reMarkable attached. Copy its steps from the phase 1 outcome note, lines 26-29.
- [ ] **Step 3:** Commit the note. **Stop:** the owner runs the checks and writes the results into the note.

### Task 8: `auto` as the default (only after Task 7's results say pass)

**Files:**
- `crates/deckle-core/src/pipeline.rs:102-116`;
- `crates/deckle-cli/src/lib.rs:1260,1290-1305`;
- `crates/deckle-cli/src/cli.rs:165,212,731,943,986`;
- `crates/deckle-app/src/commands.rs:160`;
- `apps/desktop/src/App.tsx:44`, `apps/desktop/src/converter.ts:7-11`;
- tests at `deckle-core/tests/it/pipeline.rs:1929`, `deckle-cli/src/lib.rs:7290`, `deckle-app/src/commands.rs:2350`, `deckle-cli/tests/it/converter.rs` (:97, :104, :414, :468, :498, :616, :683), and `apps/desktop/src/converter.test.ts:18`, `settings/Sending.test.tsx:23`;
- `docs/cli.md:50,83-91`, `docs/books.md:85-92,114-121`, `README.md:274-277,293-295`, `CHANGELOG.md`, and the spec's phase table.

- [ ] **Step 1:** Change each pinned test to expect `auto` when nothing is set. Rename `…defaults_to_previewer` to `…defaults_to_auto`, and `…unknown_word_reads_as_previewer` to `…as_auto`. Add `a_saved_previewer_word_is_kept`: settings.json holding `"previewer"` still reads as `Previewer`. Add `with_only_a_kobo_and_no_previewer_the_default_makes_no_kindle_copy`. Run: FAIL.
- [ ] **Step 2:** Implement:
  - `#[default] Auto`, and `DEFAULT_CONVERTER = "auto"`, `kindle_converter: "auto"`;
  - list `auto` first in `converter.ts`;
  - the five help strings say "else `auto`";
  - the hold at `lib.rs:1260` tests `c != KindleConverter::Native` (decision 6);
  - `MADE_BY_BUILT_IN` stays tied to `Previewer`.
- [ ] **Step 3:** Run `cargo nextest run --workspace` and `cd apps/desktop && pnpm build && pnpm test`: PASS.
- [ ] **Step 4:** Update the docs (cli.md, books.md, README, spec phase table). Add a CHANGELOG line: "New installs make Kindle books with the built-in converter and use Kindle Previewer only for books it can't convert. A saved setting is kept."
- [ ] **Step 5:** Commit `feat: the built-in converter is the default, with Previewer for what it can't convert`. Add the phase 5 result to the outcome note.

### Task 9: Ask once, on upgrade, whether to use the built-in converter

**Files:**
- `crates/deckle-app/src/commands.rs:80-160` (the `Settings` struct and its `Default`), and its tests;
- `apps/desktop/src/types.ts:241`, `apps/desktop/src/App.tsx:44-65,310-325,932`;
- `apps/desktop/src/converter.ts`, `apps/desktop/src/converter.test.ts`;
- new `apps/desktop/src/ConverterOffer.tsx` and `ConverterOffer.test.tsx`, following `Welcome.tsx`;
- `apps/desktop/src/locales/{en,de,es,fr,it,pt-BR}.json`;
- `docs/books.md`, `README.md` (the converter lines), `CHANGELOG.md`.

**Interfaces:**
- Consumes: `api.previewerStatus()` (`PreviewerStatus.found`), `api.getSettings()`, `saveSettings`, and the `auto` default from Task 8.
- Produces: the setting `converter_offer_seen: bool`, and `export function offerConverter(s: Settings, previewer: PreviewerStatus | null): boolean` in `converter.ts`.

- [ ] **Step 1:** Write the Rust tests in `commands.rs`:
  - `an_existing_settings_file_without_the_offer_key_has_not_seen_it`: `{"kindle_converter":"previewer"}` reads `converter_offer_seen == false`. The field needs its own `#[serde(default)]` (false); the struct-level default would give `true`.
  - `a_new_install_has_seen_the_offer`: `Settings::default().converter_offer_seen == true`.
  
  Write the `converter.test.ts` cases for `offerConverter`. It is true only when all of these hold: the setting is `"previewer"`, `converter_offer_seen` is false, `welcome_seen` is true, the settings are not damaged, and `previewer.found`. It is false when any one fails, and false while `previewer` is `null` (not yet known).
  
  Write `ConverterOffer.test.tsx`:
  - "Use the built-in converter" saves `kindle_converter: "auto"` and `converter_offer_seen: true`;
  - "Keep Kindle Previewer" saves only `converter_offer_seen: true`;
  - closing with Escape is the same as Keep.
  
  Run: FAIL.
- [ ] **Step 2:** Implement:
  - the field in Rust, `types.ts`, and `App.tsx` `DEFAULT_SETTINGS` (`true`, so nothing flashes before the file is read, as with `welcome_seen`);
  - `offerConverter`;
  - `ConverterOffer`, rendered in `App.tsx` beside `Welcome` when `offerConverter(settings, previewer)` is true.
  
  The words, as `t()` keys `converterOffer.*` in `en.json`:
  - title: "Make Kindle books without Kindle Previewer?"
  - body: "This version of Deckle can make Kindle books itself. It is faster and doesn't start Kindle Previewer. Books it can't convert yet still go to Kindle Previewer. The built-in converter is in beta."
  - buttons: "Use the built-in converter", "Keep Kindle Previewer"
  - note: "You can change this later in Settings → Sending."
  
  Draft the same keys in de, es, fr, it and pt-BR, and say in the commit message that those drafts are AI's.
- [ ] **Step 3:** Run `cargo nextest run -p deckle-app` and `cd apps/desktop && pnpm build && pnpm test`: PASS.
- [ ] **Step 4:** Update the docs:
  - `docs/books.md`: the converter section gets a sentence on the question.
  - README: the Kindle converter line says owners upgrading with Previewer are asked once.
  - CHANGELOG: "If Kindle Previewer is installed, the first start after this update asks once whether to make Kindle books with the built-in converter."
- [ ] **Step 5:** Commit `feat(app): ask once, after the update, whether to use the built-in converter`.
