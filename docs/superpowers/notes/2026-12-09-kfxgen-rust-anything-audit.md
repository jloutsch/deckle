# kfxgen port audited with rust-anything: outcome

Date: 2026-12-09. Issue: jloutsch/deckle#113 (part 1, steps 1 to 6; each step's details are in
the issue's comments). Audited: `deckle-kfxgen` on `feat/native-kfx-converter` (`921ad7b9`,
phases 1 to 4) against kfxgen `90e8054`. Tool: rust-anything 5.2.0. The audit's harness lived
in a scratch worktree and was not committed; kfxgen was used only through a `git archive`
export.

## Verdict

**No-go on converting kfxgen again in full (part 2 as written). Go on two smaller things:
bring the current port up to `gate`'s rules in place (about 1.5 days), and a one-unit trial
of rust-anything's own conversion to measure it against ours (about 1 day).**

The current port matched kfxgen on every recorded case it could take. The gaps the audit found
are missing comments and missing tests, which can be added to the port as it is. A full
reconversion would cost an estimated 15 to 25 working days. It would also have to reach the
byte-identical output this port already has, and rust-anything can't record the units that read
Calibre's book objects without a workaround nobody has tried.

## What was found

### Recorded cases (step 4)
kfxgen's `inline_style.py` was recorded with `rust-anything record --from-tests`: 11,285 cases
covering 97% of its lines. Each case was replayed against the port's Rust:

| | Cases |
|---|---|
| Compared, across 38 functions | 7,295 |
| Same answer as kfxgen | 7,278 |
| Different, none a port bug | 17 |
| No counterpart in the port, by design | 1,833 |
| Generated input of a type the port never receives | 2,157 |

The 17 differences:
- 14 are a rust-anything fault: it replays a `frozenset` as a `set`, and kfxgen raises on that.
- 1 is the harness, which passed `None` where the port takes a resolved style.
- 2 are `page_bidi` on "blocks" that aren't blocks, which the book model never holds.

The 1,833 cases with no counterpart are equations and pictures inside a paragraph's text, which
the port refuses (Previewer makes those books under `auto`), and `without_ruby`-style functions
that the port's typed flags make unnecessary. The port never panicked.

### More recordings: `font_table.py` and `image_optimize.py`
Recorded the same way after step 5. kfxgen's tests that use each module all passed (1,277 and
82; the picture tests need Pillow 13.0.0, which kfxgen's `requirements-dev.txt` pins).

- **`font_table.py`:** 1,217 cases, 55% of its lines. The rest of the file reads Calibre's book
  objects, which can't be recorded. Of 98 cases the port's functions take, 96 match:
  - `normalize_family` (23), `parse_weight` (22), `parse_style` (16), `extract_src_urls` (15)
    and `emitted_name` (12) all match;
  - `sfnt_from_woff` at kfxgen's 50 MiB cap: 4 WOFF fonts unpack to exactly the bytes
    fontTools writes, and 4 damaged fonts are refused by both. This checks the hand-written
    copy of fontTools found under step 5;
  - the 2 that differ are valid WOFF2 fonts, which kfxgen unpacks and the port refuses by
    design ("can't do WOFF2 fonts yet").
- **`image_optimize.py`:** 1,219 cases, 57% of its lines. Not compared function by function:
  the port does the same work in a different split inside `convert/images.rs`, with no function
  matching kfxgen's `cmyk_to_rgb`, `gif_to_png` or `optimize_image`. The fixture tests already
  compare its pictures with kfxgen's byte for byte.

### `gate`'s rules (step 5)
Checked by reading the code and with `cargo llvm-cov`. `gate` itself wasn't run: the port wasn't
made with `bridge`, so `gate` has no crate to check.

| Rule | Result |
|---|---|
| No `unwrap`/`expect`/`panic!` where kfxgen raises, unless marked `// INFALLIBLE:` | 119 sites. None found reachable from a bad book, none marked. |
| No silent defaults | None found in the 20 of 125 read. |
| No hand-written copies of library code | One: `convert/font_table.rs` copies fontTools' WOFF unpacking to match its bytes. |
| Every place kfxgen fails on purpose reached by a test | Of the 17 places the port raises where kfxgen does, 12 reached. Of all 259 failure sites, 174. The other unreached ones are the port's own refusals (26 `Unsupported`, where kfxgen converts the book) and model checks (41), which this rule doesn't cover. |
| At most 3× the original's lines plus 50 | 2.5× (45,579 against 17,934). |
| No `unsafe` without SAFETY; no `unimplemented!` | None of either. |

A panic can't crash Deckle: `run.rs` turns it into `Refusal::Invalid`, and under `auto` the book
goes to Previewer. Line coverage of `src/` is 95.9%.

### Test findings outside the rules
- **Two timing tests fail when many tests share one process.**
  `a_table_of_20000_cells_converts_under_the_cost_limit` and
  `many_pictures_and_svg_parts_take_linear_time` take 0.7 s and 0.9 s of CPU alone in a release
  build. Run as threads of one `cargo test` process with four other heavy tests, they take 5.1 s
  and 5.6 s of CPU, over the 5 s release limit. Machine load isn't the cause: the extra time is
  CPU time on their own thread, which suggests contention inside the process, most likely for
  the memory allocator (not proven). Under `nextest`, which runs each test in its own process
  and is what CI and this repository's checks use, all six pass every time, in parallel, in
  about 1.1 s. No change is needed. Run coverage with `cargo llvm-cov nextest` to avoid the
  problem.
- **Six timing tests fail under coverage instrumentation,** at 11 to 52 s. That's expected, but
  it means `cargo llvm-cov` needs `--ignore-run-fail` to write its report.

### What rust-anything can and can't do here (steps 2 and 3)
- `analyze` splits kfxgen into 18 units: 6 ready, 11 caution, 1 blocked. The blocked one,
  `kp_calibre_converter.py`, is the Previewer path, which Deckle doesn't need.
- `record` works on plain-value units, with a stand-in for `calibre.customize.conversion` on
  `PYTHONPATH`. Use `--from-tests`: kfxgen has no type hints, so 47% of rust-anything's generated
  inputs only raise errors.
- `record` hasn't been tried on units that take Calibre's book objects (`convert_oeb_to_kfx`, the
  extractors, `font_table.py`'s `Stylizer`). It would need Calibre's Python, and rust-anything has
  no setting to choose the interpreter.
- Faults to report to rust-anything, if wanted:
  - a `frozenset` is replayed as a `set`;
  - there is no setting for the Python interpreter.

## Why no-go on a full reconversion

1. **No defect to fix.** Every recorded case the port could take matched. The port's own checks
   are already stricter at the output: every fixture and corpus book comes out byte-identical to
   kfxgen's.
2. **Size.** kfxgen has about 22,000 code lines Deckle would need ported (17,271 in the
   plugin's own files without the Previewer path and equation drawing, 4,954 in `kfxlib_minimal`). `converter.py` (8,205)
   and `native_generator.py` (7,248) are each one unit. The first port took about 10 working days
   (2026-11-10 to 11-20). Redone one unit at a time, with a recording, `diff`, `gate` and the
   user's go-ahead before each next unit, an estimated 15 to 25 working days.
3. **The hardest part isn't recordable as it stands.** The book reading (our phase 2) works on
   Calibre objects. Recording it would first need a `calibre-debug` shim, untried.
4. **The audit's gaps can be fixed in place,** for about a fifth of the cost.

## Recommended instead

| Work | Estimate |
|---|---|
| `// INFALLIBLE: <why>` on the 119 panic sites, or `Err` where a reason doesn't hold | 0.5 day |
| Tests for the 5 unreached places where kfxgen raises | 0.5 day |
| Optional, not a `gate` rule: tests for the port's 26 unreached `Unsupported` refusals | 1 day |
| Record `font_table.py` and `image_optimize.py` with `--from-tests` and replay them, as for `inline_style.py` | 0.5 day (done: see above) |
| **Total** | **about 1.5 days, 2.5 with the optional tests** |

Then, optionally, a **one-unit trial of part 2**: `bridge`, port and `gate` `inline_style.py`
with rust-anything on its own branch, reusing the 11,285 recorded cases. Compare it with
`convert/inline_style.rs` on lines, speed and what each set of checks catches. About 1 day. If
the trial's port is clearly better, part 2 can go ahead unit by unit with that evidence. (Done:
see "The one-unit trial" below.)

## The one-unit trial (2026-12-09)

`inline_style.py` was bridged, recorded and ported with rust-anything 5.2.0 on a kfxgen 90e8054
export (the scratch folder `.claude/trial113`, ignored by git). It took about an hour and a
half, setup included, not the day estimated above.

- **Behaviour:** 11,285 of 11,285 recorded cases match, and so do the 269 fresh inputs `gate`
  draws. The port in Deckle matched 7,278 of the 7,295 it can be compared on (step 4).
- **`gate`:** every check passes but "literals". All 19 values it flags are constants the
  original also writes, in hex: the CSS colour table, `BLACK` (`0xFF000000`), and the
  bridge's own `"Infinity"` marker. The check doesn't read Python's hex literals. Nothing was
  added to pass it.
- **What the port is:** 2,478 lines (gate counts 2,152 of code, 2.4x the original's 881). The
  first third is a model of Python's values: equality, hashing, iteration, `in`, `str()`,
  `float()`, `int()`. It is there because the functions are untyped and the recorded inputs
  include an int where a set belongs. Matching Python's `TypeError` on those needs the model.
  Every function takes and returns JSON-encoded Python values.
- **Against `convert/inline_style.rs`:** about the same size (2,125 lines). Deckle's takes
  typed values (`Resolved`, the flag enums) and refuses by type what the trial's port has to
  model. The trial's port is a drop-in for kfxgen's Python callers, but Deckle's generator
  couldn't call it without converting every value in and out of that encoding.
- **Speed:** not measured. `bench` fails before timing anything, on the same fault as below.

rust-anything faults met in the trial, for the record: a `frozenset` inside a set decodes as an
unhashable `set` (14 cases record that error, and `bench` stops on it); `gate`'s literal check
doesn't read Python hex literals; and there is no setting for which Python to use (`PATH` has
to be changed).

**Verdict:** the no-go above stands. A full reconversion would give a Rust library shaped like
Python's values, which Deckle would still need a typed layer over: the layer the current port
already is. What rust-anything adds is the recordings: replayed against Deckle's port, they
found what this note lists.

## Correction (2026-12-09)

The first version of this note counted 31 unreached failure sites as mirroring kfxgen:
5 raises and 26 `Unsupported`. Only the 5 raises mirror kfxgen. `Unsupported` is the port
refusing a book kfxgen converts, so `gate`'s rule about the original's failures doesn't cover
it. The table and the estimate above are corrected.

It also said two timing tests "depend on machine load". They fail only when many tests share
one `cargo test` process; under `nextest` they pass. That finding is corrected above, and its
0.5 day dropped from the estimate.
