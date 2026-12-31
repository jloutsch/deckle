# Books, in full

The README has the overview. This page lists everything Deckle turns into a book, and the book
styles.

## Book tools

Open **Books → Book tools** on desktop or the web. Preview an edition, then
**Save EPUB**. **Add to Books** queues the new file for your reader. Originals
stay untouched. Previews are temporary, up to six at a time for 30 minutes.
Rebuild an expired preview before saving.

### The Rabbit Hole

Start with an English Wikipedia article title such as *Titanic*. Choose one to
three levels and a 5, 15, 30 or 60 minute reading budget. **Build preview**
contacts English Wikipedia and Wikimedia Commons. Deckle follows up to nine
articles in total, removes duplicate paragraphs and selects whole paragraphs
at roughly 220 words a minute. Expand **Read opening** to sample each chapter.

The offline EPUB includes a reading map, links between chapters, a glossary,
source credits, and dated excerpts when at least two different years turn up.
Dates come from the text and can refer to later commentary. Illustrations
depend on available public-domain Commons photographs. The text is excerpted
from Wikipedia contributors under CC BY-SA 4.0. Source links lead to the
article histories. Try a more specific title if the starting page is ambiguous.

### The Book Surgeon

Pick a text PDF or reflowable EPUB. **Review repairs** compares examples of
broken lines, split dialogue, missing navigation and repeated running heads.
For PDFs the first comparison shows extracted lines against reflowed prose.
The estimate out of 100 deducts points for these detected problems and likely
OCR errors. It cannot judge the accuracy of the original text. Suspicious
spellings are flagged and left intact.

Save a separate text edition when the samples look right. The Surgeon assumes
English prose. It can misread poetry, numbers or intentional repetition. It
omits artwork, original styles and note links. Image-only pages need OCR
before import.

### The Omnibus Builder

Start with queued EPUBs or **Add EPUBs**. Name the collection, choose serif
or sans serif, then use the arrows to arrange 2–20 reflowable volumes (up to
256 MiB total). Each gets a title page and its original cover when available.
The contents include the books and their first two navigation levels.

**Where we left off** quotes the preceding volume's ending. Expand it only
after reading that volume. The character index links likely names to their
volumes. Name matching runs locally and may split aliases or miss characters.
For a simple collection that keeps each book's typography, use **Bind into
one book**.

## The Director’s Cut

In **Books**, select an EPUB and choose **Edit details → Director’s Cut**.
The same tab is available from the book’s details in **To send**.

1. Choose oxblood or forest cloth and one of three engraved landscapes.
   The binding and title page share the same picture and imprint.
2. Set the chapter illustrations and drop caps independently. Edit or clear
   the optional note. Bram Stoker’s *Dracula* starts with a short introduction.
   **Remember design** keeps the settings on this device without the note.
3. Compare the binding, title page and first matching opening. The preview
   quotes the source in a sandbox without running book scripts or loading
   its styles. The saved book keeps the original markup and styles, so
   spacing and pagination can vary by reader.
4. Choose **Save new EPUB**. Pick an unused filename on desktop. The web
   app downloads a copy from Deckle/Exports. The source is never replaced.

The design includes patterned endpapers, three recurring AI-generated
plates, Old Standard and Pirata One, and a colophon with font licenses.
Everything runs locally. The original cover stays in the package.
The Gutenberg cover wrapper moves to the back of the book.

Use unsigned, unencrypted reflowable EPUBs. The exporter looks for numbered
or chapter headings followed by prose in the same section. It reports the
number it found and stops if none match. Fixed layouts, encrypted resources
(including obfuscated fonts), and previously restyled copies are unsupported.
Reader overrides can hide publisher fonts, colors and drop caps.

![Gutenberg Dracula compared with the Victorian Gothic binding](screenshots/directors-cut/covers.png)

## What a book gets

- **Enhanced Typesetting (KFX).** Kindle Previewer makes a KPF; Deckle packs it into the monolithic
  KFX a Kindle reads, with approximate page numbers. Without Previewer, Deckle's
  [built-in converter (beta)](#the-built-in-converter-beta) makes the KFX, finished the same way.
- **Covers that stick.** On Kindles where it can, Deckle writes its own cover thumbnail and puts it
  back on every send.
- **X-Ray.** The people and terms in the book. Optionally a model (Ollama on this computer,
  Anthropic, or any OpenAI-compatible endpoint) writes spoiler-free descriptions, and
  Wikipedia adds summaries. A Kobo or PocketBook gets the same people and terms as a Who's who
  page at the back, with each name's first mention in a chapter linked to it.
- **Word Wise.** Hints from a Wiktionary-derived English lexicon, pointed at the Kindle's own
  dictionary when it has one.
- **Recaps, without spoilers.** Off by default. With the model you set up for X-Ray, a short
  labeled recap at the end of each chapter, written from that chapter alone; a Summary page at
  the back; and for a later book in a series, a Previously page before chapter one, made only
  from the earlier books' recaps. On every reader, and a book is never summarised twice.
- **Book styles.** Novel, Academic or Manual, per book: the paragraph style, pop-up notes, pages
  and X-Ray set the way that kind of book reads.
- **Cleanups.** Typography fixes, footnotes as pop-up notes, language tags repaired, images missing
  alt text reported, and missing details filled from Open Library if you turn that on.

## What you can send

- **EPUB.** The usual case: cleaned up, enriched and sent.
- **Word, OpenDocument, RTF, FictionBook and plain text** (`.docx`, `.odt`, `.ott`, `.fodt`,
  `.rtf`, `.fb2`, `.fb2.zip`, `.txt`): headings become the contents, and tables, pictures and
  footnotes come through.
- **DRM-free Kindle files** (`.mobi`, `.azw`, `.azw3`, `.prc`) rebuilt as real KFX with page
  numbers, X-Ray and Word Wise. DRM-protected files are refused, never decrypted.
- A file nested more than 257 levels deep (tags in tags, groups in groups) is refused with a
  message saying so. Real books stay under 30.
- **PDFs, reflowed.** Columns read in order, even a journal's narrow gutter, running heads and
  page numbers dropped, broken words joined, citations kept in their sentence; tables, equations
  and figures kept as pictures. A paper's first page reads title, dates, authors, abstract.
  Never as good as a real ebook, and the run says so. A scan, with no text to reflow, goes as
  its page pictures, the way a comic does (no OCR).
- **Markdown and notes folders.** A file or a flat folder of notes becomes one book: headings,
  tables, local images and links between notes, a chapter per file. See [markdown.md](markdown.md).
- **Comics, manga and picture books** (`.cbz`, `.cbr`, a folder of page images, a fixed-layout
  EPUB or a fixed-layout AZW3) keep their pages as they are: on a Kindle as an AZW3, since Kindle
  Previewer makes no KFX for fixed layout. For a Kindle, a CBZ, CBR, page folder or fixed-layout
  EPUB needs Kindle Previewer (Mac and Windows); a fixed-layout AZW3 doesn't. Without it, each
  such book fails on its own with that reason and the other books in the send still go. A CBR needs the system's `bsdtar` (built into macOS
  and Windows as `tar`; `libarchive-tools` on Linux). Pages are fitted to the screen of the Kindle
  or Kobo that's plugged in (nineteen Kindles and thirty Kobos known by model), spreads are split
  at import, and `ComicInfo.xml` gives the title and series. Manga marked right to left reads right
  to left; a **Reads right to left** checkbox on the book's row (or `deckle run --direction rtl`)
  sets it for a comic that doesn't say. A Kobo or PocketBook gets a fixed-layout EPUB; a reMarkable
  (`--to remarkable`) an image-only PDF fitted to its screen, since its EPUB reader reflows. No
  X-Ray, Word Wise or page numbers.
- **Puzzle books to write on.** The **Puzzles** tab (and `deckle puzzles`) makes a book of
  crosswords (5×5 to 15×15), word searches, sudoku, word ladders, cryptograms, nonograms (your
  own photo as the first) or mazes, as a PDF that takes pen ink on a Kindle Scribe, sized for a
  Scribe, a reMarkable, an iPad or A5 paper. A crossword or word search is **themed on what you
  follow**: the headline words of your interest sections or the whole week's paper, clued from
  the headlines; the words you looked up on the Kindle; your cookbook; your own list; or a
  subject the AI writes about. A theme you can't use yet says why. With the AI on, the clues can
  be rewritten as trivia, cryptic, or for a kid. The first page is previewed before you make it,
  each step of the making is shown as it goes, and **Your books** lists every book you've made,
  so **Make again** gives the same one. For an iPad, **Send to** its export folder (or
  `--as bundle`) writes the same book as data its reader solves, Sunday's book can ride along
  with Sunday's paper, and what was solved there comes back to the tab. See
  [puzzle-books.md](puzzle-books.md).
- **A PDF as it is.** `deckle send` copies a PDF, TXT, AZW3 or MOBI to a Kindle or a folder
  untouched, which is how a document that takes ink gets onto a Scribe.
- **Web articles.** A URL, a `.webloc`/`.url` link or a saved `.html` page.
- **Several files, one book.** Bind any of the above in your order, each with its own entry in the
  contents: a course packet, a week of long reads, a report in pieces.
- A finished `.kfx` is sent as it is.

## The built-in converter (beta)

Deckle can make a Kindle book from a reflowable EPUB itself, with no Kindle Previewer: its
built-in converter is a Rust port of jloutsch's kfxgen. It runs on Mac, Windows and Linux, in
the container too, and goes nowhere online. The KFX it makes is finished like one from
Previewer: cover, page numbers, X-Ray and Word Wise. It is a beta: its books passed one round of
checks on a real Kindle (cover, contents, footnotes, page numbers, math as text, two languages,
book details and X-Ray; see [devices.md](devices.md#the-built-in-converter-beta)), but few
books have been through it so far.

**Settings → Sending → What makes the Kindle book** (or `--converter`, see
[cli.md](cli.md#kindle-conversion)) chooses:

- **Built-in converter, then Kindle Previewer for books it can't do** (the default): the
  built-in converter first, and Previewer, when installed, for any book it refuses.
- **Kindle Previewer when installed**: Previewer when it's installed, the built-in converter when
  it isn't.
- **Built-in converter (beta)**: always the built-in converter, even with Previewer installed.

A new install starts on the default, and a setting you saved is kept. Earlier releases had no
such setting and always used Previewer when it was installed, so a settings file from one reads
as **Kindle Previewer when installed**: your books are made as before. If Previewer is installed,
the first start after the update asks once whether to switch to the built-in converter; either
answer can be changed here later.

Comics and fixed-layout EPUBs always go to Previewer.

**What it writes as text.** When Previewer isn't installed, under the default or **Kindle
Previewer when installed**, math (MathML) is written as its `alttext`, or as its text when it
has none (leaving out a TeX or other annotation, so a formula is written once; a fraction reads
`1/2`, a power `c^2`, an index `x_1`, a root `√(x)`, with brackets around a longer part, as in
`(a+b)/2`), and a picture
with a `data:` address as its alt text (nothing, when it has none). The book's notes say how
many places, for example "math written as its text in 3 places: the built-in converter can't
draw math yet". Deckle first tries the book without this and converts it again only when it was
refused for math or a `data:` picture. With Previewer installed, under the default, those books
go to Previewer; with the built-in converter chosen on its own they are refused (below).

**What it refuses.** These books are refused with a message naming what it can't do yet:

- math (MathML) and pictures embedded in the page as `data:` addresses, when the built-in
  converter is chosen on its own, or when Previewer is installed (under the default Previewer
  then makes the book);
- `data:` pictures in an SVG or a CSS background, always;
- SVG pictures: an SVG file in the book, or a picture drawn with SVG shapes;
- WOFF2 fonts;
- pictures in table cells and list items (jloutsch/deckle#100), and CSS `clear` on a picture
  in vertical text;
- some table styles and structures (jloutsch/deckle#107), and tables holding an `<epub:switch>`;
- list numbers too large to write (2^63 or more);
- a book past one of the EPUB to KFX [size limits](#size-limits), or one that takes longer
  than 300 seconds to convert (up to twice that when it converts the book again with math or
  `data:` pictures as text). A book at any one limit is converted in under 1 GiB of working
  memory, or refused before it gets there.

`crates/deckle-kfxgen/DIVERGENCES.md` lists every case, with the smallest input that meets it.
Deckle's own books convert: the paper's weather strip, five pictures in table cells, is written
a line a day for the built-in converter ([daily.md](daily.md#the-weather-page)).

**What you see.** Under **Kindle Previewer when installed** with no Previewer, a book the
built-in converter made says so on its row and in the command line's report: "convert: made by
the built-in converter (beta); Kindle Previewer is not installed". Under any choice with no
Previewer, a refused book fails with the reason. When the reason is content it can't do yet and
Previewer isn't installed, the message adds "Kindle Previewer can convert this book if you
install it." (not when the built-in converter is chosen, and in the app only on a Mac or PC).
Under the default with Previewer installed, Previewer makes the book instead, and the run's
notes say why, for example "convert: the built-in converter can't do math yet; trying Kindle
Previewer".

## Size limits

A file past one of these limits is refused, with an error that names the limit, before it
takes more memory than the limit allows. Real books are far inside them. EPUB to KFX also stops
a book that takes longer than its time limit: a book built to come near the other limits can
take a minute or more. In EPUB to KFX a book at any one limit peaks under 1 GB of the
converter's working memory (its live heap); the app's own use, which the system reports, can be
about twice that (up to 2.1 GB measured). A book built to sit at every limit at once can reach
about 2.6 GB of working memory (about 3.8 GB of the app's).

| What | Limit |
|---|---|
| EPUB, KPF, CBZ: one file inside the archive, unpacked | 256 MB |
| EPUB, KPF: the whole archive, unpacked | 1 GB |
| Text produced by a file's own entities, however they are declared | 16 MiB |
| Entities a file's DOCTYPE declares (at the limit, the slowest file to read takes 6 to 14 seconds) | 1,024 |
| Attributes in one tag of an XML file (an EPUB's files, Word, OpenDocument, FictionBook, a feed and the like) | 10,000 |
| EPUB to KFX: one document or XML file in the book (a chapter, the contents, the OPF, an XML item), before it is read | 16 MiB |
| EPUB to KFX: all the documents and XML files a book reads, together, as their text comes to once read (at the limit: about 900 MB and 4 seconds) | 64 MiB per book |
| EPUB to KFX: attributes in one tag | 256 |
| EPUB to KFX: elements and runs of text in one book file (read as HTML, attributes count too) | 500,000 |
| EPUB to KFX: elements and attributes in all of a book's files together (every file is held until the book is styled; at the limit about 970 MB of working memory, up to 2.1 GB of the app's) | 2 million per book |
| EPUB to KFX: text and styles copied or read while converting one book file (a table of about 125,000 one-word cells or 166,000 cells of any size, a paragraph of about a million characters inside 32 nested boxes, many note links in a file with a very long name), and in all of a book's files together | 32,000,000 bytes per file, 128,000,000 per book |
| EPUB to KFX: styled parts and notes in all of a book's paragraphs together: a word in italics or a link counts once, a picture among words twice, a note marker (whose note becomes a pop-up) three times, and each place the links lead to once more (at the limit, all in one paragraph, the worst case: about 960 MB and 3 seconds) | 170,000 per book |
| EPUB to KFX: different styles of text and paragraphs in a book (each different mix of font, size, colour, margins and the like counts once, and so does each different size or placing of a picture; at the limit: about 920 MB and 11 seconds) | 10,000 per book |
| EPUB to KFX: paragraphs and other blocks in all of a book's files, each cell of a table laid out as a Kindle table counting as one (at the limit: about 870 MB and 10 seconds) | 150,000 per book |
| EPUB to KFX: a picture (a JPEG needs more memory to decode: about 48.8 megapixels, 59.7 if grey; a 16-bit colour PNG about 48.8, 59.7 with no alpha), and all of a book's pictures together | 100 megapixels each, 10 gigapixels per book |
| EPUB to KFX: the pictures a book keeps, together, as they go into the KFX (after any resizing) | 256 MiB per book |
| EPUB to KFX: an embedded font (a larger one is left out of the book) and all of a book's fonts together | 50 MiB each, 256 MiB per book |
| EPUB to KFX: titles and links copied again: by a rebuilt contents page beside its headings, for contents entries on one spot, for pages that keep a contents listing, for a chapter cut where the writing mode changes | 16 MiB each |
| EPUB to KFX: contents entries, and boxes (bordered or filled blocks), nested inside one another | 32 levels |
| EPUB to KFX: a numbered list's numbers | below 2^63 (9,223,372,036,854,775,808) |
| EPUB to KFX: warnings kept for one book (past this, the last line says how many more), and the characters of a title, file name or link copied into a warning (a longer one is cut, ending "…") | 1,000 per book, 200 characters |
| EPUB to KFX: time for one book (a second conversion with math or `data:` pictures written as text has its own) | 300 seconds |
| CSS rules in one book file (a rule for each selector of a list), and classes Calibre's flattening gives one book file | 50,000 |
| CSS declarations in one book file (a shorthand counts once for each declaration it stands for; each 64 bytes of a declaration, selector or stylesheet counts once more) | 150,000 |
| Matching one book file's CSS selectors to its elements: an element checked against part of a selector counts once (about 2 seconds of work) | 100 million |
| The same, over all of a book's files together (about 20 seconds of work; the nine Gutenberg test books take at most 21,828, 200 chapters of an ordinary novel 310,000) | 1 billion per book |
| CSS declarations given to one book file's elements, before and after Calibre's flattening together: counted once for each distinct set of styles, not for each element (each 64 bytes of a declaration or a `style` attribute counts once more); about 12,000 to 25,000 elements each styled its own way | 500,000 per file (up to about 120 MB for that file at the limit) |
| The same CSS declarations, over all of a book's files together, with the CSS rules each file keeps (they are held until the last file is styled) | 3 million per book (about 400 to 700 MB at the limit) |
| CBZ, CBR: the whole archive, unpacked | 4 GB |
| CBZ, CBR: one page | 256 MB |
| DOCX: the whole document, unpacked, pictures included | 50 MB |
| ODT, FB2, RTF, TXT, MOBI, Markdown: the file (ODT unpacked) | 50 MB |
| ODT, FB2, RTF: one embedded picture | 10 MB |
| PDF: the file | 200 MB |
| TXT: chapters (past this, the rest stays in the last one) | 10,000 |
| MOBI, AZW3: one embedded font, unpacked | 32 MB |
| MOBI, AZW3: all embedded fonts, unpacked | 256 MB |
| MOBI, AZW3: the text, unpacked | 256 MB |
| PDF: page width (wider pages are laid out as 14,400 pt) | 14,400 pt |
| PDF: a page rendered as a picture (a larger one renders smaller) | 100 megapixels |
| A picture in a book, a cover or a web photo (not comic pages) | 100 megapixels |
| KFX, KPF: symbols in the symbol table | 1,000,000 |
| KFX, KPF: values decoded from the file (paragraphs, styles, positions…), and a value for each 64 bytes of a name repeated in it | 5,000,000 (about 1.6 GB of decoded tree at the limit) |
| KPF: values copied in where the book's text names a shared structure, counted the same way | 5,000,000 more |
| KFX, KPF: values nested inside one another, shared structures copied in included | 128 levels (the one Kindle Previewer KPF tested nests 13 to 16) |
| KFX, KPF: positions and page ranges, all together | one a character of the book's text, one an element |

Comic pages have no pixel limit of their own: one page decodes to at most 512 MiB, and fitting
it to a screen can briefly take about twice that. The numbers are in one place,
`crates/deckle-limits`.

## The library

**The library is a plain folder** (`Author/Title/` plus a `deckle.json`), no database. Deckle shows
it beside the queue with covers from calibre and the folders you name, groups series with the gaps
called out, searches across your library, your Kindles and past sends, and tells you which books
on a Kindle it could now build better.

## Book styles

Choose **Book options → Book style** in the app, or `deckle run book.epub --preset academic`
(`novel` and `manual` too). Academic uses spaced serif paragraphs and pop-up notes; Novel uses
indented serif paragraphs and X-Ray when eligible; Manual uses spaced sans-serif paragraphs and
keeps existing note handling. All use automatic pages and default Word Wise off. The app remembers
the choice for that source path and previews it in Before you send.

CLI flags override preset defaults:

```sh
deckle run novel.epub --preset novel --popup-notes=false --pages off --xray off
```

Styles use generic fonts and relative spacing; Kindle reader settings can affect their
appearance. Fixed-layout books skip styling with a warning. Presets apply to Kindle/KFX
conversion; the direct Kobo/PocketBook route doesn't support them yet. The full defaults are in
the [preset design](superpowers/specs/2026-10-24-book-style-presets-design.md).
