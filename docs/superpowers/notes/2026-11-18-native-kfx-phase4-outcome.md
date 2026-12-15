# Native KFX, phase 4 (the built-in converter in the app): outcome

Date: 2026-11-18 to 2026-11-20. Branch `feat/native-kfx-phase4` (local, not pushed), from
`feat/native-kfx-converter`. Plan: `docs/superpowers/plans/2026-11-18-native-kfx-phase4-integration.md`.
Design: `docs/superpowers/specs/2026-11-10-native-kfx-design.md` ("Integration (phase 4)", and
its dated note of plan decisions 3 to 5). Gates: `2026-11-17-native-kfx-phase3-outcome.md`.

## Result

- **A reflowable EPUB becomes a Kindle book with no Kindle Previewer.** The built-in converter
  (beta), `deckle_kfxgen::epub_to_kfx`, runs `convert` and `generate` on a thread of its own
  (64 MiB stack) with a 300-second limit, and returns the KFX and its warnings, or a refusal
  (`Unsupported`, `TooLarge`, `TimedOut`, `NoContent`, `Invalid`) with the warnings said before
  it. If the converter stops unexpectedly, the book is refused with "the built-in converter
  stopped on this book" and the caller goes on. Tasks 1 to 5.
- **It is finished like a Previewer book.** `deckle_kfx::convert::kfx_to_kfx` runs the steps
  `kpf_to_kfx` runs after its KPF-only ones (metadata, approximate pages, rebuild, write, asset
  id, size warning), through one shared function; `kpf_to_kfx` stays byte-exact on its tests.
  Task 6.
- **The pipeline, the queue and the finish step take it.** `RunOptions.kindle_converter`
  (`previewer` default, `native`, `auto`) and `route()` pick the converter per book; the
  built-in book is `converted.kfx` in the work folder and `book.kfx` in a queue entry;
  `PREPARED_VERSION` stays 1, and an older Deckle that meets a `book.kfx` entry ships its
  `fallback.kfx` (run with the older build in the Task 8 review). `normalize` runs unchanged
  before the converter: cover, wide picture, synthesized contents, pop-up notes, title and
  author, embedded font and language reach the built-in book (seven tests). Tasks 7 to 9.
- **The command line and the app.** `--converter` on `run`, `convert`, `kindle upgrade`,
  `library reprocess` and `digest run`; `DECKLE_KINDLE_CONVERTER`; the app's setting
  (**Settings → Sending → What makes the Kindle book**), saved as `kindle_converter` and passed
  to every run and every CLI process the app starts. No reflowable book waits for Previewer any
  more; a fixed-layout EPUB or comic still needs it. Tasks 10 and 11.
- **Documents.** README, `docs/books.md` (a section on the built-in converter), `readers.md`,
  `docker.md`, `daily.md`, `cli.md`, `how-it-works.md`, the CHANGELOG, and the design's dated
  note. Task 12.
- **Not checked on a real Kindle.** Every check above ran against fixtures, the nine Gutenberg
  books and the readers in `deckle-kfx` and `deckle-readership`. The device check is the
  owner's (below).

## Measured limits

Release build, live heap through `epub_to_kfx` unless named; M-series Mac, not a quiet machine.
Figures are from the Task 5 builder and its three reviews (ledger), not re-run in Task 12.

| What | Figure |
|---|---|
| Largest peak of a book at one limit that converts | 969 MB (one over: refused at 977 MB) |
| One paragraph of 170,000 alternating runs (the run limit's worst shape) | 961 MB (re-review: 962 MB) |
| Hidden vertical text at the node limit (phase 3 gate 7) | 970 MB |
| A book at every limit at once | 2,580 MB live heap, about 3.8 GB as the system counts it; bounded by a test at 2,800 MB |
| The app's own use for a book at one limit (system figure) | up to about 2.1 GB |
| Finishing (`kfx_to_kfx`) | about 2.0 times the KFX above its size: 197.1 MiB for a 65.5 MiB book; 256 MiB of pictures with 256 MiB of fonts 1,073 MB |
| Time limit | 300 s; the longest stretch without a check is about 1.7 s (one drawn picture) |
| A file at the 1,024-entity-declaration cap, worst names | 8.1 to 14.4 s to parse (test bound 30 s) |
| Corpus margins (largest of the nine books against each limit) | blocks 43 times, run units 120 times, styles 75 times |

The limits themselves are in `crates/deckle-limits/src/lib.rs` and `docs/books.md` ("Size
limits"). Plan decision 1 (1 GiB for the largest accepted book) became "1 GiB for a book at any
one limit" by the Task 5 ruling: a book at every limit at once is measured and bounded, not
held to 1 GiB.

## The full run (Task 12)

At `bfbb41cb` (the last code commit), 2026-11-20, M-series Mac, load average 3 to 7 from other
processes. On this machine the first start of any newly built program took 55 to 190 s (the
system checking it), so the test programs were built once (`cargo test --workspace --no-run`),
started once each, and then run directly from their packages' folders, as `cargo test` runs
them. Builds used `CARGO_INCREMENTAL=0`: with incremental builds `deckle-core` stopped making
progress under clippy.

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets` | no warning, no error |
| Workspace tests (debug, every package) | 3,717 passed, 30 failed, 82 ignored on the first run; after re-running the failures alone, 26 failed (below) |
| `pnpm build`, `pnpm test` (`apps/desktop`) | build clean; 53 files, 372 tests passed |
| Ignored tests, release, with the corpus (`-p deckle-kfxgen -p deckle-limits --features deckle-limits/xml -- --ignored --test-threads=1`) | 68 passed (kfxgen 1 + 66, limits 1), 0 failed, 527 s |

Per package (passed, then failed and ignored where not 0): kfxgen 685 (lib 161, it 524; 67
ignored); limits 55; kfx 88; core 543, 2 failed; cli 350, 1 failed; app 168, 4 failed;
digest 1,115, 9 failed; server 47, 2 failed; readerserver 54; readership 90; comic 36; cover
13; docx 25; fb2 21; highlights 34; library 102, 1 failed; markdown 7; mobi 45; morgue 40;
odt 24; pdf 36, 11 failed; rtf 31; shelf 17; transport 17; txt 24; wordwise 10; xray 29;
wordwise-build 11; desktop 0. No doc-tests: every code block in the docs is marked `text`.

The failures:

- **PDFium is not installed on this machine (25 tests).** Each fails reading a PDF with "needs
  the PDFium library": core `comic::a_scanned_pdf_imports_as_a_fixed_layout_book_of_its_pages`
  and `pipeline::a_text_pdf_runs_through_the_whole_pipeline_with_a_quality_note`; cli
  `bind::binds_an_epub_a_word_document_a_text_file_and_a_pdf`; app
  `commands::tests::a_pdf_row_shows_the_reflowed_metadata_and_a_scan_reads_as_fixed_layout`;
  digest's 9 PDF and puzzle-book read-backs (`build::every_screen_lays_the_paper_out`, two
  `build::the_pdf_edition_reads_back_…`, six in `puzzle_book`); library
  `library::a_pdf_is_kept_as_it_is`; pdf's 10 `convert` tests and
  `engine::tests::only_the_page_being_cut_stays_rendered` (`not_a_pdf_is_unreadable` too:
  `convert` asks for the engine before it opens the file). The branch changes none of the
  digest, library, pdf or server crates.
- **Passed when re-run alone (4 tests).** app `dispatch::web_mode_schedule_shows_as_on_everywhere`
  and `dispatch::web_mode_schedule_set_writes_config`; server
  `serve::over_http::serve_with_password_answers_http` and `serve_keeps_ui_when_daemon_fails`
  (both waited 60 s for `deckle-web`'s first start; 46 of 46 passed on the re-run).
- **Failed alone too (1 test).** app `daily::tests::daily_run_emits_daily_finished` writes a
  new shell script and waits 30 s for it. Here, starting a newly written script took 86 s the
  first time and 0.1 s the second (measured), so the test times out twice in a row; earlier
  tasks saw it pass alone. Recorded as this machine, not the code; not re-run on another one.

## Timings: the nine books through `deckle run --converter native`

Release build of `deckle` at `bfbb41cb`, M-series Mac, 2026-11-20, one run each, load average
about 6 (other processes). Each book ran as `deckle run <book>.epub --converter native --to <new
folder> --json`, with a new empty `HOME`, `DECKLE_PREVIEWER` set to a path that does not exist,
and no network setting on. The time is the whole command, from start to exit: inspect,
normalize, the built-in converter, finishing and delivery to the folder. Every book exited 0 and
wrote one `.kfx`; none had an error. The outputs were deleted afterwards.

| Book | Pictures (with the cover) | Wall time (s) | `convert` stage (ms) | Output (bytes) |
|---|---|---|---|---|
| pg11 | 1 | 0.14 | 90 | 351,803 |
| pg23 | 1 | 0.10 | 54 | 556,531 |
| pg43 | 1 | 0.09 | 52 | 431,233 |
| pg55 | 1 | 0.17 | 123 | 561,559 |
| pg74 | 167 | 0.95 | 450 | 17,070,877 |
| pg76 | 178 | 1.02 | 518 | 16,581,204 |
| pg84 | 1 | 0.23 | 110 | 852,064 |
| pg86 | 227 | 1.40 | 624 | 26,624,496 |
| pg98 | 33 | 0.77 | 435 | 8,584,649 |
| all nine | | 4.86 | | |

Goals (design goal 2): all nine under 39 s (4.86 s); each text-only book (pg11, pg23, pg43, pg55, pg84: no picture but the
cover) under 2 s (slowest pg84, 0.23 s). Both met. Each report carried the image-alt audit's existing "skipped: XML with
DTD detected" lines from `normalize`, which come before the converter and are not new.

## Gates

From the phase 3 note, "Before phase 4 calls `convert`":

| # | Gate | State |
|---|---|---|
| 1 | Resolver cost (about 33 µs an element; a large book a minute or more) | Time bounded by the 300 s limit: closed in task 3. The per-node cache: phase 5 |
| 2 | `Resolver::charge` rounds small charges down | Closed in task 5: held copies of short keys stay under 1 GiB through the run and node limits (844 MB and 600 MB measured); the rounding itself is unchanged |
| 3 | The XML parser's stack | Closed in task 4: the converter runs on a 64 MiB thread; a 257-level file converts when called from a 2 MiB thread in a debug build |
| 4 | `fit_image` read at Calibre 8.12, not 9.18 | Phase 5 (a read, before `auto` is the default) |
| 5 | fontTools version for WOFF | Carried, documented |
| 6 | Unicode 16 against 17 (28 code points) | Carried, documented |
| 7 | Peak memory with vertical marks | Closed in task 5 (970 MB at the node limit) |
| 8 | `string_value` in `epub/package.rs` not budgeted | Closed in task 2 |
| 9 | Budget margin | Closed in task 5 (corpus margins above) |
| 10 | JPEG decode memory outside this crate | Carried, documented (outside this crate) |
| 11 | The model built by copying every chapter; peak; cancel; blocks counted in the walk | Closed in tasks 2 (moves, blocks in the walk), 3 (cancel) and 5 (limits) |
| 12 | Warnings have no size cap | Closed in task 1 (1,000 lines, 200 characters of book text each) |
| 13 | Warnings lost with an error | Closed in task 1 (`convert_into`) and task 4 (`Failure.warnings`) |
| p2-1 | A fallback when the converter refuses | Closed in task 7: under `auto` (and the default with Previewer) Previewer makes the book; otherwise the refusal is the run's error |
| p2-2 | The many-attribute tag read as HTML | Closed in task 3 (the deadline is checked in the HTML piece loop) |
| p2-3 | A stylesheet parsed again for every file that links it | Phase 5 (time bounded by the 300 s limit; memory not re-measured) |
| p2-4 | Item 2's worst case | Closed in task 3 (time limit) |
| p2-5 | The limits add up | Closed in task 5 (1 GiB a limit; all at once measured and bounded) |
| p2-6 | The OPF has no size check | Closed in task 2 |
| p2-7 | The attribute scan can refuse a file Calibre reads | Carried, documented |
| phase 1 | Test #88 in the running desktop app | Phase 5 (not run in this phase) |

From the phase 3 addendum, "Gates for phase 4 this move added":

| Gate | State |
|---|---|
| A span margin of 39 to 308 digits fails the book | Carried, documented (`DIVERGENCES.md`) |
| The CSS layer's two-point colour | Phase 5 |
| A debug build stops reading a file 134 to 257 levels deep on a 2 MiB thread | Closed in task 4 |
| A book of many pages keeping one large listing is refused | Carried, documented |
| `docs/books.md`'s nesting sentence against the 257-level figure | Phase 5 (not checked in this phase) |
| The transparent-PNG blend follows Qt's arithmetic as fitted | Carried, documented |
| The conversion's time is not limited | Closed in task 3 |
| The worst accepted book (2.42 to 2.84 GB) | Closed in task 5 (one limit under 1 GiB; all at once 2,580 MB) |
| `Dom`, `File` and `Book` are not `Sync` | Closed in task 4 (a book is read and converted on one thread) |
| A 16-bit PNG refused from about 48.8 megapixels | Carried, documented (`docs/books.md`) |
| A drawn picture within 1,920 px costs 1.7 s; a palette PNG with a second PLTE kept | Carried, documented (time bounded by task 3) |
| Compressed chunks in JPEG, GIF and WebP read, not run | Carried, documented |

## Rulings that changed behaviour

- **Previewer books: text in paragraphs that hold inline elements (Task 6).** `content_runs` and
  the page finder read the text of a paragraph that holds pictures or other inline elements as
  the book's position map gives it, as kfxlib does. For a Previewer book with such paragraphs,
  page positions and X-Ray, Word Wise and Who's who positions can move by a few characters from
  a copy sent by an earlier version; sending again makes book and sidecars together. No
  Previewer fixture holds text this way; that Previewer writes such offsets for inline pictures
  was read, not run. In the CHANGELOG.
- **`auto` falls back on every refusal (Task 7),** not only unsupported content: a size limit,
  the time limit, an empty or unreadable book too. A Previewer that is set but won't start stays
  an error; under `auto` a refused book then fails with the refusal and one warning.
- **The run limit is 170,000 units, and each place links lead to costs one (Task 5).** A word
  in italics or a link counts once, a picture among words twice, a note marker three times,
  each distinct link target once more. 250,000 units let one paragraph of runs pass 1 GiB in the
  generator.
- **The entity limits (Task 5).** Every XML parse that allows a DTD counts the text a DOCTYPE's
  entities make (16 MiB) before parsing, and refuses more than 1,024 entity declarations. The
  check sits in `deckle_limits::parse_xml`, which FB2, ODT and MOBI reading use too.
- **The Daily and the Inbox without Previewer (Task 10).** Under the default with no
  Previewer, a Kindle copy is made when a Kindle is known (bound paper, a Kindle entry in
  `[sync.devices]`, a profile in the app's device list, one plugged in) or when nothing else
  takes the paper or the book; `native` and `auto` always make it. A home with only a Kobo,
  PocketBook, reMarkable, email or export folder gets what it got before.
- **The saved setting is read by the command line (Task 10).** `converter()` reads the flag,
  then `DECKLE_KINDLE_CONVERTER`, then the app's `settings.json` key `kindle_converter`, then the
  default. Scheduled papers and the watcher pass no environment, so this is how they follow the
  owner's choice.
- **"Send rest" (owner's decision, Task 11).** With Previewer missing, a batch holding
  fixed-layout books is not refused whole: the other books send, and each fixed-layout book
  fails on its own row.
- Also: the converter's warnings reach a run as 20 lines plus a count (Task 7); built-in
  conversions in one process run one at a time, and two processes can each run one (Task 7); the
  install hint "Kindle Previewer can convert this book if you install it." follows only
  unsupported content, from one test in `deckle-core` (`previewer_could_convert`), and in the app
  only on macOS and Windows (Task 11).

## Parked

- From the ledger: further memory shapes no limit counts yet (hunting stopped after the third
  Task 5 review); the per-run cost of a long paragraph in the generator (about 4.1 KB a run plus
  1.5 KB a run of the longest paragraph); `oeb.rs` treats a page refused for its entities as
  missing before `book.rs` refuses the book.
- Task 9: a detailed photo that `normalize` writes as a PNG over 1 MiB is re-encoded again by
  the converter (not tested; changing `normalize` would change Previewer books); the book style
  presets were not run under the built-in converter.
- Task 1: picture warnings gathered before the picture step itself refuses are dropped
  (`DIVERGENCES.md`).
- Task 6: the inline-item offset reads as no character, as kfxlib's `extract_position_data`
  does, not as U+FFFC; the choice goes to the final review by name.
- Task 7: the conversion lock is per process: the app, `digest watch` and `digest run` can
  each convert one book at once (about 3 GiB for three limit-sized books).
- Task 10: a command-line-only home with a Kindle no signal sees gets the old "no Kindle copy"
  note until the Kindle is named, plugged in during a run, or `native` is chosen; the e-reader
  prefixes (`kobo/`, `pocketbook/`, `remarkable/`) are a list of what is not a Kindle;
  `detect_kindle()` runs on each Inbox scan under `watch` in that one case (0.84 ms a call).
- Task 11: `previewer_could_convert` matches the end of the error text; the platform check is
  compile-time; no end-to-end Kitchen Book test.
- Partly closed: the Task 10 review's first finding (every home without Previewer got a Kindle
  copy) was closed in two rounds; the second fixed homes whose `[sync.devices]` holds only an
  e-reader.

## After the final review

The whole-branch review (2026-11-20) found the Daily's weather page refused by the built-in
converter. One pass then changed:

- **The Daily converts.** A new test (`deckle-cli`, `own_books`) puts every page of a fixture
  paper (regular and large print), its long read, the shelf and puzzle pages and a Kitchen Book
  through the built-in converter, page by page and whole. Before: only the weather page was
  refused, "pictures in a table cell" (the five columns) and, in large print, "a picture in a
  list item". Porting either was larger than this pass, so `digest run` converts the paper with
  the strip written a line a day, its picture first, when the built-in converter makes the
  Kindle copy (`Gathered::for_built_in_converter`, `kindle_paper`). Previewer, the exports, the
  e-readers, email and the Morgue get the paper as before.
- **Short lines in a table cell** (three short paragraphs with no gap) converted to an internal
  error; the port now ignores the converter's `tight` mark on a cell paragraph, as kfxgen does.
- **One warning on a book made because Previewer is missing,** under the default:
  "convert: made by the built-in converter (beta); Kindle Previewer is not installed". The
  command line's once-per-run note is now said only when no book's warning says it.
- **Wording:** a KFX missing a part names it in words; under `auto` the fallback warning says
  "trying Kindle Previewer"; `paper_options` takes the converter.
- **Deferred:** `previewer_could_convert` still matches the end of the error text; `RunReport.kpf`
  keeps its name for a built-in `.kfx`; waiting for the conversion lock has no time limit; two
  processes queueing one book share one `.part` folder. A paper sent again from the Morgue
  whose kept KFX is gone is converted from the kept EPUB, which has the five columns: without
  Previewer that resend is refused.

## Phase 5

- **Device sign-off on a real Kindle** (the owner's): one built-in book, checked for cover,
  contents, a footnote, page numbers and X-Ray if enabled, before the beta is described to
  anyone as usable. Also look at what built-in books keep from kfxgen: its `book_id` beside
  Deckle's ASIN, publisher "kfxgen", and the KPR 3.98.0 audit entry. The built-in converter
  writes only the main language (`en-GB` becomes `en`, as calibre's `canonicalize_lang` does);
  finishing then writes the full tag (`de-AT` in the Task 9 test). Check the Kindle reads both.
- The alt-text fallback: unsupported content converted as its text or alt text (math first),
  for `auto` without Previewer.
- The resolver's per-node cache (gate 1).
- `auto` as the default.
- Gate 4 (`fit_image` at 9.18), the two-point colour, the stylesheet parsed once per path,
  `docs/books.md`'s nesting sentence against the 257-level figure, test #88 in the desktop app.
