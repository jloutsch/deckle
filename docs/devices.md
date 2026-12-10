# Device matrix

What Deckle has been verified on. "Transport" is how the computer sees the Kindle; "Thumbnails"
says whether `system/thumbnails` is writable over that transport, which decides the cover rule
(design §5).

| Model | Firmware | Transport | Thumbnails writable | Tested | Result |
|---|---|---|---|---|---|
| Kindle Paperwhite (owner's, generation TBD) | TBD | mass storage | TBD | 2026-10-22 | Verified on real hardware. Reading positions (`.yjf`) decode, see *Reading position* below; the highlights format was checked on a mass-storage Kindle the same day (see the Scribe row). Generation and firmware still to record |
| Kindle Scribe (2024) | TBD | MTP only | no | 2026-10-19 | Spike 3 write: EBOK KFX + X-Ray `.sdr` delivered by the CLI (book opening on the device still to confirm). `system/` is not exposed over MTP: with `kll.en.en.klld` staged at `documents/deckle/` (copied on the device by a scriptlet), Word Wise shipped 3815 hints against the device dictionary; without it Word Wise is skipped with a warning. Highlights (#60) were checked on a mass-storage Kindle (firmware 5.19.2) on 2026-10-22: the English format parses, and an edited note shows up as several entries at one location. Highlights read `documents/My Clippings.txt`, which MTP does expose; on the Scribe 2024 (2026-10-22) an idle session is harmless: plugging in already shows "connected to computer", the session changes nothing, and the Kindle stays on the bus, so `IDLE_SESSION_OK` is `true`. The Scribe doesn't write `My Clippings.txt` at all, even right after a highlight in Amazon's reader (only a leftover `My Clippings.sdr/` exists): its annotations are per-book `.yjr`/`.yjf` files (binary, positions not text) inside each `.sdr` folder, so `deckle highlights` finds nothing there yet (#99). Highlights made in KOReader live in KOReader's own files and never reach `My Clippings.txt`. A USB reset on close drops it off the bus until replugged, so Deckle doesn't reset. Spike 2 passed: EBOK with the Kindle-edition ASIN typed by hand showed the store cover, and X-Ray and Word Wise kept working; marked *keeps Deckle's X-Ray for real ASINs* |
| Kindle Scribe (2024), Front page + topic sections test edition | TBD | MTP only | no | not yet | pending: front page, "In this section" lists and the ↩ back links not yet checked on the device (layout on e-ink, whether the ↩ glyph renders, link jumps) |
| Kobo (any model, firmware 4.x) | TBD | mass storage | n/a | not yet | pending, spike 1 (other readers design §11): `.kobo/version` field order, the `content` and `Bookmark` columns Deckle reads, a KEPUB paper's reading statistics, and books removed from `Deckle/` leaving the library after an eject. Tested only against a simulated drive (a folder with `.kobo/KoboReader.sqlite` built from the columns Deckle reads) |
| Kobo over Dropbox (`Apps/Rakuten Kobo`, any model signed in to Dropbox) | TBD | Dropbox, tap Sync | n/a | not yet | pending (other readers design §19): a `deckle-daily-*.kepub.epub` export fetched on Sync shows up in My Books and opens with the KEPUB renderer (page and chapter counts), and file names Deckle writes are accepted |
| Who's who links (any EPUB reader) | TBD | any | n/a | not yet | pending (Who's who design §8): tapping a dotted name opens a popup or jumps to the page, and the "First mentioned in" link jumps back, on a Kobo (KEPUB), a PocketBook, KOReader and Apple Books |
| KOReader on a Kobo, PocketBook or jailbroken Kindle | TBD | mass storage | n/a | not yet | pending (KOReader reads design §8): a real `metadata.<ext>.lua` has the fields Deckle reads (`doc_props`, `percent_finished`, `summary.status`, `annotations` with `text`, `note`, `pageno`, `datetime`), and `deckle highlights export` picks its highlights up. Field names checked against KOReader's source (`readerannotation.lua`, `docsettings.lua`) on 2026-10-30; tested only on hand-written sidecars. **Partly checked 2026-10-31 on a Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** a real `metadata.epub.lua` (beside the book, in `books/`) has every field Deckle reads; `deckle highlights list` found its highlight (chapter, page 61) as new. Kobo and PocketBook still to do |
| KOReader over Wi-Fi (reader server) | any KOReader | Wi-Fi, OPDS + kosync | n/a | not yet | pending (KOReader hub design): the OPDS catalog opens in KOReader with the username and password, today's paper downloads as EPUB and as KEPUB, and the cover shows; Progress sync logs in, pushes, and the paper's Readership shows the section read. Tested with curl on 2026-10-30: a KEPUB from the catalog, synced by its partial MD5 at `DocFragment[4]`, reached the fourth spine file in readership.json; a book with metadata reached From Your Shelf. **Partly checked 2026-10-31 on a Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** progress sync logged in through Use Deckle for progress sync and pushed `DocFragment[3]`, recorded as the Local section in Readership. Open: a later manual push from another section said it pushed but never reached the server. The OPDS catalog itself not yet browsed from KOReader |
| KOReader readership of the paper (Kobo or PocketBook) | TBD | mass storage | n/a | not yet | pending (KOReader hub design §C): read the paper partway in KOReader, plug in, and check that `last_xpointer` is `/body/DocFragment[N]/…` with `N` counting `front.xhtml` as 1 (on the KEPUB a Kobo gets too), and that the Daily tab's sections reached match what was read. Tested only on hand-written sidecars and a built EPUB |
| KOReader backup and restore (Kobo → PocketBook, or the same reader) | TBD | mass storage | n/a | not yet | pending (KOReader hub design §D): `deckle koreader backup` from a real reader, then `deckle koreader restore` onto another reader (or the same one after a reset) where the book is in a different folder. KOReader opens the book at the backed-up position with its highlights; a real sidecar carries `partial_md5_checksum` and it matches Deckle's `partial_md5` of the book; `--settings` puts back settings and reading statistics KOReader then shows. Tested only on simulated drives, and `partial_md5` only against a Python re-implementation of `util.partialMD5`. **Backup checked 2026-10-31 on a Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** 2 sidecars and 7 files; Deckle's `partial_md5` equals the `partial_md5_checksum` KOReader wrote (`27b1f029…`). Restore still to do |
| KOReader tuned paper (Kobo or PocketBook `Deckle/`, or an EPUB/KEPUB export folder) | TBD | mass storage, export folder | n/a | not yet | pending (KOReader hub design §E): a paper Deckle sent with its `<stem>.sdr/metadata.<ext>.lua` opens in KOReader with Embedded Style and Embedded Fonts on (bottom menu), hyphenation on in the book's language (Typography rules: English) and "Respect embedded lang tags" checked, at the owner's own font size and margins; after reading, KOReader's own sidecar has replaced Deckle's and the next sync doesn't write over it; a pruned edition's `.sdr` goes with it. Also to note: KOReader's file browser shows a paper with a sidecar as being read, not new. Keys checked against KOReader's source (`creoptions.lua`, `configurable.lua`, `readertypeset.lua`, `readertypography.lua`, `docsettings.lua`) on 2026-10-30; tested only on files Deckle wrote |
| Devices tab: Kobo, PocketBook and reMarkable libraries | any | mass storage; reMarkable USB web interface or SSH | n/a | not yet | pending: on a real Kobo, the list matches the Kobo's library (titles, authors, progress, store books listed and not removable); a removed book leaves the Kobo's library after ejecting, with the database copied aside first; a backup holds every book and `.kobo/KoboReader.sqlite`. On a PocketBook, files and KOReader's progress. On a reMarkable over the web interface, every folder is listed and a backup downloads each document as a PDF with its handwriting (`GET /download/<id>/placeholder`); over SSH, a removed document shows in the tablet's trash after the reader restarts, and a `.tar` backup unpacked into xochitl's folder brings a document back. Checked so far only against fake drives, a fake Kobo database and a fake SSH shell |
| KOReader plugin management (USB) | any KOReader | mass storage | n/a | not yet | pending (KOReader plugins design §10): `list` on a real Kobo, PocketBook and jailbroken Kindle matches KOReader's Plugin management; a plugin installed by Deckle loads after a restart; `rollback` brings the old one back. Checked on 2026-10-31 against a fake Kobo folder, including a real install of omer-faruq/appstore.koplugin v1.14.0 from GitHub. **Partly checked 2026-10-31 on a Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** `list` matches KOReader's 37 plugins once `SSH` counts as built in (it didn't: fixed); the Deckle plugin installed and loaded; `disable hello` waits as "off after a restart" (the text view didn't say so: fixed). Applying it on KOReader's next start not yet seen. A Kindle over MTP (Kindle Scribe 2024 (KOReader)) is refused with the copy-the-folder message |
| The Deckle plugin (KOReader) | any KOReader | Wi-Fi | n/a | not yet | pending (KOReader plugins design §10): installed by `deckle koreader plugins install deckle`, it shows in Tools; waking with Wi-Fi on fetches today's paper once; KEPUB on a Kobo opens; the prune keeps three; a pending `disable` applies after the restart it asks for; Use Deckle for progress sync logs in. Checked on 2026-10-31 with the plugin's own main.lua run on LuaJIT against a live Deckle server, KOReader's modules stood in for (crates/deckle-core/koplugin/tests/harness.lua): fetched, checked by SHA-256, second fetch skipped, wrong key reported. **Partly checked 2026-10-31 on a Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** installed, shows in Tools; with Wi-Fi on it fetched today's paper by itself (Get today's paper then said it was already here); a changed paper downloaded and passed its SHA-256; Use Deckle for progress sync worked. Seen: the `Deckle/` folder didn't show in the file browser until found with File search |
| Shelves from calibre (Kobo, KOReader) | Kobo | mass storage, Wi-Fi | n/a | not yet | pending (calibre bridge design §9): after `deckle shelves apply` and eject, a Kobo shows Deckle's shelves holding the right books, and they survive a reboot and a Kobo account sync; KOReader shows the collections after its next start (USB, the Deckle plugin) or during a calibre connection session (Wi-Fi). Checked on 2026-10-31 on a fixture Kobo database (firmware columns from calibre's Kobo driver), KOReader's own `wireless.lua` on LuaJIT, and the plugin's logic on LuaJIT |
| calibre wireless connection (KOReader) | any KOReader | Wi-Fi, calibre smart-device protocol | n/a | not yet | pending (calibre bridge design §9): Tools → calibre → Connect finds Deckle by broadcast (and by typed address), with and without a password; a queued book lands in the inbox and shows in KOReader's calibre search; Remove takes it off; afterwards the same reader still connects to a real calibre. Checked on 2026-10-31 with KOReader's own `wireless.lua`, `metadata.lua` and `extensions.lua` (koreader@7e6c9a4) on LuaJIT against `deckle wireless serve`, found by a UDP broadcast to 255.255.255.255:54982. **Partly checked 2026-10-31 on a Kindle Scribe 2024 (KOReader) and the Kindle Paperwhite (jailbroken, firmware 5.19.2, KOReader v2026.07.2):** found by broadcast, no password; the paper went on connect and a queued book went while connected. Fixed after looking: free space read as 0 (KOReader sends it as a float), and the paper went under its title, so it was re-sent on every connect and never pruned. Remove and a real calibre afterwards not yet tried |
| PocketBook (any model) | TBD | mass storage | n/a | not yet | pending, spike 3 (other readers design §11): the marker Deckle recognizes it by (`system/explorer-3/`, or `system/config/` with `system/profiles/`, and no `documents/`), and whether the cover inside the EPUB shows on the library tile. Tested only against a simulated drive |
| reMarkable 2 / Paper Pro / Paper Pro Move | TBD | USB web interface (`10.11.99.1`) | n/a | not yet | pending, spike 4 (other readers design §11): `GET /documents/` and `POST /upload` as Deckle uses them, that there's no delete, the PDF edition's page size for each model, and how the paper reads and takes handwriting. Tested only against a stand-in HTTP server |
| Fixed-layout AZW3 (comics, manga, picture books) | any Kindle | mass storage, MTP | n/a | 2026-11-01 (Scribe) | **Kindle Scribe 2024 over MTP, 2026-11-01: works** (owner's check, #278). Three books went over as PDOC `.azw3`, fitted to the Scribe's screen: Pepper&Carrot ep. 6 (colour comic, CC BY 4.0, looked the best), *Hokusai Manga* vol. 6 (right to left, public domain) and *The Tale of Peter Rabbit* (1916 scan, public domain). Each was made with Kindle Previewer 4.0.3, and `deckle kindle books` lists all three with their titles. Kindle Previewer caps comic pages at 1920 px tall. Still to do: a mass-storage Paperwhite (EBOK and the thumbnail), and each item below on its own. Originally pending (fixed-layout spec §9, #20): a CBZ and a fixed-layout EPUB go out as a KF8-only `.azw3` cut from Kindle Previewer 4.0.3's joint MOBI and stamped with EXTH 501/113. To check on a Paperwhite and a Scribe: the book opens with every page, a right-to-left manga turns pages the right way, the cover shows (PDOC and EBOK, and the thumbnail on mass storage), and the Kindle doesn't re-download or replace it. Checked so far only against Previewer's real output in `fixtures/comic/` |
| Kindle books from the built-in converter (beta), on a Kindle Paperwhite (11th generation) | TBD | mass storage, copied by hand | n/a | 2026-12-09 | **Passed** (owner's check): cover, contents, footnotes, page numbers, math as text, two languages, book details, X-Ray, and a 17 MB book. Firmware still to record. Details and what was not checked: [The built-in converter (beta)](#the-built-in-converter-beta) |
| Simulated mass-storage Kindle (FAT32 disk image with `documents/`, `system/thumbnails`) | n/a | mass storage | yes | 2026-10-19 | EBOK + thumbnail + restore copy delivered by CLI and GUI; M4: X-Ray + Word Wise sidecars and Deckle's `system/kll/kll.en.zh.klld` delivered by the GUI, dictionary not rewritten on a second send |

## The built-in converter (beta)

Checked by the owner on 2026-12-09, on the owner's Kindle Paperwhite (11th generation; firmware still to record),
with books made by the built-in converter from this repository's test EPUBs and one Gutenberg
book. The books were made with `deckle run --to <folder>` and copied by hand into `documents/`
over USB. The run, the books and the full checklist are in
`docs/superpowers/notes/2026-12-09-native-kfx-phase5-outcome.md`. Everything checked passed:

- **Cover:** each book shows one on the Home screen.
- **Contents:** the Go To menu lists the chapters, and each entry opens the right place.
- **Footnotes:** each of three note marks opens its note, and the note's link returns to the
  text.
- **Page numbers:** shown, on a book made with `--pages auto` (a book made without it has no page
  list, as with Previewer).
- **Math as text:** an inline formula shows as its `alttext`, a block formula without one as its
  text, and a `data:` picture as its alt text.
- **Two languages:** an `en-GB` and a `de-AT` book both open, and the dictionary follows the
  book's language.
- **Book details:** the Kindle shows the title and author. In the files, each book has a
  `book_id`, publisher `kfxgen` and the KPR 3.98.0 audit entry (the Kindle doesn't display
  these).
- **X-Ray:** opens on a book (EBOK, with its `.sdr` folder) copied by hand.
- **A large book:** *The Adventures of Tom Sawyer* from Gutenberg (17.1 MB as KFX) opens, and
  its footnote mark opens the note and returns.

Not checked yet: Word Wise (off in these runs), pop-up notes (off, so a note is an ordinary
jump), a book Deckle delivered to the Kindle itself (all were copied by hand), and EBOK books
other than the X-Ray copy (the rest were PDOC).

## Re-sending over a book already there

On a Kindle that mounts as a drive, a Kobo, a PocketBook or a folder, a book is written beside
the old copy as `.<name>.<process id>.part` and renamed over it only when it's whole, so a full
drive or a pulled cable leaves the old copy. Such a `.part` (or an older Deckle's
`.<name>.epub.tmp`) more than an hour old is removed at the start of the next delivery to
`documents/`, `Deckle/` or the folder. Only those shapes, for a book's name, are removed: a
`.notes.tmp` or `.download.part` of your own stays.

- **To check on a real Kindle:** that it ignores a dot-file in `documents/` (no empty book on
  the home screen while a send is under way, or after a pulled cable). Checked so far only
  against FAT32, exFAT and APFS disk images on macOS; Linux vfat and Windows are not tested.

Over MTP there is no rename-over, and a Kindle refuses two files with one name in a folder.
Deckle first checks the room (the new book, its sidecars and 1 MB), and refuses before touching
anything when it doesn't fit. Then:

- **A Kindle that can rename** (its GetDeviceInfo lists SetObjectPropValue and
  GetObjectPropDesc, and GetObjectPropDesc says a file's name can be set): the book goes as
  `<name>.<n>.part`, the old copy is deleted, and the `.part` is renamed to `<name>`. A failed
  send removes its `.part` and leaves the old copy. A failed rename leaves the new copy whole
  under its `.part` name, says so, and the next send of that book cleans it up.
- **A Kindle that can't rename** (the known limit): the old copy is deleted, then the book is
  sent, as before. A full Kindle is caught by the room check, but a cable pulled mid-send loses
  the old copy, and can leave a partial file under the book's name (Deckle can't remove it once
  the cable is out). The error says the old copy was removed; sending the book again replaces
  the partial file with the whole book.
- Word Wise system files and a put-back's `.sdr` files are always deleted, then sent: Word Wise
  can be built again, and a put back keeps its copy on the computer until it succeeds.
- **Not known:** whether any Kindle accepts the rename. No real Kindle has been tried; the
  tests run against Deckle's fake MTP Kindle, both ways. To check on a Scribe:
  `deckle send` a book twice and see that the second send leaves one `<name>` in `documents/`
  and no `.part`.

## Reading position (`.yjf`)

Every book the Kindle has opened gets `documents/<stem>.sdr/<stem><suffix>.yjf`, where `<suffix>`
is a per-device hex string (e.g. `9d6e5f44fbf88f48a395735c25ed5d98`). It's Amazon's KRDS format
and holds `fpr` (furthest position), `lpr` (last position and its time), page-turn history and
reading-speed samples. Positions are `<base64>:<KFX position id>`; the number is the same
coordinate `deckle_kfx::text` uses. A never-opened book has no `.sdr` or no `.yjf`.

- **Scribe 2024 (MTP), verified 2026-10-22:** readable over MTP, written when you leave the book.
  In `deckle-daily-2026-10-21.kfx`, `fpr` 103303 is exactly the "On This Day" heading. The
  `.yjr` beside it holds font settings; its `annotation.cache.object` stays empty, because this
  firmware keeps highlights in storage MTP doesn't show (#99).
  End to end the same day: `deckle digest run --to device` recorded the 2026-10-22 edition's
  sections; after reading and replugging, `deckle digest push` (empty outbox) read `fpr` 14565,
  the first character of the Hacker News section, and `deckle digest readership` counted it.
- **From Your Shelf, checked on hardware 2026-10-22.**
  - `book.info.store` in a book's `.yjf` holds the Kindle's own fraction through the book and a
    word count; `timer.average.calculator`, nested in `timer.model`, holds pace samples.
  - **Paperwhite (5.19.2, mass storage):** `.yjf` files sit beside KFX, MOBI and AZW3 books
    (the shelf reads KFX only), under `documents/` and `documents/<Author>/`; books two folders
    down (`Downloads/Items01/`) are found since the shelf walks three folders deep. `system/vocabulary/vocab.db` and
    `My Clippings.txt` are readable (no `-wal` at the time). Percent against what the Kindle's
    library shows: The Devil Wears Prada shows 14%, position ÷ end 14.2%, stored fraction 9.1%;
    In the Shadow of Eight shows 16%, 12.4% and 14.1%; Harry Potter 1 shows 2%, 0.4% and 0.4%.
    Position ÷ end is within 4 points on all three; the stored fraction within 5, but only just
    (4.9).
  - **Scribe 2024 (MTP):** only `documents/` is visible, and store-bought books (in Amazon's
    cloud storage) aren't exposed, so the walk found the sideloaded book and the editions. Their
    `.yjf` read fine, but no KFX is read over MTP, so a book Deckle didn't send has no end and
    shows an "about N%" from the stored fraction: the Scribe shows 16% for a stored 15.05%, so
    `KINDLE_FRACTION_OK` is `true` (one Scribe book was comparable). No clippings or vocabulary are shared. The
    MTP product string ends in the serial ("Kindle Scribe G6G3X…"), which the page drops. An
    edition Deckle sent by hand before date-named files ("Deckle - The Deckle Daily -- …")
    counts as the paper and stays off the nightstand.
- **Paperwhite (mass storage), checked 2026-10-22:** the same `documents/<stem>.sdr/<stem><suffix>.yjf`
  (same suffix as the Scribe), decoded fine. Two differences: its `lpr` (89882) was ahead of its
  `fpr` (89410), so the report takes the further of the two; and a pruned edition's `.sdr` stayed
  behind without its `.kfx`, which Deckle treats as absent, not unopened.

## Compatibility warnings (how to add a row)

Deckle warns, never refuses, when a connected Kindle matches a row of `RULES` in
`crates/deckle-core/src/compat.rs` (spec: `docs/superpowers/specs/2026-10-20-compat-warnings-design.md`).
Matches show in the Kindles card in Settings and, for `on_send` rows, in a send's warnings.
Firmware comes from `system/version.txt` on mass storage and from PTP DeviceInfo on MTP (read by
the first send, then shown in the card).

1. Record the fact in the table above first: model, firmware (Settings → Device Options → Device
   Info), transport and what went wrong. A row without a device check behind it doesn't go in.
2. Add a `Rule`: `model` is a case-insensitive substring of the model hint (`None`: any model),
   `transport` narrows to `MassStorage` or `Mtp` (`None`: any), `firmware` is an inclusive
   `FirmwareRange { min, max }` (`None`: every firmware; unknown firmware never matches a range),
   `feature` is `Cover`, `Kfx`, `Xray` or `WordWise`, and `on_send: false` keeps it to the
   device card (use it when the pipeline already says the same thing). Say what to do in the
   message, not just what breaks.
3. Add a case to `crates/deckle-core/tests/it/compat.rs` with a firmware inside the range and one
   just outside it.

## Spikes 2 and 3 (M2, need the Scribe)

Close Android File Transfer, Send to Kindle and calibre first: only one program may hold the
MTP session.

**Spike 3 — MTP write from macOS.** `deckle devices` should list the Scribe under MTP
(Amazon vendor 0x1949). `deckle run <book>.epub --to device` sends into `documents/` over
Deckle's own PTP client. Pass criteria: the book appears in the library and opens. If every
SendObjectInfo fails with `0xA806`, the device wants a different ObjectInfo layout; capture
`deckle run … --json` output and the libmtp #436 notes in `docs/formats/kfx.md`.

**Spike 2 result (2026-10-19, Scribe 2024): passed with a Kindle-edition ASIN.** `deckle run
book.epub --to device --cde ebok --asin B0…` (the ASIN from the book's Amazon page): the
store cover appeared after the Kindle re-indexed with Wi-Fi on, and X-Ray and Word Wise kept
working. Print ASINs from Open Library are still untested.

**Spike 2 — real ASIN on an MTP Kindle.** Turn on *Match books to an Amazon edition* (Settings),
send a book with an ISBN as EBOK (`deckle run book.epub --to device --cde ebok --match`; the
`ebok` override makes Deckle stamp the matched ISBN-10 even before the Kindle is marked
verified), let the Scribe sync over Wi-Fi, then check: (a) the store cover appears, (b) that our X-Ray sidecar survives (open the book, long-press a name: the card should show Deckle's description). If both
hold, tick *Keeps Deckle's X-Ray for real ASINs* for that Kindle in Settings; the cover rule
then ships matched books as EBOK on it.

## M1 device check (run by the owner)

1. Connect the Paperwhite over USB. `deckle devices` should list it.
2. `deckle run <book>.epub --to device --pages auto`
3. On the device: the book opens; the cover shows in the library; the `Aa` menu offers the
   Enhanced Typesetting options (hyphenation / justification); page numbers appear.
4. `deckle run <book>.epub --to device --cde ebok` (or let the cover rule pick EBOK on a
   mass-storage Kindle): the book opens, long-pressing a character's name shows Deckle's X-Ray
   card, and the X-Ray entry in the reading menu lists our people and terms. If the sidecar is
   ignored, note the firmware: `docs/formats/xray.md` has the schema to compare against.
5. Record the row above with firmware (Settings → Device Options → Device Info) and the result.

If the Paperwhite is MTP-only, use `--to <folder>` and copy the `.kfx` with any MTP client for
now; the MTP transport is M2 work.

## Word Wise check (M4, run by the owner)

Each Kindle answers one question first: does it have Amazon's English Word Wise dictionary?
Look for `system/kll/kll.en.en.klld` (mass storage: Finder; MTP: Android File Transfer, then
close it). If it is missing, open any store book with Word Wise on and Wi-Fi on once, and check
again; record either way in the table above.

1. `deckle run <book>.epub --to device --cde ebok` (the result line names the dictionary).
2. **Kindle dictionary** (`kll.en.en.klld` present): open the book, *Aa → More → Word Wise* on.
   Hints should appear above harder words ("civility", "countenance" in Pride and Prejudice) and
   tapping one should show a sensible definition. A hint that shows the wrong word's definition
   means the sense-id join in `deckle-wordwise::device` guessed the wrong column
   (`display_lemma_id` vs `term_lemma_id`): note two examples and the firmware.
3. **Deckle dictionary** (no `kll.en.en.klld`): Settings → Language → Word Wise (or *Aa → More →
   Word Wise → Language*) → 中文. Hints should be English Wiktionary glosses.
4. Move the slider between "fewer" and "more hints": the count should change.
5. Record firmware and result above. If no hints show at all, compare the sidecar against
   `docs/formats/wordwise.md` and WordDumb's output for the same book.
