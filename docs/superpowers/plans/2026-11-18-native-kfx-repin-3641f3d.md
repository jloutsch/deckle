# Native KFX: move the port to kfxgen `3641f3d`

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task.

**Goal:** `crates/deckle-kfxgen` gives what kfxgen `3641f3d` gives, where it now gives what `ad38ec8` gives.

**Architecture:** No new structure. Each task ports one kfxgen commit into the stage that owns it, against a recorded reference.

**Tech stack:** as phase 3 (Rust, the recorded fixtures, `tools/ref/kfxgen_models.sh`).

**Spec:** `docs/superpowers/specs/2026-11-10-native-kfx-design.md`; procedure in `fixtures/kfxgen/README.md`, "Moving to a new kfxgen commit".

## Global Constraints

- Authority: kfxgen at `3641f3d`, read only (`git -C <kfxgen checkout> show 3641f3d:plugin/kfxgen/<file>`, `git show <sha>` for a commit's diff). Nothing is written in the kfxgen repository.
- The model is the contract: key order, None against absent, int against float, float bits.
- Calibre runs only through `tools/ref/kfxgen_models.sh` with `KFXGEN_REF=3641f3d`, one conversion at a time, only on `fixtures/kfxgen/sources/*.epub` and the nine Gutenberg EPUBs. No agent reads, lists or runs anything over any other book collection.
- Input is a stranger's EPUB: every new loop or copy a book can enlarge is charged to an existing budget or bounded by one; no native recursion on nesting.
- Smallest complete change. TDD: the failing test first.
- Each task runs the README's two checks on the Python it ports: text patterns, and every raise.
- A deliberate difference from kfxgen goes in `crates/deckle-kfxgen/DIVERGENCES.md` with its smallest input; an entry the new commit closes is removed.
- Before each commit: `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test -p deckle-kfxgen -- --test-threads=4`.

## Review Focus

- A value that used to raise and now returns something: the port's tests that expect the raise (`inline_style.rs`, `spacing.rs`, `tables.rs`, `pictures.rs`) must change with it.
- Span margins reach the generator: a run's margin beside a cut (a page break inside a run).
- A file nested past 200 levels: the flattening happens before the walk, so budgets and ids must see the flattened tree.
- Transparent PNGs: the palette case can be byte-identical; the alpha case only in format and size.
- The corpus: pg74 and pg98 changed; the other seven books must stay byte-identical.

---

### Task 1: Recorded references for the eight commits

**Files:** `tools/ref/make_convert_epubs.py` (and `make_cascade_epubs.py` if a source needs it); new `fixtures/kfxgen/sources/*.epub` and their `models/`, `cascade/`, `convert/` folders; `fixtures/kfxgen/README.md`; the fixture lists in `crates/deckle-kfxgen/tests/it/`.

- [ ] **Step 1:** For each commit with no recorded reference (`62ea586` display inline, `6b1512e` span margins, `dc001b1` contents heading over its own entries, `2c1e339` transparent PNG in both palette and alpha form, `6fe3d9e` id after a rule at a cell's end, `b6d1fa5` the four unreadable CSS values in each place they are read, `3641f3d` a file nested 201 and 300 levels), add the smallest hand-made source that reaches the changed lines. Prefer one source per commit; name it for the behaviour.
- [ ] **Step 2:** Record each (`KFXGEN_ONLY=<name>` plain, `--cascade`, `--convert`, `KFXGEN_REF=3641f3d`). Confirm from the dump that the changed lines ran (the model shows the new behaviour).
- [ ] **Step 3:** Add the sources to the tests' lists. The tests that compare the port with them fail; record which and why. Move the script's and tests' default commit to `3641f3d`.
- [ ] **Step 4:** Commit (the suite is red for the new sources; say so).

### Task 2: A span's own left and right margin (`6b1512e`)

**Files:** `convert/inline.rs`, `convert/inline_style.rs`, `generate/` (run margins and the strip at a cut); tests beside them.

- [ ] **Step 1:** Tests: the new source's inline dumps, model and KFX; pg74 and pg98 in the corpus. FAIL ("a span flag").
- [ ] **Step 2:** Port the converter side (the run's `run-margin-left` / `run-margin-right`) and the generator side (`native_generator.py`'s run margins and what a cut strips).
- [ ] **Step 3:** PASS; corpus nine books 0 differences. Commit.

### Task 3: A div, p or heading set `display: inline` (`62ea586`)

**Files:** `convert/blocks/walk.rs`, `convert/inline.rs`; tests.

- [ ] **Step 1:** Test: the new source's blocks, inline dumps and model. FAIL.
- [ ] **Step 2:** Port: such an element is walked as a span and runs into its words. `extract_blocks_from_html` is now a wrapper over `_extract_blocks`; keep the port's entry point as it is unless the wrapper does work.
- [ ] **Step 3:** PASS. Commit.

### Task 4: Values kfxgen could not read, and an id at a cell's end (`b6d1fa5`, `6fe3d9e`)

**Files:** `convert/inline_style.rs`, `convert/blocks/spacing.rs`, `tables.rs`, `convert/pictures.rs`; `DIVERGENCES.md`.

- [ ] **Step 1:** Tests: the two new sources; rewrite `inputs_kfxgen_raises_on_are_raised` and the three tests that expect a dropped file to expect what `3641f3d` returns for each of the four values in each place read. FAIL.
- [ ] **Step 2:** Port both. Remove `Raised` paths nothing reaches any more, and the DIVERGENCES entry the cell-id fix closes.
- [ ] **Step 3:** PASS. Commit.

### Task 5: A file nested past 200 levels keeps its text (`3641f3d`)

**Files:** where kfxgen flattens (before the walk); `DIVERGENCES.md`.

- [ ] **Step 1:** Tests: the new source at 201 and 300 levels; a built-in test at the reader's own nesting limit; cost test for the flattening. FAIL.
- [ ] **Step 2:** Port the flattening with an explicit stack; charge what it copies. Rewrite the DIVERGENCES section on deep nesting to what is true now.
- [ ] **Step 3:** PASS. Commit.

### Task 6: A contents heading over its own entries; the linear rebuild (`dc001b1`, `fc578fd`)

**Files:** `convert/contents_page.rs`, `convert/assemble.rs`; `tests/it/data/contents_page_probe.json`.

- [ ] **Step 1:** Tests: the new source; regenerate the probe file's cases from kfxgen's functions at `3641f3d` and add cases for the kept heading. FAIL where behaviour changed.
- [ ] **Step 2:** Port `dc001b1`. Read `fc578fd`: if it changes any output on a crafted case, port that; if it changes speed only, change nothing and say so.
- [ ] **Step 3:** PASS. Commit.

### Task 7: A transparent PNG is drawn onto white and stays a PNG (`2c1e339`)

**Files:** `convert/images.rs`; `DIVERGENCES.md` ("The book's pictures and cover").

- [ ] **Step 1:** Tests: the new source, palette form byte-identical, alpha form by format and size (Task 18's picture rule). FAIL.
- [ ] **Step 2:** Port `image_optimize.py`'s change, inside the existing picture limits.
- [ ] **Step 3:** PASS. Commit.

### Task 8: The pin, the notes and the whole run

**Files:** `KFXGEN_COMMIT` in `convert/mod.rs`, `NOTICE`, `DIVERGENCES.md`, the phase 3 outcome note (a dated addendum), `fixtures/kfxgen/README.md`.

- [ ] **Step 0:** kfxgen `d43b54f` (#793, a tab's stop found without walking back; `inline_style.py` +8 -4) came after this plan was written and changes speed only. Record everything again at `d43b54f` (plain, `--cascade`, `--convert`, the corpus): nothing but the commit fields may change. If anything else changes, stop and report. The pin this task writes is `d43b54f`.
- [ ] **Step 1:** Move every remaining "at `ad38ec8`" statement that is now about the new pin.
- [ ] **Step 2:** Full suite, the release run of the ignored tests, the corpus (nine books, 0 model differences, KFX identical), `cargo clippy --workspace --all-targets`.
- [ ] **Step 3:** Addendum to the outcome note: what moved, the new sources, timings, anything left open. Commit.
