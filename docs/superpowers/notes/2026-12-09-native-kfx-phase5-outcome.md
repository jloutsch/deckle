# Native KFX, phase 5 (what phase 4 left open): outcome

Date: 2026-12-09. Branch `feat/native-kfx-phase5`, from `e5c0ef45` (local, not pushed). Plan:
`docs/superpowers/plans/2026-12-09-native-kfx-phase5.md`. Design:
`docs/superpowers/specs/2026-11-10-native-kfx-design.md`. Previous: `2026-11-18-native-kfx-phase4-outcome.md`.

Tasks 1 to 9 are done. Task 7 is the owner's Kindle checks below (passed). Task 8 made `auto` the
default; Task 9 added the one-time upgrade question. The final review's fixes follow them.

## Done (Tasks 1 to 6)

- **Math and `data:` pictures no longer refuse the book (Tasks 1 to 3).** The built-in converter
  writes a formula as its `alttext`, else its text, and a `data:` picture as its `alt`. It counts
  that text like any other text toward the limits. Each case adds a warning ("math written as its
  text in N places", "pictures with data: addresses written as their alt text in N places"). The
  book is first converted with the switch off. When Kindle Previewer is not installed and the
  setting is `auto` or `previewer`, a book refused for math or an `<img>` `data:` picture is
  converted again with the text written; the retry keeps only the second run's warnings. When
  Previewer is installed, there is no retry: under `auto` the book goes to Previewer. `native`
  never retries, so it still refuses math. `convert()` takes the `KindleConverter` setting in
  place of `auto: bool`, which is what tells `native` apart from `previewer` without Previewer.
- **A stylesheet is parsed once per book (Task 4, p2-3 closed).** 2,000 files that each link one
  9 MB sheet: 21.70 s and 1,227 MB before, 1.13 s and 200 MB after. The cache holds at most 64
  MiB of parsed sheet (counted as heap bytes, not source bytes: the source-bytes cap measured
  1,220 MB against 685 to 690 MB at the base). Past the cap a sheet is parsed per file, as before.
  Worst neighbouring case (30 distinct 49,000-rule sheets): 685 to 690 MB before, 740 MB after.
- **The resolver cache (Task 5, gate 1 closed).** Each node's style is resolved once through a
  bounded cache of 1,024 slots keyed by node index. 100,000 `<a id>` in one file: 3.47 s to
  0.80 s. Block-limit book: 8.7 s to 2.4 s. 20,000 paragraphs: 1.13 s to 0.30 s. Ceiling peaks
  stay within 6 MB (`anchors_at_the_node_limit` 811 to 818 MB). The plan's per-node `OnceCell`
  was measured and rejected: 932 MB at the node limit and 1,105 MB for one 245,000-anchor file
  against 198 MB, past the plan's 1 GiB bound. Cost of the bounded cache: about 10% of repeat
  resolves in tables are computed again.
- **The two-point colour, by Calibre version (Task 6).** `hsl(1.2.3, ...)`: Calibre 9.20 keeps the
  declaration and `Style.color` gives black, and the port matches. `fixtures/kfxgen/README.md`
  records Calibre 9.18 dropping it; no committed fixture holds a colour case (only
  `width="1.2.3%"`). `DIVERGENCES.md` is split by version and says which was checked.
- **The nesting figure and `fit_image` at 9.18** are settled in `DIVERGENCES.md` (commit
  `2abc818f`); `fit_image` is closed.
- 709 tests pass after Task 5 (Task 6 changed documents and one note, not code paths).

## Task 8: `auto` is the default

After the Kindle checks passed (checks 1 to 9), an unset converter setting is `auto`: the
built-in converter first, and Kindle Previewer, when installed, for a book it refuses. This holds
for the command line with no app settings file, a new install of the app, and an unknown saved
word. A saved `previewer`, `native` or `auto` is kept as written. With no Previewer and no Kindle
known (a Kobo household), the default makes no Kindle copy, as `previewer` did; only `native`
always makes one. The "made by the built-in converter" warning and the once-per-run note stay
tied to `previewer`. Tests that relied on `previewer` being the default now name it.

## Task 9: the one-time question

On the first start after the update, the app asks once whether to make Kindle books with the
built-in converter (`ConverterOffer.tsx`), when the settings say `previewer`, the new
`converter_offer_seen` is false, the welcome has been seen, the settings file reads, and
Previewer is found. Either answer sets `converter_offer_seen`; "use the built-in converter" also
sets `auto`. `converter_offer_seen` reads `false` from a file without it and `true` for a new
install, so a new install is never asked. The dialog's words are in `en.json` with AI drafts in
the five other languages.

## Final review fixes

- **Upgraders were not asked (C1).** Task 8 and 9 assumed released Deckles had saved
  `kindle_converter`; none had (it came in 6082c38a, in no release), so every upgrader read as
  `auto`, was never asked, and lost Previewer silently. A settings file that exists without the
  key now reads `previewer` in the app and in the command line's `app_converter`; no file stays
  `auto`. Plan decision 5 records the correction.
- **Math with a TeX annotation was written twice (I1).** pandoc's `<semantics>` +
  `<annotation>` came out as `E=mc2E=mc^2`. The math text now leaves out `<annotation>` and
  `<annotation-xml>`.
- **Docs and help (I2 to I4).** README, CHANGELOG, `books.md`, `cli.md` and the `--converter`
  help now say what the code does; `devices.md` and the README's Status record the Kindle check.
- **Smaller ones.** "in 1 place"; a `data:` picture in an SVG or CSS background has its own
  refusal name so it is not converted twice; a sheet over the cache cap is reindexed in place,
  and the cache is dropped after the last file; the Settings page names in five languages are the
  English ones the app shows.

## Still open

1. Done: the owner's Kindle checks (below) passed, checks 1 to 9.
2. Whether Calibre 9.18.0 drops the two-point colour. Not re-run: running a downloaded 9.18.0
   was blocked, and 9.20 agrees with the port.
3. Before release, the owner opens the app once with a settings file from a release before
   the setting and Previewer installed, and sees the question.
4. Items the final review left: `heap_bytes` undercounts map overhead and allocator rounding (a
   soft cap, measured on macOS), the test helper `kept_as_anew` can underflow on inputs no test
   gives it, the `press_worker` lock test that failed once under load (unrelated code), the
   `MADE_BY_BUILT_IN` coverage that moved to `previewer` for `library reprocess`, `kindle
   upgrade` and the digest run, and the converter offer's focus and ARIA test (needs a DOM test
   library).
5. Left after the fix pass's re-review: `welcome.where.again` still translates "Settings →
   About" in de, es, fr, it and pt-BR (the app shows those names in English); the CLI reads a
   settings file the app refuses as damaged, when it lacks `kindle_converter`, as `previewer`
   while the app uses `auto` (a scheduled run on such a file uses Previewer); a settings file
   written by hand for Docker (`docs/docker.md`, `previewer_path`) without the key reads as
   `previewer`, which on Linux only adds the "not installed" note; two long lines
   (`deckle-kfxgen/tests/it/book.rs:807`, the spec at line 214).
6. Firmware of the Kindle Paperwhite (11th generation) used for the checks.

## The books to check

Made with the release build from this branch, in `.claude/signoff/` (git-ignored, not committed).
Each run used a scratch `HOME`, `--to <folder>`, `--llm off --word-wise off --xray off`, except
the X-Ray copy below.

| Book | File | Size | Run |
|---|---|---|---|
| Footnote check | `Signoff, Deckle - Footnote check.kfx` | 60 KB | `--converter native` |
| Math check | `Signoff, Deckle - Math check.kfx` | 55 KB | `--converter auto --previewer /nonexistent` |
| Language check en-GB | `Signoff, Deckle - Language check en-GB.kfx` | 66 KB | `--converter native` |
| Sprachpruefung de-AT | `Signoff, Deckle - Sprachpruefung de-AT.kfx` | 97 KB | `--converter native` |
| Footnote check with X-Ray and page numbers | `xray/Signoff, Deckle - Footnote check.kfx` and its `.sdr` folder | 61 KB | `--converter native --pages auto --cde ebok --xray auto` |
| Footnote check with page numbers | `pages/Signoff, Deckle - Footnote check.kfx` | 61 KB | `--converter native --pages auto` |
| Tom Sawyer (optional) | `Twain, Mark - The Adventures of Tom Sawyer, Complete.kfx` | 17.1 MB | `--converter native` |

All are under `/Users/justin/GitHub/deckle/.claude/worktrees/phase5/.claude/signoff/`. The small
EPUBs they came from are in its `epubs/` folder, and the script that makes them is
`.claude/signoff/make_epubs.py` (`python3 -I make_epubs.py <folder>`).

- **Footnote check** has two chapters and three footnotes. Each reference is
  `epub:type="noteref"` linking to an `epub:type="footnote"` note, and each note links back.
  Chapter 1 has notes 1 and 2, chapter 2 has note 3. Its X-Ray build found 0 people and 2 terms.
- **Math check** holds one inline formula with `alttext` ("E equals m c squared"), one block
  formula with `display="block"` and no `alttext`, and one `data:` PNG with `alt` "A red square".
  The run's warnings, as printed: "convert: math written as its text in 2 places: the built-in
  converter can't draw math yet; convert: pictures with data: addresses written as their alt text
  in 1 places" (now "in 1 place"). Kindle Previewer counted as missing, so `auto` stayed on the
  built-in converter.
- **The language books** each have one chapter and one `<dc:language>`: `en-GB` and `de-AT`.
- **Tom Sawyer** is the one Gutenberg book of the nine with a footnote that links both ways: a
  `[*]` mark (`id="fna1"`) in the file `74-h-4` links to `fn1`, and the note links back. The
  others have either no notes (6 books), unlinked notes (Douglass) or only picture links. The KFX
  is 17.1 MB; the run warned "some devices lock up above 16 MB". Pop-up notes were not turned
  on, so the link is an ordinary jump.

## Copy the books to the Kindle

Plug the Kindle in by USB, open its drive, and copy the `.kfx` files into the `documents` folder.
Eject it, then open each book from Home.

1. Copy the four small books first. They were exported as PDOC, so the cover shows on any Kindle.
2. For the X-Ray check, copy the `xray/` pair (the `.kfx` and the `.sdr` folder beside it) in
   place of the plain Footnote check, not with it: both have the same title.
3. Copy Tom Sawyer last, and only if you want it. It is over 16 MB and some Kindles lock up on
   books that size. A lock-up means holding the power button to restart; it is not a fault in the
   converter.

### The X-Ray copy, to make it again

Paste in a terminal, from the `.claude/signoff` folder. It uses a scratch `HOME`, writes to a
folder, and turns off the AI and Word Wise:

```
S=$(mktemp -d); mkdir -p "$S/tmp" "xray"
env -i HOME="$S" TMPDIR="$S/tmp" PATH=/usr/bin:/bin \
  /Users/justin/GitHub/deckle/.claude/worktrees/phase5/target/release/deckle run \
  epubs/footnote-check.epub --to xray --converter native --pages auto \
  --cde ebok --xray auto --llm off --word-wise off
```

What `--xray auto` may send over the network: nothing. It builds the list from the book's own
text; a network call happens only with `--llm anthropic|openai` or `--wikipedia`, both off here
(README, "What goes online"). Whether X-Ray shows on a book copied by hand to a
real Kindle is unknown: `docs/devices.md` records it working only on a simulated mass-storage
Kindle and a Scribe (opening on the device still to confirm). Check 5 is that test.

## The owner's checklist

Write what you saw after each "Result". Name the Kindle model and firmware at the top.

Kindle model and firmware: Kindle Paperwhite (11th generation); firmware not recorded (passes on 2026-12-09: checks 1-9 done)

1. **Cover.** Each book shows a cover on the Home screen (the small books have a generated one).
   Result: pass.
2. **Contents.** The Go To / contents menu lists the chapters and each entry opens the right
   place (the Footnote check has two entries, the others one). Result: pass.
3. **A footnote opens and returns.** In the Footnote check, chapter 1, tap `[1]` after "first
   program": the note opens, and its `[1]` returns you to the text. Repeat for `[2]` and for `[3]`
   in chapter 2. Result: pass ([1], [2], [3] open and return).
4. **Page numbers.** The Footnote check shows page numbers (approximate pages). Result, first
   pass: "Page in book" said not available. Cause: the first books were made without
   `--pages`, and Deckle adds a page list only with `--pages auto` (the app's "pages auto"
   setting); the checklist was wrong to expect pages from them. Rebuilt with `--pages auto` (3
   pages): `xray/` and `pages/`. Second pass, with the `xray/` copy: pass (page numbers show).
5. **X-Ray, if enabled.** With the `xray/` copy only. X-Ray opens and lists the 2 terms found
   (0 people); long-press a name in the text. Skip with a note if the Kindle will not take it.
   Result: pass, X-Ray opens on a book copied by hand. The owner expected Ada Lovelace and
   Babbage as people: without an AI model, X-Ray marks a name as a person only when it has a
   title (Mr, Mrs, ...) or speaks in dialogue (`deckle-xray` `extract.rs`, around line 590),
   and this book has neither. Not a converter fault; `docs/books.md` does not say this.
6. **The math book shows each formula as text.** "E equals m c squared" in the sentence, the
   block formula as its text (`12`, the digits of 1/2, since it has no `alttext`), and "A red
   square" where the picture was. Result: pass.
7. **About this book, or the file's details.** They show kfxgen's `book_id`, publisher "kfxgen"
   when the EPUB has none (the small books have none), and the KPR 3.98.0 audit entry.
   Result: the Kindle's details show the title and "Deckle Signoff"; it does not display the
   `book_id`, publisher or audit entry. In the files (all four small books): a 32-hex
   `book_id` each, publisher `kfxgen`, and `kindle_audit_metadata` `file_creator` KPR,
   `creator_version` 3.98.0. Pass.
8. **Language.** The `en-GB` book and the `de-AT` book both open, and the Kindle's language
   settings (dictionary, hyphenation, quote style) are right for each. Result: pass (both open
   with a cover and one contents entry; the dictionary follows the language).
9. **Optional: Tom Sawyer.** It opens, and the footnote mark `[*]` after "play hookey this
   evening" opens its note and returns. Result: pass.

### Third Kindle pass, after the final review's fixes (2026-12-14)

The books above were made before the math fix (7b8f659d) and the review's minor fixes
(6df843a9), so three were made again from the branch's head and checked on the same Paperwhite
(11th generation), in `.claude/signoff/rebuild-4f862d1e/`:

1. **Math check 2** (new: pandoc's MathML, `<semantics>` with a TeX `<annotation>`, no
   `alttext`). Made from 4f862d1e it read "E=mc2" and, for ½, "12": the TeX was no longer written
   twice, but a flat text lost the formula's shape. Fixed in 8b888fa3 (fractions `1/2`, powers
   `c^2`, indexes `x_1`, roots `√(x)`). Made again from 8b888fa3: "E=mc^2" and "1/2". Pass.
2. **Math check** (from 8b888fa3): the block fraction reads "1/2". Pass.
3. **Footnote check with X-Ray and page numbers** (from 4f862d1e): footnotes, page numbers and
   X-Ray as before. Pass.

4. **The app's one-time question after an update** (debug build from 490340cd, `launch-app.sh`
   in the same folder: a scratch home whose `settings.json` holds only `"welcome_seen": true`,
   Kindle Previewer 4 installed). The app asked "Make Kindle books without Kindle Previewer?";
   **Use the built-in converter** saved `kindle_converter: "auto"` and
   `converter_offer_seen: true`, and opened again on the same home it did not ask. Pass.

### Test #88, the desktop app with a reader attached

Copied from `2026-11-12-native-kfx-phase1-outcome.md`, lines 26 to 31:

- Test #88 in the running desktop app with a reader attached. The fix (`16eb377`, an awaited
  `platform.confirm`) passed the build and unit tests but was never run live: press Remove on a
  book on a Kobo, PocketBook or reMarkable and choose Cancel (the book must stay), then OK; send
  a puzzle book that is already on the device and answer "Replace it?" both ways.

Result: ___

## How the books were kept off the owner's settings and the network

Every `deckle` command ran with `env -i`, `HOME` and `TMPDIR` set to a scratch folder with no
`settings.json` or `devices.json`, and no `DECKLE_*` or API-key variable. Deckle finds its
settings, device list and cache from `HOME` (`devices.rs:199`, `wordwise.rs:51`), so it saw none
of the owner's. `--to` was a folder, so nothing went to a device. Network features are off by
default (`--match`, `--fill-metadata`, `--wikipedia`) or were switched off (`--llm off`,
`--word-wise off`, `--xray off`). Network traffic was not captured.
