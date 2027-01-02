# Changelog

## Unreleased

- **Two kinds of unusual book now convert with the built-in Kindle converter.** A book whose
  main text is huge (a `1000000px` root size, say), with a heading elsewhere more than 20,000
  times smaller, was refused with "a heading's font size: not 0": the heading's size rounded
  to 0. A size above 0 is now never written under 0.0001 of the main size, as in kfxgen
  b4a3c25 (#870). A
  list with a `start` or `value` past a billion (a 20-digit `<ol start>`) was refused as "list
  numbers too large"; the list is now numbered as if that number weren't there, as kfxgen
  numbers it since ce87d72 (#869). The built-in converter now follows kfxgen `b4a3c25`.
- **Leaving the Daily tab during a run keeps it.** Choosing another tab while **Send now** or
  **Preview** ran turned the buttons back on and lost the result, or showed a send as a
  preview. The run and its result now stay until you come back. A second run while one is going,
  from another window say, is refused ("The paper is already being made"), where it built the
  edition and sent it again.
- **Settings → Online & privacy lists every time Deckle goes online.** The page said it did,
  but left out the Daily's sources and email delivery, the AI model's use for the Daily and
  puzzle books, the local model's download, the Kitchen Book's recipe pages and engravings,
  the Time Machine, web articles and the Workshop's Rabbit Hole. Each now has its row, and the
  Daily's says where your location, searches and a subscribed paper's password go. The README's
  table gains the last two.
- **The docs name the Daily tab as it is.** Paths such as "The paper → Topics" now point to
  the room or panel that has the setting (**Sections → + Add a section → A news topic**,
  **Paper settings… → AI editor**, …), and the README, the Cookbook page and the export folders
  say **Skip the next paper**, **Open the install page** or **Copy Save recipe** (**Copy** in the
  web app) and **+ Add a folder**, as the app does. A reMarkable's note on removing
  documents points to `transport = "ssh"` in `digest.toml`, and its Delivery card no longer says
  Deckle can't delete from it when it's set up over SSH.
- **A release can't go out unsigned.** Its notes say the Mac build is signed and notarized and
  the Windows build code-signed, but a release without the signing secrets went on with a
  warning and published unsigned builds. It now stops; a dry run still builds without them.

- **Send after a failure sends only what's left.** In Books, clicking **Send** again after a send
  where some books failed converted and sent the finished books again too. It now leaves out a
  book already sent to that Kindle as it is. A book exported to a folder or sent to another
  Kindle goes, and so does one changed since: its EBOK/PDOC, cover, details, book style or
  direction, or the default EBOK/PDOC, X-Ray or Word Wise in Settings. Once every book was sent, **Send** sends them all again. An export to
  a folder takes every book, and the summary at the end of a run counts only that run.
- **A finished book's report opens during a send.** The **…** menu of a book that's done or
  failed now opens while the rest of the send goes on, for **Show report**. What changes a book
  (book style, direction, EBOK/PDOC, edit details, remove) stays off until the send ends.
- **Windows and Linux say their own names.** The app said "this Mac" and "Show in Finder" on
  every computer. It now says "this PC" and "File Explorer" on Windows, "this computer" and
  "the file manager" on Linux, and "the server" in the web app, the welcome screen included.
  The almanac page's credit reads "Sky and moon worked out by Deckle", not "on your Mac".
- **Switching Kindles shows the right shelf.** With two Kindles connected, a slow Kindle's shelf
  could arrive after choosing the other one and replace it, and **Remove** then named the first
  Kindle's files on the second. An answer for a Kindle no longer chosen is now dropped, on the
  Kindle tab and for the Books library and its chips.

- **Stories from Blogger and other Atom feeds open the story.** An Atom entry that listed its
  comments feed, edit or self link before the story's own link was fetched from the first one,
  so each story from the feed fell back to a brief, with the wrong Source line and saved
  address. The Daily now takes the entry's story link (`rel="alternate"`, or no `rel`, as a
  page), and the first link only when there is none.
- **U+FFFE and U+FFFF are left out of the Daily.** A page or feed holding either made a section
  file that wasn't well-formed XML.
- **A Deckle stopped while saving no longer blocks saves to the reading queue.** It left
  `reading.lock` behind, and every bookmarklet save, Inbox scan and morning commit after it
  failed after 2 seconds until the file was removed by hand. The lock is now held by the
  system for the running Deckle, and let go when it exits. `reading.lock` now stays beside
  `reading.jsonl`, and an earlier version of Deckle reads it as held: after going back to an
  earlier version, or with an earlier `deckle` command still installed, delete `reading.lock`
  before saving with it.

- **`deckle digest --paper <name> stop` uses that paper.** It read only `digest.toml`, so
  `--paper` was ignored: a paper name that doesn't exist still stopped the presses, and the
  next date came from the main paper's schedule. It now refuses a paper that isn't there and
  takes the date from the named paper's schedule, as the app does.
- **`deckle highlights export` exits 1 when a notes file couldn't be written.** It printed
  each error and exited 0.
- **`--from <folder>` on `deckle highlights` and `deckle words` must name a folder that's
  there.** A mistyped folder was made, then read as a Kindle with no highlights or words; it
  is now refused with "no folder at …".

- **A calibre `search:` shelf that matches many books now fills.** Deckle read what calibredb
  printed only after calibredb finished, so a search printing more than about 64 KB of book
  ids (roughly ten thousand books) stalled until it was stopped at 60 seconds, and the shelf came
  back empty. Deckle now reads while calibredb prints.
- **KOReader's built-in plugins are protected in any letter case.** A plugin archive holding
  `ArchiveViewer.koplugin` could replace the built-in `archiveviewer.koplugin`, since a
  reader's storage ignores case; it is now refused, and so is removing it.
- **A file name too long for MTP is refused instead of sent garbled.** A file or folder name
  over 254 UTF-16 units was sent to a Kindle over MTP with a wrong length byte, so the file
  details the Kindle received were malformed; that book's send now fails with a message
  saying the name is too long.

- **A hostile KPF can no longer crash or stall the KFX conversion.** A KPF whose shared
  structures name each other in a chain thousands deep crashed Deckle; one past 128 levels is
  now refused with a message saying so. A KPF of many fragments without a content features list
  took time growing with the square of its size (16,000 fragments: 23 seconds); it now takes a
  fraction of a second. A KPF saying its language is "ja-zh" whose EPUB gives another original
  language, such as "ja", no longer crashes the conversion.
- **A log of a send, for testing.** Start the app with `DECKLE_EVENT_LOG` set to a file path and
  each step of each book is appended there with its time and any error. Off unless set. The
  lines hold book titles and file paths.
- **Kindle books without Kindle Previewer (beta), and by default.** Deckle has its own
  converter now, a Rust port of kfxgen, that makes a Kindle book (KFX) from a reflowable EPUB on
  Mac, Windows and Linux, the container included, with its cover, page numbers, X-Ray and Word
  Wise. A new install uses it first, and Kindle Previewer, when installed, for a book it can't
  convert. **Settings → Sending → What makes the Kindle book**, `--converter` or
  `DECKLE_KINDLE_CONVERTER` can choose Previewer when installed, or the built-in converter
  always. Its books passed one round of checks on a real Kindle
  ([devices.md](docs/devices.md#the-built-in-converter-beta)).
- **Upgrading keeps Kindle Previewer.** Earlier releases had no converter setting and used
  Previewer when it was installed, so a settings file from one reads as **Kindle Previewer when
  installed**, in the app and on the command line. If Previewer is installed, the first start
  after this update asks once whether to make Kindle books with the built-in converter. Books
  Previewer makes are made as before, except that: in a book whose paragraphs hold pictures or
  other inline elements, page numbers and X-Ray and Word Wise positions now follow the book's
  own position map, so they can move by a few characters from a copy sent by an earlier version
  (sending the book again makes the book and its X-Ray and Word Wise together); and the send's
  progress reads "Converting" where it read "Kindle Previewer".
- **What the built-in converter does with what it can't draw.** When Previewer isn't installed,
  it writes each math formula as its text (its `alttext`, or its own text without its TeX
  annotation, with fractions, powers, indexes and roots as `1/2`, `c^2`, `x_1` and `√(x)`) and
  a `data:` picture as its alt text, and the book's notes say how many places.
  With Previewer installed, Previewer makes those books. It refuses SVG pictures, `data:`
  pictures in an SVG or a CSS background, WOFF2 fonts, some table layouts,
  list numbers too large, a book past its size limits and a book that takes over 300 seconds
  (up to twice that when it converts the book again with math as text), each with a message
  saying why ([books.md](docs/books.md#the-built-in-converter-beta)). Comics and fixed-layout
  EPUBs still need Previewer; without it, each fails on its own and the rest of the send goes.
- **The built-in converter follows kfxgen 5.26.0.** A chapter title set in a table prints once,
  past rows of spacing; pictures sized in `ex`, or given only a height, are drawn at that size;
  tables keep the space between their cells; a picture set as a block inside a paragraph, or
  floated by a box round it, sits where the book puts it; a code line set as an inline block of
  93% or more of the line, or of half of it with no words beside it, gets a line of its own;
  borders round words in a sentence show; no contents label prints over a first paragraph the book
  sets as its title; and a notes page that opens with a heading, which the book's contents reaches
  only through its notes' links, now appears in the contents. It reads CSS as calibre 9.21 does,
  so in a book: elements marked `hidden`, `<template>` and a closed `<dialog>` no longer show;
  `<figure>` has its side margins; `<mark>` text is black on yellow; `<article>`, `<section>`,
  `<nav>`, `<aside>` and the other HTML5 block elements start a new line; and a `<fieldset>` has
  its border. A CSS size, margin, border or cell spacing larger than a billion is read as none,
  as kfxgen does since its #867, so a book holding one converts where it stopped before; so
  does a table whose width is under 0.0005% and whose cells have side padding (kfxgen #872).
- **Code listings with the built-in converter.** Text in `<pre>`, or set `white-space: pre`,
  converts now, its indentation and blank lines kept as kfxgen writes them, where the book was
  refused.
- **The paper and the Inbox without Previewer.** They get a Kindle copy when a Kindle is set up;
  a home with only a Kobo, PocketBook, reMarkable, email or export folder gets what it got
  before. On that Kindle copy the weather strip is a line a day instead of five columns. Under
  **Kindle Previewer when installed** with no Previewer, a book the built-in converter makes says
  so on its row: "made by the built-in converter (beta); Kindle Previewer is not installed".
- **A tag with thousands of attributes is refused instead of stalling an import.** Reading one
  tag took time that grew with the square of its attributes: 100,000 took about 9 seconds. A
  tag of more than 10,000 in an XML file (an EPUB's files, Word, OpenDocument, FictionBook, a
  feed) is now refused with "this file has a start tag of more than 10000 attributes", in a
  millisecond. The built-in converter's limit of 256 now also covers a page it reads as HTML.

## 0.20.0 — browse by cover or list and open book tools from the inspector

### Books

- Give covers the full window or switch to a list sorted by title or author.
  Group a series to see gaps and keep its volumes in reading order.
- Open **Inspector** to check a book’s cover and details, edit its metadata,
  or take an EPUB straight into The Director’s Cut or The Book Surgeon.
  Select several EPUBs to start The Omnibus Builder in the order you picked.
- **To send** folds into a bar at the bottom of the library. Expand it to
  review the queue, edit individual books, export or bind a collection.
  With no library configured, Books still opens on the file drop area.

### Across Deckle

- Move between Books, Daily, Cookbook, Puzzles, Devices and Settings from
  one sidebar. Daily puts its sections there too, with a section picker
  when the sidebar is collapsed or the window is narrow.
- Desktop and web follow your system’s light or dark appearance. The new
  graphite theme keeps cover art and printed previews in their own colours.
- Deckle remembers your sidebar, grid or list, series grouping and inspector
  on this computer. Narrow windows have compact navigation and a full-width
  inspector.

[See the new library and inspector](https://github.com/CasaVargas/deckle/blob/v0.20.0/README.md#books).

## 0.19.0 — turn Wikipedia into a book, repair a rough conversion and collect a whole series

Open **Books → Book tools** on desktop or the web. Preview a new edition,
save it as an EPUB, then choose **Add to Books** to send it to your reader.
Your original files stay untouched.

### The Rabbit Hole

- Pick an English Wikipedia topic, follow links up to three levels deep and
  choose a reading budget from 5 to 60 minutes. Try *Titanic* for 15 minutes
  to explore the ship, the iceberg and the sinking.
- Read up to nine linked articles offline, with a reading map, glossary,
  source credits and dated passages when available. Deckle includes
  public-domain illustrations when it can verify them on Wikimedia Commons.
- Expand a chapter to sample its opening before saving. Building an edition
  contacts Wikipedia and Wikimedia Commons.

### The Book Surgeon

- Repair split paragraphs and dialogue, remove repeated headers and page
  numbers, and rebuild chapter navigation from a text PDF or reflowable EPUB.
- Compare before and after samples and see how the estimated quality score
  changes. Deckle flags possible OCR mistakes and keeps the original spelling.
- The repaired copy is designed for English prose. It omits artwork, layout
  and note links. Image-only scans need OCR first.

### The Omnibus Builder

- Arrange 2–20 reflowable EPUBs in reading order. Give the collection a
  shared typeface and nested contents, with title pages and original covers
  where available.
- Open **Where we left off** to read an excerpt from the previous volume.
  A character index links likely names to the books they appear in.
  Aliases can appear separately.

## 0.18.0 — read a novel by diary date, design a collector’s edition and explore historical newspapers

### The Serial

- Read a novel in installments by chapter, reading time or dates found in the text.
  Try *Dracula* on the dates of its diary entries, preview the calendar or keep
  the author’s order.
- Catch up with spoiler-free recaps and character cards. Optional local Ollama
  can select sentences from the previous installment. Deckle checks them
  against the book and falls back to excerpts if verification fails.
- Follow characters in **Who’s who**, explore **Connections** and open the
  passages behind each link. Trace places on the offline **Story map** or
  search the timeline. Rewind to any earlier issue without moving your bookmark.
- Pin clues to the **Evidence board**, connect passages and record your theories.
  Rewind to see what you knew at the time.
- Bookmark your last issue and save missed installments as a catch-up EPUB.
  The complete collected edition unlocks on the final date.

### The Director’s Cut

- Turn a reflowable EPUB into a Victorian Gothic collector’s edition in **Books**.
  Choose oxblood or forest cloth, an engraving and an imprint. Add an editor’s
  note, patterned endpapers, illustrated chapter openings and decorative initials.
- Compare the binding, title page and opening with the original. Reuse your
  design and save a separate EPUB without changing the source book.

### The Time Machine

- Open **Daily → The Time Machine** to read the *New-York Tribune* on April 16,
  1912, the morning after the Titanic sank. Step through nearby dates or compare
  four newspapers from the Library of Congress. Coverage varies by title and date.
- Zoom into the original scans, search available machine transcripts and collect
  up to 20 pages from different dates and papers in an offline EPUB with source links.

### Sunday Magazine

- Design a cover, arrange features and photo essays, and bring a column back each
  week. Include the supplement in Sunday’s PDF and EPUB with its own page numbers.

### Faster imports and safer recovery

- Fixed crashes involving unusual MOBI characters, EPUB dates and book identifiers.
  RTF imports keep emoji. MOBI files with thousands of links or duplicate IDs
  import much faster.
- **Fix details** keeps translators, illustrators and editors when you change
  authors. Dates and language codes are normalized, and invalid ISBNs are left blank.
- Deckle keeps a copy of damaged files it can rebuild before starting fresh.
  If it cannot read or back up a file, it leaves the original alone.
- Desktop links stay HTTPS-only. Linux keeps encrypted Secret Service sessions
  while removing two vulnerable versions of zbus (RUSTSEC-2026-0724).

## 0.17.0 — write, design and proof your own newspaper

- **Photo Desk in the Daily.** Add up to three photos to an article or letter,
  choose crops and print widths, and check credits, descriptions and image
  resolution in Press Room.

- **Editor’s Pen in the Daily.** Write articles and one editor’s letter per
  issue, preview the text as you type and keep drafts for each paper. Choose
  an edition date to include your writing in the EPUB and PDF.

- **Story typography in Design studio.** Open stories with a drop cap or bold text.
  Set pull quotes between rules, show them in bold or turn them off. Separate stories
  with a line, three dots or white space. Give Sunday its own settings.

- **Press Room in the Daily.** Review every page of the PDF before delivery.
  Change the paper size, zoom in and jump to missing photos, repeated stories,
  unavailable sources or awkward page breaks. Review a locked edition offline.

- **Editorial desk in the Daily.** See how much reading each issue holds, follow
  topics, set a time target and balance sections. Merge copies, group related stories
  and compare headlines or opening text with yesterday’s edition. Each paper has
  its own rules.

- **Design studio in the Daily.** Choose from five newspaper designs, then change the
  masthead, type, spacing, headline columns, dividers and story photos. Try the sample
  or open a live preview. Each paper can have a separate Sunday design.

- **Lay out and lock the Daily.** Drag front-page stories into order, rewrite headlines,
  choose story sizes and a lead photo, and rearrange sections. Undo a change or save a
  layout for another day. Lock the issue to deliver the stories you previewed, even if
  the feeds change before morning.

- **Live preview in the Daily.** Read the next edition as you edit it. Follow a headline
  to its story, turn pages or switch reader sizes. Changes use the stories already loaded.
  The old Preview button is now **Build preview file**.
- **Development server security.** Updated Vite to 8.3.7 to fix a remote code execution
  vulnerability when the development server is exposed to the network (CVE-2026-140097).
- **More room for stories in the Daily.** The front page sets a longer story across the
  page with its reading time. Related news carries an earlier headline from your archive.
  Sunday's paper gives the lead more room, looks back at the week and adds a harder word
  ladder when ladders are on.
- **Edit one edition of the Daily.** The new front page lets you choose the lead, leave out a
  story or limit the news for one issue. The page estimate updates as you go. Preview builds
  the date on the page, including when your paper only prints on certain days.
- **Files Deckle can rebuild start empty, with a line saying so.** The forecast and frost caches,
  the watcher's `daemon.json`, KOReader plugin sources, the shelves Deckle made on a reader, the
  readers seen and the wireless readers list and shelf rules keep a copy of a damaged file and
  start again; one that can't be read at all is never replaced.

## 0.16.2 — safer settings, library recovery and daily paper retries

- **Security updates in the libraries Deckle uses.** lettre (0.11.26), which sends email to a
  Kindle, fixes five flaws, among them line breaks that could inject mail commands or headers.
  The P-521 code used for SSH keys (0.14.1) no longer can leak a private key.
- **API keys move to the keychain.** The AI key (Settings → AI) and the cookbook's image key
  were kept as plain text in `settings.json`, and the desktop app's window received them whole.
  They now go in the system keychain, beside the email and calibre passwords, and the window
  shows only "••••••••". A key already in `settings.json` moves the first time the app reads
  its settings. In Docker, which has no keychain, they stay in `settings.json` as before.
- **Release downloads can be checked.** Each release carries a `SHA256SUMS` for its files, and
  the files and the container image carry signed build provenance (`gh attestation verify`,
  docs/release.md). Running the workflow again no longer replaces a published release's files.
- **A failed paper is tried again in the afternoon too.** In Docker, a paper due at 11:45 or
  later that failed was never tried again, because the retry fell outside its window; neither
  was one whose press time came while another paper was still building. Both are now printed
  within six hours of their press time.
- **A paper that went nowhere is a failed run.** With no Kindle Previewer, a paper whose export
  folders, outbox and email all failed exited as printed, so Docker didn't try it again that
  day. The run now fails, and its note says where the paper actually went, or that nothing
  took it.
- **Every edition sends the date it shows.** Picking a second date before the first one's
  details arrived could leave the first date's details on screen, so Send again went to one date
  and Show in Finder or Download to another. The panel now empties when you pick a date and shows
  only that date's edition, and every button acts on it.
- **A settings file that doesn't read is kept, not replaced.** A `settings.json` cut short by a
  crash, or changed by hand with a stray comma, used to load as the defaults, and the next save
  wrote the defaults over your per-book presets (and in Docker, your API keys). Deckle now
  keeps a copy beside it (`settings.json.damaged-<time>`), says so at the top of Settings, and
  saves nothing until the file is fixed or removed. Settings are written to a temporary file and renamed into place, and
  are always private to you (0600), also when an older copy was readable by others. The
  message names the line and column that didn't read, never what is written there, so a key
  can't show up in it.
- **The same for From Your Shelf, the Morgue, puzzles and reading.** A `shelf.json` (every
  Kindle's snapshot and the highlights already printed), `morgue.json` (the editions sent
  again), `puzzles.json`, `readership.json` or `interests.json` that doesn't read is kept with a
  copy beside it and not replaced. The paper prints without the part that needs it (From Your
  Shelf, the puzzle page, the reading suggestions) and says why, a Kindle connection skips what
  needs the file and still delivers, the shelf card on the Daily tab and the Readership card
  show the message, and `digest morgue send` stops with it. A fresh paper built for a reader
  app logs the sections it left out. See [how it works](docs/how-it-works.md).
- **And for the library's own files.** `library.json`, `upgrades.json`, the calibre shelves
  and write-back settings, the reading log and the watched folder's list of files already tried
  are kept the same way. Settings → Library says when `library.json` doesn't read, the Books tab
  lists it with its warnings, and a watched folder whose list doesn't read stops (rather than
  adding every EPUB in it again) and says so beside the folder in Settings and once in the app.
- **And for your Kindles and highlights.** `devices.json` (your choices per Kindle),
  `koreader-documents.json` and `highlights.json` are kept the same way. Settings → Highlights
  shows the message; a Kindle connection still delivers and skips only what needs the file.
- **And for the bookmarklet, the reader server and the reMarkable.** A `bookmarklet.token` that
  isn't a token is no longer replaced by a new one (which broke every installed bookmarklet);
  the message says that deleting it makes a new token and the bookmarklets then need installing
  again. A new token is private to you (0600), and an older one readable by others is made
  private. KOReader's sync positions and `wireless.json` are kept the same way (`wireless.json`
  always 0600), and the wireless server doesn't start, saying why. A reMarkable host-key pin
  that doesn't read stops the SSH connection instead of trusting whatever key answers.
- **A Kindle plugged in during a build keeps its snapshot.** The app recording a Kindle's
  snapshot and an edition marking the highlights it printed both load, change and save
  `shelf.json`; when both ran at once, the one that saved last wrote over the other's change. They
  now take turns (a `shelf.json.lock` beside it); forgetting the shelf waits too.

## 0.16.1 — safer pictures, feeds and listeners

- **A damaged picture can't stop a paper or the Inbox.** A PNG with a broken palette crashed
  the picture decoder: one such photo on a page a feed links to stopped the whole Daily build,
  a book or recipe holding one stopped `watch` on every restart, and a send from the app
  stopped reporting progress. Small files could also make one picture take far more memory
  than its size: a PNG's compressed colour profile or text (over 500 MB for one pixel), a
  progressive JPEG of a few hundred bytes claiming 10,000 × 10,000 (900 MB), or a GIF whose
  frame is larger than the size it reports. The palette is now refused like any picture that
  doesn't read, the profile and compressed text are left out before decoding (pictures don't
  need them), a JPEG is refused when its decode would take over 512 MiB, every GIF frame is held
  to the pixel limit, and any other crash inside a picture decoder is an error for that picture
  only. Comic pages get the same checks. A progressive JPEG in colour can now be up to about
  59 megapixels (49 in CMYK), still far above any photo on the web; other JPEGs keep the
  100-megapixel limit.
- **Changing a book's title keeps its series and authors.** The Change title & author dialogs
  (before a send, on a Kindle, on a Kobo or PocketBook) opened with an empty series, so saving
  only a new title removed the book's series, for good on a library book. A book by two authors
  was also saved with one author named "Ann Author, Bob Writer". The series now stays as it is
  unless you type one ("Unchanged" in the empty field), and each author stays separate.
- **An Inbox book waits for its Kindle copy.** With a Kobo or PocketBook in use, a book dropped
  in the Inbox while the Kindle copy couldn't be made yet (no Kindle Previewer) moved to `Sent/`
  with only the e-reader's copy, and no later run made the Kindle's. It now stays in the Inbox
  until the Kindle copy is made, without a second e-reader copy. With no Kindle ever connected,
  it still moves on with the e-reader's copy.
- **A second paper shows the shared settings as set on the main paper.** On any paper but the
  main one, the KOReader over Wi-Fi and calibre connection settings, Subscriptions, and Your
  Reading's word count and Inbox folder could be changed, but the change was quietly dropped
  (and Remove on a subscription changed the main paper's). These now say "Set on <main
  paper>: every paper shares it." and are changed there.
- **A feed's login stays out of the paper.** A feed address with a user name and password in
  it (`https://name:password@…`) printed them in the story's Source line and in the
  "Unavailable today" note. Only the site's name is printed now.
- **The bookmarklet listener keeps running.** One request with a `%` before an accented letter
  stopped it, so both bookmarklets failed until the watcher restarted, and a client sending
  very slowly held up every other save. Such a request is now read safely, and each one has 5
  seconds in total to arrive.
- **The calibre password stays off the command line.** `deckle calibre write` passed the
  content server's password to `calibredb` as an argument, which other users of the computer
  can see in the process list. It now goes through a file only you can read, removed when the
  write ends.
- **Docker builds start from fixed images.** The image is built from base images pinned by
  digest, so two builds of one version match. The compose example now says that the web UI's
  port is plain HTTP on every network interface, and how to keep it on the machine.
- **Security updates in the libraries Deckle uses.** lettre, which sends email to a Kindle,
  fixes six flaws, among them a mail server reply a man-in-the-middle could forge during
  STARTTLS and a bare line break that could inject mail commands. SQLite (3.54) no longer can
  return uninitialized memory from a database in WAL mode, the RSA code used for SSH keys no
  longer leaks timing, and the bundled root certificates drop a distrusted authority. serde_json,
  which reads Deckle's JSON, no longer can overflow the stack on deeply nested input or let an
  unchecked raw value through. CI now fails on a dependency with a known vulnerability.

## 0.16.0 — a new look for Books, and cleaner Local news and puzzles

- **The Books screen looks better.** Bigger covers with depth, headings in a book serif, a
  series' missing books as slim markers in their place (a long run as one "1–5" tile), and an
  empty To send that shows where to drop books.
- **A scanned PDF is added at once.** Adding one to Books rendered every page before its row
  appeared, about half a minute for a 300-page scan, and the send rendered them again. The row
  now reads the PDF's title and author only; the pages are rendered once, when the book is sent.
- **Local is about your town.** A Google News search for your place (Local's, and each extra
  place's) also returned national stories that weren't about it, such as a New York Times story
  under "New York City", matched only by the outlet's name. Local now keeps a story only when
  the place appears in its headline or the first sentence of its teaser, with the outlet's name
  left out. Feeds you add as local, and interest searches, are not filtered.
- **Horoscopes stay off the front page.** A horoscope, lottery result, almanac or "tonight's
  sky" item arriving through a news feed such as Entertainment could take one of the front
  page's headline tiles, lead the paper when there was no local story, or be teased above the
  masthead. Recurring features like these now never reach the front page, the cover's
  headlines or Tomorrow's paper; the next news stories take their place.
- **The daily mini stays clean.** Adult and bodily words, and clues that use them, are kept out
  of the mini crossword's word list and clues.
- **The AI page tells an OpenAI endpoint by its host.** An endpoint was taken for OpenAI's own
  whenever `api.openai.com` appeared anywhere in it, even in the path of a server on your network.
  The page now goes by the hostname to say whether text leaves this computer.
- **Security updates.** The app updater now uses zip 9.0.5, which fixes a critical flaw in
  how zip files are read (the Windows updater unpacks one), and the test runner moves to vitest
  4.1.12.

## 0.15.0 — news in your language, and safer servers and fetching

- **A fresh-paper folder can move to another paper.** Reconnecting a folder to a different
  paper, or to a paper deleted and made again, used to stop fresh-paper requests for every
  paper. Once the old paper's last request finishes, Deckle now removes its fresh editions and
  request statuses from the folder and connects the new one. A problem with one folder no
  longer holds up the others. ([daily.md](docs/daily.md#a-folder-belongs-to-another-producer))
- **Starting the app and the watcher together on a new computer works every time.** The
  private `producer.json` appears only once it is complete, so the second one to start reads
  it instead of failing. If an older version left it empty, the message now says to delete it.
  On a disk without hard links (FAT, some network drives) the file is written in place, and a
  crash during that first write leaves it empty, with the same message.
- **Refused requests no longer pile up.** A refused fresh-paper request is forgotten after
  three days instead of thirty, leaving its status in the folder, and is never queued again. A
  request first seen long after it expired gets one `expired` status. Statuses are rewritten
  only when they change, plus once every five minutes. A folder holding 1,000 finished
  requests leaves new ones unanswered, and the watcher log says so, until older ones age out.
- **Finished fresh-paper build folders are removed.** Each build left a folder in Deckle's
  private `press/jobs`; it's now removed when the build is recorded, and old ones are cleared
  when the watcher starts.
- **A failed re-send keeps the book already on the reader.** Sending a book again to a Kindle
  that mounts as a drive, a folder, or putting a kept copy back emptied the old file before
  writing the new one, so a full drive or a pulled cable left half a book under its name. The
  new copy is now written beside the old one under a hidden `.part` name and swapped in only
  when it's whole, as Kobo and PocketBook deliveries already were. A `.part` file a pulled
  cable leaves is removed on a later delivery once it's an hour old. A re-send needs room for
  one more copy for that moment (jloutsch/deckle#74).
- **Re-sending to an MTP Kindle checks the room first.** A book sent again to a Kindle Scribe,
  Colorsoft or 2024 Paperwhite deleted the copy there and then sent the new one, so a full
  Kindle ended up with neither. Now a send that won't fit is refused before anything is
  deleted, and the message says the old copy is as it was. A Kindle that can rename over MTP
  gets the new copy beside the old one and swapped in; whether any Kindle can is not known
  yet, so the others still delete first, and a cable pulled mid-send there still loses the old
  copy (the error now says so) and can leave a partial file under the book's name until the
  book is sent again. Details in [docs/devices.md](docs/devices.md) (jloutsch/deckle#74).
- **A download from an MTP Kindle that stops short is an error.** A cable pulled while a book
  or its reading position was read off the Kindle returned the bytes so far as the whole file,
  so a kept copy could be cut off. Now it fails and says how much came (jloutsch/deckle#32).
- **Put back can't leave a Kindle with neither copy.** It removed the upgraded book first and
  then copied the kept one in, so a failed copy left nothing. Now the kept book goes in first,
  then the upgraded one comes out, then the kept reading position and notes go in (last,
  because a `.kfx` and an `.azw3` of one name share a `.sdr` folder). If any step fails, the
  upgrade stays in the list to try again, and the message says what's on the Kindle (jloutsch/deckle#33).
- **One bad outbox entry no longer stops the push.** An entry that couldn't be sent (an empty
  prepared book, a file the Kindle refused) stopped every push at that entry, so nothing after
  it went, ever. Now the rest go, and the push prints `not sent: <name>: <why>` for it on every
  push while it waits in the outbox; this holds for Kindles, Kobos and PocketBooks. A reader
  unplugged mid-push, or one that can't be written to at all, stops it with one message instead
  of one per entry (one locked book on it costs only that book), and a reader mounted at a fixed folder that's been unplugged gets nothing
  written into that folder, whether by a push, a send, a put back or a restore. `digest push`
  fails only when the push stopped, and `digest run` only when its own edition didn't go, so the
  scheduler no longer prints the paper again all day for another book's sake; the Daily tab
  lists what wasn't sent under the run's result. A run still counts as failed while any connected
  reader hasn't got the edition, even if another has, and the scheduler's re-run then sends it
  again, replacing the copy, to the readers that already have it. A failed prune after the deliveries is a warning beside them, not an error that hid
  them. A book and a PDF with the same name now both go; only a paper's dated edition queued in
  both forms sends just one, and if that one fails the other goes in its place. A book whose
  X-Ray, Word Wise or thumbnail couldn't be written is now counted as delivered with a warning,
  so `kindle upgrade` and `library reprocess` no longer say the old copy is still there when
  the new one replaced it (jloutsch/deckle#75).
- **A file nested too deep is refused instead of crashing Deckle.** An EPUB, Word, OpenDocument,
  RTF, FictionBook or Kindle file nested more than 256 levels deep (tags in tags, RTF groups in
  groups; real books stay under 30), or a KFX or KPF whose data nests more than 128 deep, used
  to overflow the stack and close the app or the server. It's now refused with "this file is
  nested more than 256 levels deep" (128 for KFX). A comic's ComicInfo.xml nested that deep is
  ignored, as an unreadable one is. A story for The Daily nested that deep still prints: past
  the limit its text is set plain, in the EPUB and in the PDF edition. A feed nested that deep
  is reported as unreadable, like any feed that won't parse, and so is a feed whose XML
  declaration made the feed reader stop the whole edition (a second declaration naming
  another encoding): it now costs that feed only.
- **A hostile zip can no longer crash Deckle or fill its memory.** An EPUB, KPF or CBZ whose
  entries claim an impossible size (a 1 KB file declaring 2^60 bytes aborted the app) or unpack
  past a limit is now refused with an error that names the limit: 256 MB for one file inside, 1
  GB for a whole book, 4 GB for a comic. Real books are far inside them; the limits are in
  [docs/books.md](docs/books.md#size-limits).
- **A hostile MOBI or AZW3 can no longer hang or crash an import.** Counts in the file are held
  to what it holds (an index claiming four billion entries took minutes; a string length
  panicked), its text stops unpacking at its stated length, at most 256 MB, and its fonts at 32
  MB each and 256 MB together.
- **Word documents, CBRs and text files have limits too.** A `.docx` that unpacks past 50 MB,
  pictures included, is refused. A CBR is now read through bsdtar as a stream, each page at
  most 256 MB and the comic 4 GB, instead of unpacked whole to a temp folder first; a page
  with an absolute path, a `..` or a link is refused. A text file with more than 10,000
  headings keeps the rest in its last chapter.
- **Huge pages and pictures no longer exhaust memory.** A PDF page box wider than the PDF
  specification allows (a 2 KB file asked for 20 GB and aborted) is laid out as 14,400 pt wide,
  and a page rendered as a picture is held to 100 megapixels, rendered smaller when it's bigger;
  one rendered page is kept while its figures are cut, not every page of the book.
  A picture in a book, a chosen cover or a web photo over 100 megapixels is refused before it
  is decoded. Comic pages keep `image`'s own 512 MiB limit on one decode; fitting a page to a
  screen can briefly take about twice that.
- **A hostile KFX or KPF is held to limits as it is read.** A symbol table claiming more
  than a million symbols, an entity table whose rows add up to more than the file, and
  positions or page ranges past what the book's text can hold (one a character, one an
  element) are each refused. Pictures and fonts in the book hold no positions, so padding
  them doesn't raise the limit. A book that decodes to more than 5,000,000 values (about
  2.5 times the largest real book seen; about 1.6 GB of decoded tree) is refused as it is
  read: a 500 KB KPF of repeated tiny values used 4.6 GB. A long name used many times counts
  a value for every 64 bytes of each copy. The limit covers what is decoded, not the copies
  the conversion makes of parts of it afterwards (jloutsch/deckle#79).
- **The desktop app asks again before removing or replacing.** Remove on a Kobo, PocketBook or
  reMarkable deleted the chosen books at once, and sending a puzzle book that was already there
  replaced it, ink and all, without asking "Replace it?". Both now show the question and wait for
  the answer (jloutsch/deckle#88). The web app always asked.
- **Adding a book again under a name that differs only in case keeps it.** On a Mac (or any
  case-insensitive disk), adding `mini.epub` when the library held `Mini.epub` deleted the copy
  just written, and a library scan then removed the loose file too, leaving no copy of the
  book. The library now keeps the one file.
- **Two different files with the same name are two books.** A text, Word, RTF or comic file
  without its own identifier is known by its title and author, and a text file's title is its
  name, so adding `home/notes.txt` replaced the book from `work/notes.txt`. Such a file now
  updates a book only when it's the same file or the library's own copy; anything else is filed
  as a new book. An EPUB with the publisher's identifier still updates its book in place.
- **A second paper no longer deletes the first one's editions on a Kobo or PocketBook.** Its
  files (`deckle-daily-kid-courier-…`) were counted as the main paper's editions and took their
  places, so every one of the main paper's editions was removed, the newest too. Now only a
  paper's own dated editions count toward its `keep`, and each paper on the reader is pruned
  by its own, as on a Kindle.
- **A send no longer removes a different book from the Kindle.** Two books can get the same
  Deckle ASIN, and sending one removed the other, with its notes and highlights. Deckle now
  removes an older copy only when its title and author match too; another book with the same
  ASIN stays, and the send says so.
- **Long older Kindle books in other alphabets import.** A MOBI 6 book with no page breaks,
  more than about 200 KB of text and letters outside ASCII (Cyrillic, Greek, accented Latin)
  failed to import; it's now cut into parts between paragraphs as English
  books are.
- **The bookmarklets ask before they save.** Save to paper and Save recipe now open a small
  Deckle window showing what they'll save, and save when you press **Save**. Before, the
  bookmarklet carried a key the page you clicked it on could read, and with it any page could
  add to your reading. Bookmarklets you already have keep working
  ([docs/daily.md](docs/daily.md)).
- **calibre's wireless connection can't be held by a silent device.** A reader now takes the
  connection only once it has finished connecting (10 seconds at most), so a device that
  connects and says nothing no longer keeps every reader out. A wrong password slows that
  address, the same reader reconnecting after a Wi-Fi drop takes over its old session, and a
  reader's book list and the readers remembered are capped. A password is still optional; the
  card now says what it protects ([docs/daily.md](docs/daily.md#calibres-wireless-connection-books-over-wi-fi)).
- **The web app keeps to its folders.** Every path it sends, and every folder saved in its
  settings, now has to lie in `/config`, `/data` or `DECKLE_WEB_ROOTS`, as the file browser
  always did; before, a signed-in browser could list, copy or delete files elsewhere on the
  server. It also never writes into `/config/deckle`
  ([docs/docker.md](docs/docker.md#files-uploads-and-downloads)).
- **A saved page's pictures stay in its own folder, links followed.** A link in a saved page's
  folder could still point a recipe or story picture at any file on the computer; links are now
  followed before the folder is checked.
- **The Daily fetches only public addresses.** A feed's link, a page's image or a redirect can no
  longer point at your router, a NAS or a service on this computer and have it printed in the
  paper. Feeds, calendars and subscriptions you set up on your own network keep working; anything
  else there goes in `[fetch] allow_private`
  ([docs/daily.md](docs/daily.md#feeds-on-your-own-network)).
- **Wrong passwords slow only the address that sends them.** The web UI and KOReader over
  Wi-Fi now let each address get its password wrong five times, then make it wait, doubling up
  to five minutes. Someone guessing can no longer keep you out of the web UI, and the reader
  server, which didn't slow guessing at all, now does. Behind a reverse proxy, set
  `DECKLE_WEB_TRUSTED_PROXIES` so each client is counted on its own
  ([docs/docker.md](docs/docker.md#the-password)).
- **The web app no longer chooses programs for the server.** The calibredb path is shown but
  can't be changed from a browser, and the Kindle Previewer location is always the one saved on
  the server. Set either in the server's files
  ([docs/docker.md](docs/docker.md#whats-off-in-the-container)).
- **The web UI answers only to names you use.** It now refuses requests under a public host
  name you haven't listed, so a web page can't reach a server on your network by pointing its
  own name at it. Addresses, `localhost`, `tower`, `tower.local` and the like work as before; a
  public name you use goes in `DECKLE_WEB_HOSTS`
  ([docs/docker.md](docs/docker.md#the-names-it-answers-to)).
- **A mistake in `digest.toml` is named, not quoted.** The error gives the file, line and column
  and what's wrong, without the line itself, which could hold your calendar's private address
  and end up in a bug report. The same goes for `cookbook.toml`.
- **A `.kpf` can't make a conversion take gigabytes.** A structure the book names many times
  was copied in each time; the copies now count toward the same limit as the rest of the book,
  and a book past it is refused. Page numbers no longer copy the book's text, at four bytes a
  character for every place that names it; they read it where it is.
- **One deeply nested page can't hold up the paper.** A story, recipe or publisher page nested
  thousands of levels deep took minutes to hours to read, and the edition waited for it. Past
  256 levels, a page is now read flat, its text kept.
- **News in your language.** Local, each other place, each interest and each Google News topic
  can read another country's edition of Google News: pick Deutschland, España, France, Italia or
  Brasil under the section in the Daily tab, or set `hl`, `gl` and `ceid` by hand. On this day
  can come from another language's Wikipedia (`[onthisday] language = "it"`). Leaving them
  alone keeps the US English edition and English Wikipedia
  ([docs/daily.md](docs/daily.md#news-in-another-language)). Thanks to [@antoblu99](https://github.com/antoblu99).
- **The window opens faster.** At launch Deckle was starting Kindle Previewer twice to read its
  version, asking the system about each plugged-in reader, and counting the library, all before
  the window could draw. These now run in the background, and Previewer is started once per
  install instead of at every check. The device check every few seconds no longer stutters the
  window either.
- **Eleven fixes from a review of the whole project.** Thanks to [@jloutsch](https://github.com/jloutsch),
  who found and reproduced each one.
  - Removing a book from a Kobo or PocketBook no longer deletes the highlights of another
    format of the same name, and takes a KEPUB's own sidecar; a backup now copies a KEPUB's.
  - A reMarkable backup keeps documents that share a name (`Notebook.tar`,
    `Notebook (2).tar`) instead of writing one over the other and reporting both copied.
  - "Make again" on a puzzle book makes the same book: its seed lost its last digits on the
    way to the window. A different book never takes the name of one already there, and the
    same book keeps the iPad bundles it was sent as.
  - KOReader over Wi-Fi: today's paper always downloads, even when newer editions of other
    papers fill the recent list (it answered 404).
  - A Kitchen Book recipe saved from a page takes a picture only from the page's own folder,
    as the paper's stories do, and a recipe file's name is its id, whatever the file says
    inside.
  - No more crashes on a footnote with `&amp;` before a curly quote, a KOReader backup with a
    date out of range, or a clippings line that is a bare "- ".
  - Highlights: a byte-order mark before any title no longer splits one book in two, a title
    like `1984` or `True` is quoted in the note's frontmatter, and a book with tens of
    thousands of highlights groups in a moment.
  - X-Ray: "Drake" no longer loses its "Dr" before it's matched to "Francis Drake", names are
    merged the same way on every run, and a book with thousands of names is read in seconds
    instead of a minute.
  - The Books tab opens quickly with a large calibre library (20,000 books took two minutes).

## 0.14.0 — the paper in color on a Colorsoft, and two-column PDFs read in order

- **The paper in color on a Colorsoft.** Once Deckle has seen a Kindle with a color screen (a
  Colorsoft or a Scribe Colorsoft), the paper keeps its photos in color, as the Kindle book and as
  the Scribe PDF; they were always gray before. A gray Kindle gets the same paper and shows them
  in gray. `photos = "color"` or `"gray"` under `[sync]` settles it by hand
  ([docs/daily.md](docs/daily.md#photos-on-a-color-kindle)).
- **Two-column PDFs read one column, then the other.** A journal's tight gutter (about 1.3 em,
  as in *Nature Communications*) is now found, so a left-column line is no longer glued to the
  right-column line beside it. Citations set as superscripts ("generations⁵³⁻⁵⁵") stay in
  their sentence instead of breaking it into short paragraphs, a full stop before one still
  ends the sentence, and an equation's tall bracket no longer shuffles the lines beside it
  together.
- **A paper's first page reads in order.** Author names stay on one line past their ORCID
  icons, a sidebar of dates beside the authors and abstract is read on its own instead of
  between their lines, and an abstract or author list set in larger type is a paragraph, not a
  heading. A figure caption set smaller than the text no longer runs on into it.
- **More displayed equations become pictures.** An equation whose symbols are in a math font
  Deckle didn't know (Advent's, MathTime's) and whose letters are in the text font was
  scrambled into its pieces ("heat = X T Txpct 2 ð Þ cum day"); it's now cut from the page whole.
- **A shorter README.** A section for each of the app's five tabs (the Cookbook and Puzzles had
  none of their own), shorter tables, and the long parts moved to pages of their own:
  [docs/books.md](docs/books.md), [docs/readers.md](docs/readers.md),
  [docs/cli.md](docs/cli.md) and [docs/how-it-works.md](docs/how-it-works.md), with the AI
  editor's setup in [docs/daily.md](docs/daily.md#the-ai-editor). **What goes online** now lists
  the Kitchen Book's two: a recipe's page when you save it, and the optional engravings.
- **Deckle in Unraid's Apps tab.** The container is listed in Community Applications: search for
  **Deckle** in the Apps tab. The template now also offers the ports for KOReader over Wi-Fi
  (47220) and KOReader's calibre connection (9090), and the reader server's address, under
  **Show more settings**. It's filed under Books and Productivity, with screenshots. It's edited
  in `docker/unraid/deckle.xml` and copied to
  [CasaVargas/deckle-unraid](https://github.com/CasaVargas/deckle-unraid), which Community
  Applications reads.

## 0.13.0 — the Devices tab, the paper as a PDF on a Scribe, and the app in six languages

- **The Devices tab: Kobo, PocketBook and reMarkable libraries.** The Kindle tab is now
  **Devices**, with a chip for each Kindle and each other reader connected: a Kobo or
  PocketBook as a USB drive, a reMarkable over its USB web interface or SSH. Each gets a page
  with every book (title, author, folder, format, size), how far it's read and when (a Kobo's
  database and KOReader's sidecars; the reMarkable's own page count), the space left, search
  and sort, **Remove** for the ones you tick, and **Back up** (now, or to a folder) with the
  last backup's date.
  - A Kobo's `KoboReader.sqlite` is read from a copy and copied aside into
    `reader-backups/<reader>/databases/` before anything is removed; the Kobo drops a removed
    book from its library when it's next ejected. Books bought from Kobo are listed and never
    removed. KOReader's `.sdr` notes go with a removed book and come along in a backup.
  - A reMarkable over its web interface backs up each document as a PDF with its handwriting,
    and can't delete. Over SSH, a removed document goes to the tablet's trash (and the tablet's
    reader restarts to show it), and a backup keeps each document as a `.tar` of the tablet's
    own files, handwriting included.
  - Backups go to `reader-backups/<reader>/<time>/` beside `digest.toml`, with a
    `backup.json`. New commands `readers_list`, `readers_library`, `readers_remove`,
    `readers_backup` and `readers_last_backup` (also in the web app); the logic is
    `deckle_core::reader_library`. Signing in to a reMarkable over SSH moved to
    `deckle_digest::remarkable_login`, shared by the command line and the app.
- **Deckle in six languages, corrected by readers.** A new **Language** row under Settings →
  About offers English, Deutsch, Español, Français, Italiano and Português (Brasil), each named
  in itself; switching is live, and the choice is remembered. So far it covers the welcome (with
  its schedule and bookmarklet lines) and the Language row; the rest of the app is still in
  English and moves over one area at a time. Each language began as an AI draft for its readers
  to correct, and a French reader has already corrected the French. The Language row says so
  and links **Help translate** to [docs/translating.md](docs/translating.md), and a
  **Translation fix** issue form takes a correction without touching a file. With no choice
  made, Deckle follows the browser's languages (Mexican Spanish gets Spanish, European
  Portuguese the Brazilian), and the page's `lang` follows the choice so a screen reader speaks
  the right language. A new language is one file in `apps/desktop/src/locales/`: a half-done one
  can be merged, and shows up once it's complete and listed in `LOCALES`.
- **Edit a book's details anywhere it is.** Title, authors and series:
  - **Before it's sent:** **Change title & author for this send…** on a queued book's menu
    writes them into a copy of the book for that send (a DOCX, TXT or other import is made an
    EPUB first); the file you added is never changed, and the library keeps the edited copy.
    `RunRequest.details` (`BookEdit`).
  - **On a Kindle:** **Edit details…** in a book's drawer finds what it can be rebuilt from
    (`device_edit_source`): the library's copy (fixed for good first), its original in
    calibre or a folder (never changed), or the Kindle's own DRM-free AZW3/MOBI made an EPUB.
    It goes on the Books tab as an upgrade, replacing the Kindle's copy on send; the old copy
    and its notes are kept, and **Put back** undoes it. The new copy starts without a reading
    position or highlights on the Kindle (written out first when a highlights folder is set).
    Store books, DRM and KFX with no original say why they can't be changed.
  - **On a Kobo or PocketBook:** **Edit details…** on the Devices tab rewrites an EPUB's or
    KEPUB's own details in place (written beside it, then swapped), and on a Kobo its library
    entry (`Title`, `Attribution`, and `Series`/`SeriesNumber` where the firmware has them), the
    database copied aside first (`kobo_shelves::set_book`). **On a reMarkable over SSH:**
    **Rename…** sets the document's name.
- **Removing a book Amazon delivered says what happens.** Removing a book bought from the
  Kindle Store or sent to Kindle by email takes only the download: Amazon keeps it in the
  account and the Kindle can still list it under All. The Kindle drawer's and This Kindle's
  confirmations now say so and point to Remove from library or Manage Your Content and
  Devices.
- **Puzzles tab, easier to read.** A theme that's greyed out now says why under the chips, not
  only on hover, with more exact reasons (the paper has no Puzzle page to keep headline words,
  none kept in the last 7 days, no interests followed, the Scribe not sharing looked-up words
  over USB, the paper's settings not loading). Making a book reports each step (gathering the
  words, making each puzzle, the AI's clues, laying out the pages) with a whole-book bar, a
  percentage and the time so far (`puzzles-progress` now carries `stage`). The preview stays
  beside the form and scrolls on its own, so a long crossword's clues no longer push Your
  books off the page. The Daily, Puzzles and other wide tabs use up to 1480 px instead of
  1120 px on big screens.
- **The paper as a PDF on a Kindle Scribe.** Each Kindle can take the paper as the Kindle book
  or as a PDF laid out for a Scribe's screen, which its pen writes straight onto: **Send the
  paper as** on This Kindle in the Devices tab, `deckle devices paper pdf|book [--kindle …]`, or
  `paper = "pdf"` under `[sync.devices."<id>"]`. While any Kindle asks for it, the build also
  makes a `kindle-scribe` PDF edition and queues it beside the Kindle book; each push sends the
  one that Kindle takes and drops the other. Pruning counts `.pdf` papers with `.kfx` ones.
  `[email] pdf = true` (**Send it as a PDF to write on** on the email card) emails the same PDF
  instead of the EPUB, as `application/pdf` and never with "convert" in the subject, so
  Amazon keeps it a PDF.
- **The puzzle page no longer looks like tables on a Kindle.** The mini's grid and the word
  search, and yesterday's answers to both, are drawn as square PNG pictures in the EPUB instead
  of HTML tables, which a Kindle (Enhanced Typesetting) stretched to the column's width with a
  zoom button under them. Yesterday's word search loops each word in gray. The search's words
  print as one line-wrapped paragraph, theme words in bold. The PDF edition and the iPad
  bundle are unchanged.
- **Puzzle books for the iPad, as data.** A puzzle book can be written as a bundle the way an
  edition is: a `deckle-puzzles-<title>-<date>-<seed>.decklepuzzles` folder with `book.json`
  (every puzzle of every kind with its full solution, so Check and Reveal work offline) and a
  cover, written through the same hidden-folder-then-rename staging as the edition bundle, the
  manifest last. The same options, seed and date give the same book as the PDF: one `make`, two
  writers. `deckle puzzles <kind> … --as bundle` writes one to `-o` or `--to <folder>`; a bundle
  already there is never overwritten without `--replace`. The format is documented in
  `docs/superpowers/specs/2026-11-03-puzzle-book-bundle-design.md` with an MIT schema,
  `docs/formats/puzzle-book.schema.json`, and a sampler of every kind under `fixtures/puzzles/`.
- **Send to iPad.** The Puzzles tab's **Your books** gets **Send to <name>** for every export
  folder whose format is bundle (an iCloud Drive folder the iPad's reader watches), beside Send
  to the Kindle and Save a copy. The book goes as a bundle, made again from its saved request
  with the same seed and date; a bundle already there asks before it's replaced, since the
  reader may hold ink on it. The row says where it went.
- **Every Sunday, with the paper.** A paper's new `[puzzles]` table (`sunday = true` and the
  recipe: kind, count, size, difficulty, theme, clues; a switch and the recipe at the foot of
  the Puzzles tab) has the Sunday morning run make the book after the edition is in place and
  write it beside the edition in every bundle export, marked with the paper and the Sunday it
  belongs to, so the reader shelves them together. `keep` prunes editions, never books, and a
  Sunday run again leaves the book as it is.
- **What the iPad solved comes back.** The reader writes a return per book under
  `.deckle-returns/<reader>/puzzles/<book-id>.json` (`docs/formats/deckle-puzzle-returns.schema.json`,
  MIT, with a fixture): per puzzle, done, seconds and its own ink by kind. Your books shows
  "n of N solved on the iPad" beside the Kindle's count, merged across readers by the latest
  per puzzle; `deckle puzzles solved <bundle>` prints it. The daily word search's found words
  come back too (returns 1.2, `puzzle.search`), and tomorrow's "yesterday's answers" ticks them.

## 0.12.1 — the AI on this Mac asks for the model it installed

- **Fixed: the AI on this Mac asked for a model it hadn't installed.** With Settings → AI on
  **On this Mac** and no model named, the checklist installed the model for this machine's
  memory (`qwen3:8b` on 16 GB or more) while X-Ray, recaps, the editor and puzzle clues asked
  Ollama for the smallest one, `qwen3:4b`, and got "model not found"; X-Ray fell back to basic
  descriptions with only a warning. Every request now resolves an empty model the way the
  checklist and `deckle llm pull` do. (#308)

## 0.12.0 — a local model that sets itself up, and the Puzzles tab

Everything since 0.11.0 was tagged: an AI that runs on your own computer with nothing to
configure, one setting for it across the books and every paper, and a fifth tab that makes
puzzle books to solve in ink, themed on what you read.

- **Ollama, on this computer, as its own choice.** `--llm ollama`, `[llm] provider = "ollama"`
  and "Ollama, on this computer" in the app talk to Ollama's own API instead of its
  OpenAI-compatible shim, so Deckle sets the context size itself (the Daily editor's one
  request no longer silently overflows Ollama's 4k default), turns thinking off, holds the
  model to a JSON schema for X-Ray and the editor, and needs no key. The default model is
  `qwen3:4b`, or `qwen3:8b` on a machine with 16 GB or more. New: `deckle llm check` (is
  Ollama running, is the model installed, does it answer, and what to do about whichever
  isn't) and `deckle llm pull` (download the model, with progress). A local model gets
  shorter story excerpts in the editor's request, and a paper too long for one request says
  so in its note.
- **Settings → AI.** One page for where the AI runs, for X-Ray, chapter recaps and the Daily
  editor alike: **Off**, **On this Mac** or **A service online**. On this Mac is a checklist
  that fills itself in: Ollama running (with **Get Ollama**, and a check every few seconds
  until it answers), the model installed (**Download**, with a progress bar and a Stop) and
  **Try it**, then a line on what to expect. Advanced holds every model Ollama has and an
  address for Ollama on another computer. The service card keeps the provider, model and key
  fields with a price table beside them. Reading aids and Online & privacy point there, and
  Online & privacy says "nowhere online" when the model runs on this Mac.
- **The Puzzles tab, and four new kinds of book.** A fifth tab makes a write-on puzzle book:
  crossword, word search, sudoku, and now word ladders (three a page, the rungs by
  difficulty), cryptograms (public-domain quotes or your own, letters given by difficulty, a
  key to work in), nonograms (Deckle's pictures and shapes, every one solvable by line logic,
  or your own photo as puzzle 1) and mazes (6 to 40 a side, the path drawn in the answers).
  The first page is previewed as it will print while you change the options, a progress bar
  follows the making, and every book is kept in `~/Deckle/Puzzles` with the options that made
  it, so **Make again** gives the same book and **Send** copies it to the plugged-in Kindle or
  **Save a copy** to a folder. The same four kinds on the command line: `deckle puzzles
  ladder|cryptogram|nonogram|maze`.
- **Crosswords and word searches about what you follow.** A theme for the book: your interest
  sections (pick which) or the whole week's paper, with the words from the headlines the Daily's
  puzzle store keeps and the headline as the clue; the words you looked up on the Kindle, clued
  with the definition you tapped; your cookbook's dishes and ingredients; or a subject the AI
  writes about, words and clues both. With the AI on (Settings → AI), any crossword's clues can
  be rewritten as trivia, cryptic, or for a kid, one request a puzzle, every clue checked so it
  never names its answer. `deckle puzzles crossword --theme interests --interest Rust --clues
  cryptic` does the same. Design: `docs/superpowers/specs/2026-11-02-puzzles-tab-design.md`.
- **The welcome shows the back pages.** A fourth page in the first-launch tour: the Mini with
  yesterday's headlines as its answers, the word search, the word ladder, the almanac, the
  horoscope and On this day, how a Kindle's notes mark the answers, the puzzle books to write
  on, From Your Shelf, and the AI model with a link straight to Settings → AI. The miniature
  paper beside it shows a crossword grid on that page.
- **One setting for the paper too.** A paper's AI editor now runs where Settings → AI says,
  with the key saved there when the environment has none, so there's nothing to copy between
  Books and the Daily. A `[llm]` table that names a provider, model or endpoint stays that
  paper's own (the command line's and Docker's way, and **Advanced** on the paper's sheet);
  one from before this, with only an endpoint, keeps meaning an OpenAI-compatible server.
  Design: `docs/superpowers/specs/2026-11-02-local-model-design.md`.

## 0.11.0 — every reader, comics, puzzle books and KOReader

About sixty pull requests since 0.10.0, in ten themes.

**The reMarkable, wireless and with books.** Until now a reMarkable only got the paper, only
over the USB cable.

- **Books to a reMarkable.** `deckle run --to remarkable` and **Send to reMarkable** on the
  app's Inbox send books the way the paper goes: a comic (CBZ, CBR, a folder of pages, a scan)
  as an image-only PDF, one page per image fitted to the `[remarkable] screen` and grey unless
  the panel is colour; any other book as an EPUB, with its Who's who page and recaps if asked.
  They wait in the reMarkable's outbox until it answers, then `deckle digest push` or `watch`
  sends them, with or without the paper set up. A publisher's fixed-layout EPUB is refused for
  now, since the tablet's reader would reflow it.
- **A reMarkable over SSH.** `[remarkable] transport = "ssh"` writes the paper and books
  straight into the tablet's document folder, over Wi-Fi as well as the cable, in a Deckle
  folder, and prunes old papers there, which the web interface can't do. The password (from
  the tablet's Settings → Help → About) is kept in the system keychain by `deckle digest
  remarkable password`; the host key is pinned on first use. The tablet's reader has to
  restart to show new files, so Deckle restarts it only when the tablet has been idle for ten
  minutes, and says so otherwise. Deckle never changes a tablet setting: SSH over Wi-Fi, and
  Developer Mode on a Paper Pro (a factory reset), are yours to turn on, and the docs say so.
- **Easier to reach.** `[remarkable] address` (**Address** on the card) points Deckle at a
  tablet whose web interface you've put on your Wi-Fi, instead of the USB link. `deckle
  devices` lists the tablet when it answers. And `docs/daily.md` says how to pull the paper
  from Dropbox, Google Drive or OneDrive with the tablet's own integration, no cloud account
  with Deckle.
- **The Paper Pro Move gets colour.** `[remarkable] screen = "remarkable-paper-pro-move"` now
  sends the paper's photos and a comic's pages in colour, as the Paper Pro does; it had been
  treated as a grey screen (#297).

**Comics, manga and scanned books, on every reader** (#20). A page of pictures goes to each
reader as pictures, fitted to its screen.

- **Bring in a comic any way you have it.** A `.cbz`, a `.cbr` (through the system's
  `bsdtar`), a folder of page images, a fixed-layout EPUB or AZW3, or a scanned PDF, with or
  without an invisible text layer. Drop it on the window, keep it in the library, or queue it
  from the Inbox. Two-page spreads are split at import; `ComicInfo.xml` gives the title and
  series.
- **Kindle.** A comic arrives as a fixed-layout AZW3, which the Kindle opens as it would a
  bought comic, with its pages fitted to that Kindle's own screen: nineteen models known by
  their serial number, the Colorsoft in colour. Checked on a Kindle Scribe over MTP (#278).
- **Kobo and PocketBook.** A fixed-layout EPUB without the KEPUB markup Deckle normally adds,
  which would break picture pages. Thirty Kobo models are recognised and fitted; a colour Kobo
  keeps colour.
- **Reads right to left.** A checkbox on the comic's row in the app, remembered per book, for
  manga, and `deckle run --direction rtl` on the command line. A comic that says so in its
  own metadata gets it without asking.
- **Send a PDF as it is.** `deckle send` copies a PDF, TXT, AZW3 or MOBI to a Kindle or a
  folder untouched, under its own name. On a Scribe 2024 that's the way to put a document on
  the tablet that takes pen ink.

**Puzzle books you solve in ink on a Kindle Scribe** (`deckle puzzles`). A device test
settled that only a PDF takes pen ink on the Scribe, so these are PDFs: a title page, one
puzzle per page, the answers at the back, and a `--screen` for a reMarkable, an iPad or A5
paper. See [docs/puzzle-books.md](docs/puzzle-books.md).

- **Word search books.** Pick the size (8 to 20) and the directions, or give your own words.
  Every puzzle is checked against a blocklist so nothing rude appears by accident.
- **Crossword books.** Any size from 5×5 to 15×15, symmetric, filled from a 45,000-word
  clue list drawn from Wiktionary. A grid that won't fill takes rarer words and says so.
  `--words` with `word: clue` lines seeds each puzzle with as many of your own as will fit.
- **Sudoku books.** Easy, medium and hard, each with exactly one solution. A hard puzzle is
  always solvable by logic, never a guess.
- The same options, seed and date make the same book, byte for byte, and each run prints the
  command that makes it again. Books go to a folder or straight to a plugged-in Kindle.

**AI recaps for books, without spoilers** (#29). Optional, with the model you already set up
for X-Ray (Anthropic, OpenAI, or a local server). Nothing is bundled and nothing is sent
unless you turn it on.

- **Chapter recaps.** A short, labelled recap at the end of each chapter, written from that
  chapter alone so it can't spoil what's ahead. For Kindle, Kobo, PocketBook, a reMarkable
  and any EPUB reader. Results are cached, so a book is never summarised twice.
- **A Summary page** at the back of the book, the whole story including the ending, built
  from the chapter recaps rather than sending the book's text again.
- **A Previously page** for a later book in a series: what happened in the earlier ones,
  placed before chapter one and written only from those books' recaps, so it can't spoil the
  one you're starting.
- **Settings → Reading aids** has the switch and the app a per-book toggle; `deckle run
  --recaps` on the command line, which now stops up front if no model is set rather than
  after the whole conversion.

**KOReader as a first-class reader.** KOReader runs on jailbroken Kindles, Kobos,
PocketBooks, Boox tablets and reMarkables. Deckle now reads from it, serves it and manages it.

- **Highlights and progress from any reader running it.** Deckle reads KOReader's files
  beside each book, over USB or from a folder the reader syncs back, and never writes them.
  Highlights come out as Markdown like a Kindle's; books in progress reach From Your Shelf.
- **Today's paper over Wi-Fi, no cable.** Deckle's watcher serves an OPDS catalog on your
  home network, behind one account with a password of your choosing. KOReader browses it and
  downloads the paper and your books, a KEPUB for a Kobo. **Daily → Delivery** has the card
  and the two addresses; `deckle reader-server password|status` on the command line.
- **Progress sync, served by Deckle.** Point KOReader's own sync at the same address and
  every reader reports how far you read, down to the section of the paper, so the readership
  report is exact.
- **A Deckle plugin for KOReader** (`deckle koreader plugins install deckle`). It fetches the
  morning paper on its own when the reader wakes or joins Wi-Fi, checks the download, tidies
  its own old papers, and sets up progress sync with one tap.
- **Plugins, managed from Deckle.** List, install, update, remove and roll back KOReader
  plugins from a zip, a folder or a GitHub release, over USB. Switch them and user patches on
  and off. **Backup and restore** of KOReader's settings and reading data now carries plugins.
- **A plugin store.** A reviewed, pinned list of recommended plugins, each install checked
  byte for byte against the reviewed file, and a Discover list beyond it.
- **Settings → KOReader** in the app: the plugged-in reader, the Deckle plugin, your plugins
  with switches, and the store.
- **Papers open as designed.** Each paper Deckle sends to a reader carries KOReader settings
  for its fonts, styles and hyphenation, written once and never over your own.

**Deckle as the bridge to your calibre library.** calibre stays the library of record;
Deckle moves books out and reading data back, over Wi-Fi, and never edits calibre's database.

- **KOReader's calibre connection, answered by Deckle.** Tap *Connect* in KOReader and
  Deckle appears as calibre would. Your books, calibre's books and the paper go to the reader
  over Wi-Fi, with no plugin and no calibre running. The app shows every reader that has
  connected, its books and free space, and a queue; `deckle wireless` on the command line.
- **Reading data back into calibre.** Progress, finished, last read and rating into calibre
  columns you choose, through calibre's own tools. Off by default, with a preview, and a
  value you changed in calibre is left alone.
- **Highlights into calibre.** Every highlight and note as Markdown in a column, and
  optionally into calibre's own annotations.
- **Shelves from calibre rules.** A tag, series, author, column or saved search becomes a
  shelf on a Kobo or a collection in KOReader, holding the books that are actually on the
  reader. Only shelves Deckle made are ever changed.

**Kobo and PocketBook catch up with the Kindle.**

- **Who's who.** The people, places and terms Deckle finds for a Kindle's X-Ray now go inside
  the EPUB as a Who's who page at the back, on a Kobo, a PocketBook, a reMarkable and any
  EPUB reader. The first mention of each name in a chapter links to its entry, and back.
- **The paper to a Kobo over Dropbox.** Point an export folder at Dropbox's *Rakuten Kobo*
  folder as KEPUB and the Kobo fetches the paper each morning when you tap Sync. Deckle still
  signs in to nothing.

**The paper.**

- **A daily word search.** A 9×9 grid with eight to ten hidden words beside the mini
  crossword, with yesterday's answers, in every edition: EPUB, PDF and the bundle.
- **No repeat crosswords.** The mini once printed the same grid two days running, with the
  answers above it. A grid from the last sixty days is never reused.
- **Google News stories read in full again.** For a week, every story linked through Google
  News arrived as a stub. Dropped connections are retried and the reply is parsed properly.
- **Teasers stop at a sentence.** One teaser was a whole 37,000-character article. Teasers
  now end at a whole sentence within about 300 characters, and spaces around italics are kept.
- **No more "Full story unavailable offline."** A story the paper couldn't read in full (a
  paywall, a video page, a fetch that failed) still runs after the whole stories as a brief,
  but without that line, the way a `lead` section's briefs always have.
- **Kindle readership works again.** The print layout's section folios had hidden every
  section from the readership report.

**The app and the importers.**

- **A welcome on first launch.** Four pages: your paper and its morning schedule, the
  bookmarklets, and where things are. The Save to paper page watches for your first save and
  says when it landed. Beside the pages sits tomorrow's front page in miniature, in your
  paper's name and masthead face, with the day's date and the press time as you set it; the
  first story you save lands on it as a clipping. **Settings → About** shows it again.
- **Bookmarklets you drag, not paste.** *Open the install page* (on the Reading room, the
  Cookbook's Add page and the welcome) opens a page in your browser with **Save to paper** and
  **Save recipe** as buttons to drag to the bookmarks bar, and how to show the bar in each
  browser. The web app shows the buttons in place. Copy is still there.
- **Messy Word and PDF files get their structure back** (#268). A document with no real
  headings gets chapters recognised from size, weight and "Chapter" lines, with no model and
  no network. Documents that already have structure convert as before.

**Fixes you'd otherwise hit.**

- The watcher restarts after an update. It used to keep running the old build until the next
  login, so a new bookmarklet hit an old watcher and got *Not found*.
- Kindle Previewer runs one conversion at a time. Two at once shared a scratch folder and
  both failed; jobs now wait their turn.
- Found on real readers: KOReader's own SSH plugin no longer gets Update and Remove buttons;
  a reader's free space shows correctly instead of 0 MB; the paper goes over the calibre
  connection once, not on every connect.
- A comic with a wide title banner no longer stretches every page to the banner's shape on a
  Kindle.
- A scan with an invisible OCR layer is treated as a scan, not as text to reflow.

## 0.10.0 — Deckle on Linux

- **Deckle in a container.** A Linux image, `ghcr.io/casavargas/deckle`, runs the Daily
  headless: it prints each paper on schedule, catches up a morning it missed, and emails the
  paper to your Kindle. Passwords come from environment variables, since a container has no
  keychain. There's a Compose file, an Unraid template, and Linux command-line tarballs (x86_64
  and aarch64) with each release. Kindle book conversion still needs Mac or Windows. See
  [docs/docker.md](docs/docker.md).
- **The app in your browser.** The container now serves the Deckle app on port 8080: the Daily,
  the Cookbook and your library, from any browser on your network. Set `DECKLE_WEB_PASSWORD` to
  turn it on; there's one password and no accounts. Files you pick come from the server's
  folders, and uploads and saved files go under `/data/Deckle`. Features that need a Mac or PC
  (Kindle book conversion, a plugged-in Kindle, the keychain, Show in folder, in-app updates)
  stay visible and say why they're off. A container set up without the web UI keeps working
  with no changes: with no password, the web UI stays off and the papers still print. See
  [The web app](docs/docker.md#the-web-app).
- **Email-only papers without Kindle Previewer.** A paper whose only way to a Kindle is
  email now builds and sends on a Mac or PC with no Kindle Previewer, instead of stopping with
  a Previewer error.
- **A new icon.** The morning paper on a warm board: a deckle-edged sheet, a Fraktur "D"
  masthead, columns of type and the mini crossword. On macOS 26 it's a Liquid Glass icon.

## 0.9.0 — no more black windows on Windows

- **No more console windows on Windows.** Opening the Daily tab popped a burst of black
  command-prompt windows (a Reddit reader spotted them on first launch). They were Deckle
  asking Task Scheduler about its edition task; the same thing could happen when a Kindle was
  plugged in or Kindle Previewer ran. Every such check now runs with no window at all.
- **Save recipe works on sites that block apps.** The Save recipe bookmarklet now takes the
  recipe from the page you're looking at, so sites like Food Network that refuse Deckle's own
  fetch work too. Copy the new bookmarklet from the Cookbook tab (or `deckle save
  --bookmarklet`) and replace the old one.
- **A site that refuses Deckle says so.** Pasting the address of such a site on the Cookbook
  tab now says the site doesn't let apps read its pages and what to do instead, not a raw
  HTTP error.

## 0.8.0 — the Kitchen Book, and a paper that looks printed

- **The Kitchen Book.** A cookbook that grows on your Kindle. Save a recipe from a recipe site
  and Deckle files it in a chapter (Breakfast, Mains, Desserts, …), with the site's photo made
  for e-ink. The book has its own cover and an index by ingredient, and every Kindle gets it as
  one book, *Deckle Kitchen Book*, brought up to date each time you plug in after adding a recipe.
- **A Cookbook tab.** Paste a recipe's address anywhere on the tab, or drop a link file, and see
  it before it goes in the book. **Recipes** lists the book by chapter, with search; open a
  recipe to change its chapter, picture or note. **Delivery** shows each Kindle and lets you
  leave one out. **Book settings** has the title, subtitle and chapters (rename, reorder, add).
- **Save recipes from anywhere.** A *Save recipe* bookmarklet sends the page you're on to the
  cookbook (`deckle save --bookmarklet` prints it). Links and saved pages dropped in the
  Inbox's new `Recipes` folder go there too, so with the Inbox in iCloud Drive an iPhone
  Shortcut can save recipes from your phone. Offline? Deckle keeps trying for a day.
- **Engravings of your dishes (optional, off by default).** Deckle can draw each recipe as an
  old-fashioned engraving, using an OpenAI-compatible image service and your own API key. Only
  the title, the chapter and up to eight ingredients are sent; the site's photo is kept.
- **The Daily looks printed.** Page labels like A1 and B3, page numbers, the day's top stories
  teased across the top of the front page, a lead story that continues inside, and pull
  quotes taken word for word from the story.
- **Newspaper columns in the PDF edition.** Stories are set in justified, hyphenated columns:
  two on a reMarkable, Paper Pro, iPad or A5, one on a Paper Pro Move or in large print.
  Columns balance on their last page, with a hairline between them, and never leave a lone
  line at the top or bottom.
- **Newsletter sign-ups no longer print inside stories.** The "Sign up for the … newsletter"
  boxes some sites put in the middle of a story are left out.
- **Who makes Deckle.** Settings → About now shows Casa Vargas, the studio behind Deckle, and
  its other apps.
- **Fixes.**
  - Books your Kindle filed under `Downloads` can now be upgraded.
  - *A paper you subscribe to* opens its setup row again, and signing in works again on BLOX
    papers that moved their login form.
  - Typing in a paper's settings no longer loses focus every few seconds.

## 0.7.0 — many papers, interests, and a redesigned app

- **A redesigned app.** Every tab was rebuilt, one at a time.
  - **Books:** one Add menu, Send at the foot of To send, search in the top bar, a selection
    bar, one-line statuses, and a drawer for each book with a details editor (description,
    tags, publisher, dates, ISBN, sort names) where Open Library suggests what a book is missing.
  - **Kindle:** the Kindle in the top bar and a Shelf that reads first, a drawer for each book
    on the Kindle, Upgrades as pick-then-one-button, This Kindle in two columns, Make room by
    why, and, unplugged, the shelf as Deckle sent it.
  - **Settings:** an Overview with search and a sidebar that says what's to do; Sending as a
    choice you can see; Word Wise and X-Ray on one Reading aids page; everything that goes
    online in one Online & privacy page; Library, Kindles, and Highlights & reading regrouped.
  - **The Daily:** tabs, a paper switcher and Today; Sections as one list, saved as you go;
    Add a section; the paper's own settings; Delivery in two groups.
- **Interests.** A section that hunts: a topic ("Rust", a team) searched every morning and
  kept only when a headline names it. The paper notices what you read and suggests new
  interests, the AI editor (when on) scores each story's relevance, and the paper can nudge
  you toward one.
- **The cover's top line reads "Printed this morning".** It used to borrow a magazine's old motto.
- **Other places need only a name.** The Daily searches Google News for a place's name; the second box is now an optional custom search. A place with just a name no longer prints "Unavailable today".
- **Ten masthead faces, and a new default.** The Daily's title can be drawn in Manufacturing Consent (the new default), Grenze Gotisch, Pirata One, Texturina, UnifrakturMaguntia (the old default; `masthead = "blackletter"` still picks it), Playfair, Bodoni, Caslon, Old Standard or Inter, all under the SIL Open Font License. A face without a letter of your title falls back to Manufacturing Consent, then Old Standard.
- **Local no longer repeats a story.** The Daily's Local section skips a story an earlier section already printed and refills with its next one.
- **The Daily: a paper you subscribe to prints in full.** BLOX (TownNews) papers: sign in once, pick its sections, and they print as their own section group. Stories your plan doesn't cover print as a stranger sees them, with the reason.
- **Papers you subscribe to.** The Daily: accounts for the papers you subscribe to (`deckle digest
  subscribe`), with the password in the keychain. A story the site withholds prints as a headline
  saying why.
- **Many papers.** One Mac can print a paper for each Kindle: `papers/<slug>.toml` beside
  `digest.toml`, with its own title, sections, keep and email address. `kindle = "Mom's Kindle"`
  sends a paper only to that Kindle. `deckle digest papers` lists them, and `--paper <slug>`
  works on one. Each paper is pruned by its own `keep` and keeps its own readership, puzzles
  and Morgue folder.
- **Large print.** `large_print = true` in a paper's file lays it out for big type: no small
  print, bigger headlines, heavier rules, the forecast one day a line, and one photo a story.
  The Kindle's own text size (Aa) still sets how big.
- **A schedule per paper, with days.** `deckle digest --paper kid-courier schedule --at 07:00
  --days sat` builds that paper on Saturdays only. Every paper gets its own job, and a removed
  paper's job goes the next time the schedule is set.
- **Several Kindles in one home.** Name each Kindle (`deckle devices name`, or This Kindle in
  the app) and send to it by name with `deckle run --kindle`, or drop books in an Inbox folder
  named after it. A book for a Kindle that isn't plugged in waits in the outbox, and no other
  Kindle takes it; `push` and `watch` say what's waiting and for whom. The app's Kindle picker
  shows the names.
- **DRM-free Kindle books become real KFX.** Import `.mobi`, `.azw`, `.azw3` or `.prc`. AZW3
  books are rebuilt from their KF8 part. Older MOBI files have their Mobipocket HTML cleaned
  up: links, pictures and the contents come through, and HUFF/CDIC-compressed text is read.
  Either way the book gets KFX typesetting, page numbers, X-Ray and Word Wise. DRM-protected
  files are refused, never decrypted.
- **RTF becomes a book.** Import `.rtf` from TextEdit, WordPad, Scrivener or older Word, the same
  way as Word documents: headings become the contents, and formatting, lists, tables, pictures,
  links and pop-up footnotes come through. Text in older code pages (Cyrillic, Japanese and
  others) decodes correctly.
- **OpenDocument text becomes a book.** Import `.odt`, `.ott` or flat `.fodt` from LibreOffice
  and friends, the same way as Word documents: headings become the contents, styles become bold,
  italics and the rest, and lists, tables, pictures and pop-up footnotes come through.
- **FictionBook (FB2) becomes a book.** Import `.fb2` or `.fb2.zip` with its chapters and
  contents, pop-up footnotes, poems, tables, embedded cover and illustrations, and the authors,
  series and language it declares. Files in windows-1251 and other declared encodings work.

## 0.6.0 — notes become books, and a more personal paper

- **Markdown becomes a book.** Import a Markdown file or a folder of notes, including local
  images, tables, YAML metadata and links between notes. The library keeps a self-contained
  EPUB snapshot. Unsupported or missing links and images produce warnings.
- **Search across your library and Kindles.** Find titles, authors and series across library
  copies, a scanned connected Kindle and recorded sends. Historical sends are identified as
  records, not proof that a book is still on a device.
- **Book styles.** Choose Academic, Novel or Manual per queued book, or use `--preset` in the
  CLI. Presets set typography and enrichment defaults; fixed-layout content is left alone.
- **Language repairs and image accessibility checks.** Normalize language tags and fill missing
  document language declarations. Report images missing alt text without inventing descriptions
  or overwriting existing alt text. These checks work offline.
- **An optional Daily AI editor.** When enabled, it groups duplicate stories across sections,
  adds short section briefs and writes entertainment horoscopes. AI text is labeled; article
  bodies are preserved. Provider failures leave the original edition intact. Off by default,
  with provider credentials read from environment variables.

## 0.5.2 — the title's typeface, and a fix for Upgrades

- **Upgrades no longer offers a book it can't rebuild.** An older MOBI with no KF8 part (and no
  original on this computer) was listed as "can be upgraded" and then failed with "couldn't
  rebuild it cleanly". It is now left as it is and the Upgrades room says so ("1 older MOBI book
  Deckle can't rebuild"). A book whose original is in calibre or a named folder still upgrades.
- **The title's typeface, your choice.** `masthead` in `digest.toml` (or **The paper → Title font**
  in the app) sets the face the paper's name is drawn in on the cover and the PDF edition:
  `"blackletter"` (as before), `"serif"`, `"sans"`, or the path to a `.ttf` of your own. A
  file that can't be used falls back to the blackletter and the run says why. Inside the book the
  title is still your Kindle's own font.

## 0.5.0 — your library, a smarter Kindle tab, and other readers

- **The Books tab, a library as well as a queue** (Books and Kindle design, phase 5).
  - **Your library** sits beside **To send**: covers from Deckle's library, calibre and the
    folders you named. You can search it, and group it by series with the gaps called out
    ("The Expanse, 1–4 · 5 isn't in your library"). **Not on this Kindle** shows what that
    Kindle doesn't have yet. Pick books and add them to To send. With no library, the queue is
    the whole tab, as before.
  - **Before you send**: click a queued book's title for:
    - what Deckle will do: typography fixes counted, pop-up notes made, the cover, the mode and
      why, X-Ray and Word Wise, contents, pictures and warnings, worked out by running the
      stages before Kindle Previewer;
    - the first page of chapter one as a Kindle sets it, **Before** and **After** the
      typography pass;
    - **Cover**: its own, Deckle's typographic cover, or one of Open Library's (with Open
      Library on);
    - **Fix details**: title, authors, series and number, written to the library's copy and
      never to the original or calibre.
  - **Watch a folder** (Settings → General, off by default): EPUBs that land in it are added to
    the library.
- **The Kindle tab, in rooms** (Books and Kindle design, phase 4). Like the Daily tab, a rail
  down the left: **Shelf**, every book with its cover, a progress bar and when it was last
  opened (from the Kindle's own position files, now read for AZW3 as well as KFX), filtered by
  Reading, Not started, Finished, Amazon's own, Sideloaded or Deckle, sorted by recently read,
  title, author or size, and searchable; **Upgrades**, grouped by where each new copy comes from;
  **Highlights**; **Words**; and **This Kindle**: the space split by kind, **Make room** (finished
  books over 10 MB, second copies of a book, papers past `keep`) and **Back up**, which copies
  every DRM-free book and its `.sdr` (reading position, highlights) to this computer, Amazon's own
  left out. **Restore** puts a backup on any Kindle, leaving the books already there alone. CLI:
  `deckle kindle backup [--into DIR]` and `deckle kindle restore DIR`.
- **Upgrade from the Kindle's own copy** (Books and Kindle design, phase 3). A DRM-free AZW3
  (or a MOBI with a KF8 part) with no original on this computer is rebuilt as an EPUB from the
  Kindle's copy: its text, pictures, fonts, styles, links and contents come back, and a quality
  gate refuses a book that doesn't come back whole. The rebuild follows KindleUnpack's KF8
  path; two Project Gutenberg AZW3s rebuilt this way pass EPUBCheck with no errors. Older
  MOBI-only files, HUFF/CDIC compression and fixed-layout books are left as they are.
- **Upgrade books Deckle didn't send** (Books and Kindle design, phase 1). The Kindle tab now
  reads AZW3 and MOBI files too (title, author, cover, DRM) and lists the books whose originals
  are on this computer: in your calibre library (read-only, matched by calibre's id, ASIN, ISBN,
  then title and author) or in folders you name in Settings → General. **Upgrade** sends each
  through the Books tab with Enhanced Typesetting, page numbers, X-Ray and Word Wise in place of
  the Kindle's copy, which is kept with its `.sdr` (highlights, reading data); **Put back**
  undoes it. Books you're partway through aren't ticked at first. Store books and anything with
  DRM are never touched. CLI: `deckle kindle upgrade [--dry-run]` and `deckle kindle put-back`;
  `deckle kindle books` names each book's class.
- **The paper as data, version 1.1: fit for a 12.9-inch iPad** (Books and Kindle design,
  phase 2). Bundles now carry each photo as a full-size color master (up to 2400 px, JPEG 85)
  with its caption, credit, alt text, focus point and average color, and each story's byline,
  publish time, reading time, prominence, a paywall flag and a pull quote. Moving pictures
  stay the reader's job: parallax from the still. Every fetched story also loses boilerplate
  (newsletter sign-ups, "Advertisement", share prompts) and gets curly quotes and dashes;
  `deckle digest lint` shows what a page keeps and drops.
- **The Daily tab, in rooms.** Its fourteen cards are grouped into five rooms in a rail down the
  left: Today (the press bar, tomorrow's paper, the page plan and the week), Editions, Reading,
  Delivery and The paper, each with a line on what's in it ("Press at 05:30", "Kindle and 2
  more"). Delivery lists every place the paper goes, the Kindle, Email to Kindle, reMarkable,
  export folders, Kobo and PocketBook, one row each with its state, and opens a row's settings
  beneath it. This week's **All editions** now opens the Editions room.
- **The edition bundle, for reader apps** (edition bundle design, phase 1). `format = "bundle"`
  on an export folder writes each edition as data: `edition.json` with the front page plan, every
  story's text, link and photos, the weather as numbers and the crossword with its answers, beside
  the photos, cover and EPUB. It's a documented, versioned format (CC-BY-4.0 spec, MIT JSON
  Schema) that a native app reads; `digest build --bundle` writes one by hand.
- **The PDF edition and reMarkable** (other readers design, phase 4). The paper can be a PDF
  laid out for one screen (reMarkable 2, Paper Pro, Paper Pro Move, iPad, A5), with the masthead,
  weather strip, photos and crossword grid in place, an outline, front-page links and searchable
  text. `format = "pdf"` puts it in an export folder; `[remarkable]` (or the Daily tab's
  reMarkable card) uploads it to a reMarkable over its USB web interface when it's plugged in, no
  account needed. A reMarkable can't be pruned. Not yet checked on a real tablet.
- **PocketBook** (other readers design, phase 3). Plugged in once, a PocketBook gets the paper,
  long reads and Inbox books as EPUBs in a `Deckle/` folder, pruned to `keep`, and `deckle run`
  sends to it when no Kindle is plugged in. No Previewer needed. Its highlights and shelf aren't
  read yet, and it hasn't been checked on a real PocketBook.
- **Kobo** (other readers design, phase 2). Plug a Kobo in once and every morning's paper is
  also queued for it, and goes over as a KEPUB (page counts and reading statistics) in a `Deckle/`
  folder the next time it's connected, pruned to `keep`. Long reads and Inbox books go too, and
  `deckle run book.epub` sends to a Kobo when no Kindle is plugged in. No Kindle Previewer is
  needed for any of it. `[sync] clippings` exports a Kobo's highlights as Markdown, and From Your
  Shelf prints the books you're reading on it. Not yet checked on a real Kobo.
- **The paper in a folder, for an iPad or any reader** (other readers design, phase 1). Add an
  `[[export]]` folder to `digest.toml`, or **Add folder…** on the Daily tab's **Export folders**
  card, and every morning's edition is also put there as an EPUB, plugged in or not, keeping the
  newest `keep`. An iCloud Drive folder reaches an iPad's Files app. With `photos = "color"` the
  stories' photos stay in color for that folder (the Kindle's paper is still grayscale), and
  `books = true` brings the long reads along. Kindle Previewer isn't needed for it: without
  Previewer, `digest run` sends the paper to the export folders only, instead of failing.
- **Bind several files into one book** (#22). `deckle bind a.epub b.docx c.pdf https://… --title
  "Course Packet"` makes one EPUB of them, in that order: each part keeps its own styles and
  pictures, and the contents list every part with its chapters under it. EPUBs, Word documents,
  text files, PDFs and web articles all work; a finished `.kfx` doesn't. Send the result with
  `deckle run`. In the app, drop the files, then **Bind into one book…** in the Send button's
  menu: tick and order the parts, name the book, and it takes their place in the list.
- **Looked-up words to Anki, in the app** (#135). The Kindle tab has a **Looked-up words** card:
  **Export to Anki…** saves every English word you looked up on that Kindle as flashcards (the
  word, a short definition, the sentence and the book), the same CSV as `deckle words anki`.
- **PDFs in the app** (#133). Drop a PDF on the window (or a folder of them, or pick one with
  **Choose files…**) and it's reflowed, built and sent like any book; its row shows the title and
  author it reflows with, and a scan says why it can't be read. The app now carries PDFium, so
  nothing extra needs installing. `deckle inspect` reads PDFs, Word documents and text files too.
- **Word documents and text files in the app** (#134). Drop a `.docx` or `.txt` on the window,
  or pick one with **Choose files…**, and it's built and sent like an EPUB, its row showing the
  title and author it imports with. A folder drop takes Word documents too, but leaves `.txt`
  files alone (in a folder they're usually notes); name a text file directly to send it.
- **PDFs, reflowed** (#18). `deckle run paper.pdf` turns a text PDF into a Kindle book that
  reflows: two-column pages read column by column, running heads and page numbers are dropped,
  words broken at line ends are joined again (compounds like "well-known" keep their hyphen), and
  tables, displayed equations and figures come through as pictures cut from the page. Chapters
  and contents come from the headings. Every PDF run carries a note that the layout was rebuilt.
  Reading PDFs needs PDFium (free, from bblanchon/pdfium-binaries): `tools/fetch-pdfium.sh`
  fetches it for a source build, or set `DECKLE_PDFIUM`. Scans (no text layer) are refused; OCR
  is #19. The desktop app doesn't take PDFs yet.
- **Looked-up words to Anki** (#60). `deckle words anki --to words.csv` writes every English word
  you looked up on the Kindle, once each (its newest lookup), as a CSV Anki imports: word, short
  definition (from a Word Wise database already on this machine, never downloaded), the sentence
  you met it in, the book and the day. It reads `vocab.db` over the same single connection as a
  send, writes nothing to the Kindle, and overwrites the file each time.
- **Morgue and From Your Shelf hardening** (#127, #126). Two builds of one date no longer share
  a temp file, the Morgue's EPUB and sidecar are staged before either is replaced, and
  `morgue.json` is saved only when the first import ran. Shelf read errors name the file, not the
  book's title; a back-dated build no longer prints "-1 days ago"; "From Your Shelf" sits after
  Feeds in the off-sections list; Windows **Open** uses Explorer.
- **From Your Shelf, smaller fixes** (#126). A snapshot's freshness and the "plugged in" line now
  count days the same way (in the paper's time zone). The same book on two Kindles is one line
  even when only one copy has an ASIN (it is matched by title and author). Two Kindles with the
  same name are told apart by the end of their serial, e.g. "Kindle (0001)".
- **The Morgue, smaller fixes** (#127). Editions brought in from the cache keep their weather
  line and lead on the calendar; an "unavailable" note no longer ends up in a story's text. The
  Every edition card reloads when a build finishes or a send is queued, drops a slow earlier
  search, says where the earlier editions stayed after you change the folder, and shows a
  `digest.toml` that won't parse instead of quietly using the default folder.
- **The Morgue** (#109): every edition is kept in a folder you can see, `~/Deckle/Morgue` (change
  it under `[morgue]` or on the Daily tab), for a year, with the stories' text so you can search
  it. **Every edition** on the Daily tab shows a month of front pages, search with the matching
  days lit up, and a day's detail: how far you read, passages highlighted, whether it's still on
  the Kindle. **Send again** puts an old edition back on the Kindle for a week, past the newest
  three. `deckle digest morgue list|search|show|send` does the same from the terminal. The
  editions already in the cache folder are brought in the first time.
- **Two Kindles of one model keep their own send records and options** (#128). The library's
  "on this Kindle" and update checks, and the per-Kindle choices (Cover first / Features first,
  real-ASIN X-Ray), are now keyed by model and USB serial. What was recorded before still applies,
  and a Kindle's first sighting inherits the model's old choices.

## 0.4.0 — a real front page, topic sections, From Your Shelf

- A site's default author picture (the same grey avatar in several stories, or any small square
  image) is no longer printed inside stories.
- **Two Kindles of one model no longer share a snapshot.** A USB-storage Kindle is now told apart
  by its USB serial number (macOS, Windows and Linux), so a second Paperwhite keeps its own shelf
  snapshot and per-Kindle settings. Settings written before keep working. `[sync.devices."<id>"]
  name = "..."` names a Kindle on the From Your Shelf page, which no longer prints the firmware
  line as the Kindle's name.
- **A real front page, and topic sections**: the Daily opens on a front page (the lead, a
  two-column table of headlines, "Inside today"), each section starts with "In this section" and
  each story links back to its section and the front page. Tick Google News topics (World,
  Sports, Science and more) in the Daily tab, or give a `[[feeds]]` entry `topic = "SPORTS"`,
  several `urls` and `full_text = "lead"` (top story whole, the rest briefs). A story already
  printed in an earlier news section is dropped from later ones. Tomorrow's paper sketch shows it
  all.
- **From Your Shelf**: a page in the Daily drawn from your own Kindle. **On your nightstand**
  lists the books you're in the middle of, how far in and how long since you opened them, with a
  nudge back into the newest one; it works on every Kindle, the Scribe included. A past highlight
  (with your note) and **words you looked up this week** appear on Kindles that share them. It's
  as of the Kindle's last plug-in, stays on this Mac, and **Forget what my Kindles shared** wipes
  it. In the starter config; add `"shelf"` to `sections` for an existing paper. `deckle digest
  shelf` prints it. Emailed papers include the page, so it passes through Amazon.
- **Local news for more places** (#102): add a relative's town or a vacation spot under **The
  paper → Other places** (or `[[local.places]]` in `digest.toml`), and each gets its own local
  news section after yours. Weather stays on your place.
- **Tomorrow's paper, so far**: the Daily tab now opens on the next edition. A press bar with
  the countdown and **Stop the presses** (skip one morning; `deckle digest stop`), a live sketch
  of the front page that fills in as you save articles and your feeds post (with a line saying
  why the lead leads), a **page plan** you drag to reorder with story budgets and "about N Kindle
  pages", and **This week**'s reads. `deckle digest next` prints the same. The cover's lead now
  follows one rule everywhere: local news first, else the first section in your plan with a
  story, so a saved article can lead the paper.
- A **puzzle page** in the Daily: a 5×5 mini crossword whose theme answers are yesterday's
  headlines with the word blanked, a word ladder, and yesterday's answers. Answer a clue as a
  Kindle note and the next paper says "You solved N of M" (Kindles that keep `My Clippings.txt`).
  Each day's puzzle is kept, so rebuilds print the same one. In the starter config; add
  `"puzzle"` to `sections` (or use the Daily tab) for an existing paper. `deckle digest puzzle`
  prints it; `deckle digest push --to <folder>` pushes to a folder standing in for a Kindle.
- The Daily's weather section is now a **Weather & Almanac** page:
  - a five-day strip with pictures and short words;
  - sunrise, sunset and daylight, computed on your Mac;
  - the usual first frost for your place;
  - the moon with its next full moon and name (the Hunter's Moon);
  - equinoxes, solstices, clock changes, and the meteor shower of the night.
- **Your Day** puts today's events from your `.ics` calendars or private calendar addresses on
  the page, with a line when rain is likely during one (Daily tab → **Your Day**, or `[day]` in
  `digest.toml`). If the forecast is down, the rest of the page still prints.
- No more Linux builds (`.deb`, `.AppImage`). Kindle Previewer doesn't run on Linux, so the
  main thing Deckle does, converting a book, never worked there. Existing Linux installs keep
  working but get no further updates. Linux is no longer tested in CI and is unsupported.
- Highlights and notes out as Markdown: one file per book in a folder you choose, sideloaded
  books included. From the Kindle tab (**Write**), with `deckle highlights export`, or on every
  plug-in with the morning schedule (`[sync] clippings = true`, or **Settings → Kindles**). Later
  exports only append what's new, so edits you make to the files stay (#60). Works on Kindles
  that keep `My Clippings.txt`; the Kindle Scribe (2024) keeps its highlights where they can't be
  read over USB (#99).
- How far you read the paper: each time the Kindle connects, Deckle reads its reading position
  for every edition and shows, on the Daily tab and with `deckle digest readership`, how often you
  got to each section, with one-click suggestions (drop a section you rarely reach, move a feed
  up). Local only, on by default (`[sync] readership`).

## 0.3.1 — full-window settings

- Settings open full-window with a sidebar (General, Books, X-Ray, Word Wise, Kindles, About)
  instead of a crowded slide-over; each option is one short row with a switch.
- Tidier book rows: one line of plain-word chips ("Keeps cover", "X-Ray + Word Wise",
  "Sent · 496 pages"); the counts, mode and paths moved to **Details** in the ⋯ menu.
- A visible **Add article** button. Pasting a web address on the Books tab (⌘V / Ctrl+V) now
  works on the Mac, where it silently did nothing before.
- Real icons in place of text symbols.

## 0.3.0 — in-app updates

- In-app updates: Deckle checks GitHub for a newer version when it starts. The footer says when
  one is out, and **Settings → About → Update** downloads, verifies and installs it; nothing
  installs or restarts without a click. Install this version by hand once; later ones update
  themselves.
- Windows ships only the per-user `-setup.exe`; the `.msi` is gone (uninstall a 0.2.x `.msi`
  before installing).
- Releases are normal releases, no longer marked pre-release.

## 0.2.1 — library, more inputs, the Deckle Daily (pre-alpha)

0.2.0 was built but never published; everything listed under it ships in this release.

- Windows installers are code-signed by Casa Vargas LLC with Azure Artifact Signing (the same
  account and profile as Beltr and DebridDownloader), checked after every release build.
- More inputs: Word documents (`.docx`: headings become the contents, footnotes pop-up notes),
  plain text (`.txt`), and web articles (an address, a `.webloc`/`.url` link or a saved `.html`
  page) become their own books. A finished `.kfx` is sent as is.
- Library: a plain folder, one `Author/Title/` per book with a `deckle.json` sidecar.
  `deckle library init|add|list|scan|series|reprocess`; `run` adds what it sends. Series are
  grouped, in reading order, with gaps shown.
- Kindle tab (and `deckle kindle books|remove`): what's on the Kindle, matched to the library,
  with free space. It says which books Deckle could now build better; **Update all** re-sends
  them. Sending a book again replaces Deckle's older copy.
- Opt-in cleanups: fill missing metadata from Open Library, tidy typography, turn footnotes into
  Kindle pop-up notes.
- Compatibility warnings: Deckle reads the Kindle's firmware (also over MTP) and warns on known
  issues.
- The Deckle Daily (preview): a morning paper built locally from weather, local news and your
  feeds, with full article text and photos, a front-page cover, Your Reading (`deckle save`, an
  Inbox folder, a bookmarklet), a schedule, delivery whenever a Kindle connects, and optional
  Send-to-Kindle email through your own SMTP account (password in the OS keychain). The Daily
  tab in the app sets it all up.
- TLS is verified against the OS certificate store.

## 0.2.0 — real Kindles: Scribe 2024 over MTP, Paperwhite (pre-alpha)

Verified on a Kindle Scribe 2024 (MTP): cover, X-Ray and Word Wise. Also delivered to a
mass-storage Kindle on firmware 5.19.2.

- X-Ray LLM descriptions work with local models (Ollama): candidates go out in batches of 25,
  self-hosted endpoints are asked not to "think", the prompt names the author and no longer
  sends Deckle's person/term guess, and a failed batch only affects its own names.
- X-Ray: contractions ("I'd", "I’ve", "We’re") are no longer people or terms, and a sentence
  opener is no longer glued to the name after it ("Since Dad" is "Dad").
- MTP: Word Wise no longer breaks delivery. Reading the Kindle's dictionary and sending the book
  now share one MTP connection; closing the first one reset the Kindle, which dropped it to the
  home screen and off the bus ("device is no longer connected"). Reopening also falls back to the
  serial number when the bus address is stale.
- MTP: no USB reset on close. On a Scribe 2024 the reset dropped it off the bus until replugged.
- MTP: Word Wise is skipped with a warning when the Kindle hides `system/` over MTP (Scribe 2024),
  where its dictionaries live; the book and X-Ray still ship. Delivery errors name the file.
- Word Wise on MTP Kindles reads a copy of the Kindle's dictionary staged at
  `documents/deckle/kll.en.en.klld`.
- Manual Amazon ASIN per book (app: ⋯ → Set Amazon ASIN…; CLI: `run --asin`). With EBOK the
  Kindle fetches the store cover, so MTP Kindles get covers with X-Ray and Word Wise.
- Word Wise hints show on the Kindle: English books that get Word Wise are tagged `en` (not
  `en-US`), without which every hint was a blank gap; hints never point at Amazon's
  definitionless placeholder senses.

## 0.1.0 — first release (pre-alpha)

- EPUB → KFX with Enhanced Typesetting through Kindle Previewer 4, repackaged by a Rust port of
  kfxlib (byte-exact against its output); approximate page numbers.
- Cleans EPUBs for Previewer: JPEG cover marked `cover-image`, large images downscaled, scripts
  and remote resources removed, a TOC when the book has none; font-obfuscated (DRM-free) EPUBs
  are accepted, DRM is refused.
- The cover rule: EBOK plus a Deckle-written thumbnail on mass-storage Kindles (restored after
  Amazon's "no image" overwrite), PDOC on MTP-only Kindles and folder exports; per-book and
  per-Kindle overrides; optional Amazon edition matching through Open Library.
- Delivery to mass-storage Kindles and, through Deckle's own PTP/MTP client, to MTP-only
  Kindles (Scribe 2024, Colorsoft, Paperwhite 2024); export to a folder.
- X-Ray sidecars: heuristic people and terms, optional LLM descriptions (Anthropic or any
  OpenAI-compatible endpoint), optional Wikipedia summaries.
- Word Wise sidecars from Deckle's Wiktionary-derived dictionary (downloaded once, 12 MB),
  pointing at the Kindle's own dictionary when present.
- Desktop app for macOS 14+ and Windows 11 (Tauri); `deckle` command line for everything.
- macOS builds are signed with a Developer ID and notarized; Windows builds are unsigned in v1.
- Known gaps: not yet verified on real Kindles (see `docs/devices.md`).
