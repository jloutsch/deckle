# Where the port differs from kfxgen

Deliberate differences between `deckle-kfxgen` and kfxgen `8402740`, each with why. Line
citations are at `4b81651`, an earlier pin, unless a section names another commit.

## Unicode version of Python's character classes

kfxgen reads characters through Python: `str.isspace`, `isalpha`, `isalnum`, `isdigit`,
`lower`, `unicodedata.east_asian_width`, `bidirectional` and `decimal` (what `\d`, `int()` and
`float()` read as a digit), for instance when it checks that a chapter's text
opens with its title as whole words (`_opens_with_title`). Their answers follow the Unicode
version of the Python running kfxgen.

The port answers as Unicode 16.0, the version of calibre's Python (3.14), where kfxgen runs for
users: `src/generate/py.rs` holds tables made from it, and the `regex` crate's general
categories are also 16.0. kfxgen run under another Python can class a character added to
Unicode since then differently. The shim fixtures were made with Python 3.13 (Unicode 15.1);
none of their text holds such a character.

## Superscript and subscript size overrides

kfxgen reads `KFXGEN_SUPERSCRIPT_FONT_SIZE` and `KFXGEN_SUBSCRIPT_FONT_SIZE` from the
environment for the size of a raised or lowered run (`superscript_metrics`,
`subscript_metrics`, `native_generator.py:785`, :807). The port always writes kfxgen's default,
0.75 (:691, :695), so its output depends only on the model. With either variable set, kfxgen's
book differs from the port's in those runs' `$16`.

## The page width percentages are measured against

kfxgen 0bc705d measures a percentage against Kindle Previewer's page: 384pt in a horizontal
book, 480pt in a vertical one (`page_scale.py`, #754). The width is a context variable, not an
argument: `convert` sets it around `generate_full_book`, 480pt when the book's writing mode is
vertical-rl (`converter.py:9567`), and `generate_full_book` called on its own measures against
384pt. The port sets it from the `writing_mode` argument the same way (`page_scale.rs`), so a
model `convert` made comes out the same. A vertical-rl model generated outside `page_width`,
as kfxgen's own unit tests do, is measured against 480pt by the port and 384pt by kfxgen.
Deckle's fixture tools replay every model inside `page_width`, as `convert` would.

## Block lengths deckle-kfx's decimal can't hold

A paragraph's indent and side margins, and a run's own margins (#781, `run-margin-left` and
`run-margin-right`), come from the model as text, `(magnitude, unit)`, and
kfxgen writes the magnitude as `IonDecimal(magnitude)` (`build_fragment_157`,
`native_generator.py:3640`), any length of coefficient and exponent. deckle-kfx's Ion decimal
holds an i128 coefficient (38 digits) and an i32 exponent. A magnitude past those, such as 40
digits or `1.5e-2147483648`, is a `GenerateError::Model` naming the length, where kfxgen writes
a book. A CSS length reaches them: `<p>a <span style="margin-left:
123456789012345678901234567890123456789012em">b</span> c</p>` (42 digits) fails the book with
that error where kfxgen writes it, and so does a span's margin or a paragraph's `text-indent`
of any whole number from 170141183460469231731687303715884105728 (an i128's largest plus one,
39 digits) up to the largest a float holds, about 1.8e308 (measured). Past that, kfxgen reads
no length since b6d1fa5, and the port neither. "inf" and "NaN" are model errors too, but there
kfxgen raises as well (`abs()` of a str when it serializes them): a run's margin is "inf" when
two nested spans' margins of 308 digits are summed.

## A box's width and float of another type

The converter writes a box's `width` and `width_px` as numbers or None and its `float` as
"left", "right" or None (`converter.py:6782`). kfxgen reads whatever the model holds: a truthy
`float` that isn't "left" is written as right (`build_box_style_157`,
`native_generator.py:3897`), and `width_px` is only divided by when a picture in the box has a
length for a width (`_size_in_box`, :236). The port reads `width` and `width_px` as numbers and
`float` as a string, and anything else is a `GenerateError::Model` naming the key, where kfxgen
can write a book.

## Runs past ±2^61 characters

A run comes from the model as `(start, length, flags)`, and kfxgen's ints have no bound. The
port holds them in an i64, subtracts text lengths from a run's ends (`_title_spans`,
`_trim_text`) and takes one end from another (`_direction_layers`). A run whose start or end
(`start + length`) is past ±2^61 is a `GenerateError::Model` naming the spans, where kfxgen
writes a book. A run's offsets count characters of the paragraph, so no converted book has one.

## Table cell runs that start outside the text

A run in a table cell, or in a paragraph of one, that starts before the text or after its end
is a `GenerateError::Model` naming the spans, where kfxgen writes a book. kfxgen cuts a
paragraph's runs to its text but not a cell's, and the positions map walks from the run's
start. No converted book has such a run: a run's offsets count characters of the cell.

## Units and font locations that name the book's own symbols

A length's unit and a font face's `location` come from the model as strings, and kfxgen writes
each as a symbol whatever it is. A unit that is not `$` and a number (KFX's own symbols, as the
converter writes them), a face's `location` that is not `resource/font` and a number (as
kfxgen's font table names them), and two faces of one location are each a
`GenerateError::Model`. Any other name can be one the book already has: a font located at `c0`
takes the first chapter's id, and one at a picture's is dropped with that picture.

## Run sizes and monospace families of another type

The converter writes a run's size flag as `("size", px)`, px an int or float (`css_font_size`,
`inline_style.py:513`), and its monospace flag as `("mono", families)`, a tuple of strings
(`make_mono_flag`, :496). The port reads exactly those; anything else is a
`GenerateError::Model` naming the runs. kfxgen raises on most of the rest (a string size, when
it sorts it among the paragraphs' sizes), but writes a book for some: a bool size, which Python
counts as 0 or 1, and families that aren't strings, which match no face.

## A font face of another type

`faces_from_rules` (`font_table.py`) makes each face's `css_family` a string, `weight` an int,
`italic` a bool and `data` bytes, and the converter passes the `FontTable` on unchanged. The
port reads exactly those; anything else, or an empty `emitted_family` or `location`, is a
`GenerateError::Model` naming `args.font_table`. kfxgen raises on a string weight
(`build_fragment_262`, `native_generator.py:2853`), string data (`IonBLOB`) and an empty name
(kfxlib refuses a symbol of zero length). It writes a book for an `italic` of 1, which Python
compares equal to True, and for a `css_family` that isn't a string, which no family list
names, so `FontTable.match` never picks it.

## Landmarks and page lists of another shape

The converter writes `landmarks` as `(kind, label, link key)` tuples of strings, the kind
"toc" or "start" (`_book_landmarks`, `converter.py:8905`), and `page_list` as `(label, link
key)` tuples of strings (`_book_page_list`, :8961). The port reads each as a list or tuple of
that many strings; anything else is a `GenerateError::Model` naming the argument. So is a
landmark of another kind that lands, where kfxgen raises `KeyError` (`build_fragment_389_toc`,
`native_generator.py:3198`). kfxgen raises on a key that isn't a string (`"#" not in key`) and
on an entry it can't unpack, but writes a book for a label of another type, which it writes as
that Ion type, and for an entry whose kind or label isn't a string but whose key lands nowhere.

## Directions and languages of another shape

The converter writes a `bidi` dict of `lang`, `unicode_bidi` and `direction` strings and a
`set_here` tuple of those names (`_bidi`, `converter.py:690`). It writes an inline element's
direction flag as `("bidi", (serial, depth, ((key, value), ...)))`, its keys sorted, of five
keys at most (`make_bidi_flag`, `inline_style.py:489`; `_inline_layer`, `converter.py:2264`,
kfxgen cbdec7b): `lang`, `unicode_bidi` and `direction` strings, and since cbdec7b (#859)
`border` as `((side, (style, pt, colour or None)), ...)` and `padding` as `((side, ems or ("%",
n)), ...)`, the sides sorted. The port reads exactly those; anything else is a
`GenerateError::Model` naming the dict or the runs. So is a direction or unicode-bidi that
`_BIDI_SYMBOLS` (`native_generator.py:72`) doesn't have, even where kfxgen would not write it:
kfxgen raises `KeyError` only on one it writes, and writes a book for one `_bidi_diff` leaves
out. kfxgen also writes a book for a key it doesn't read, which it ignores (a block's `bidi`
holding a `border`, say), and for a value of another type that `_bidi_diff` leaves out. Of a
border or padding, kfxgen raises on a pair it can't unpack, a width or padding that isn't a
number, and a side `_BORDER_SIDE_KEYS` or `_RUN_PADDING_KEYS` doesn't have, but only for a side
it writes: it writes a book for an unknown side whose style it doesn't draw or whose padding is
0, which the port refuses. A key the flag holds empty (`("lang", "")`) is unset in the port, so
a layer whose border and padding a link's underline takes (`_is_link_underline`) and that holds
only such a key is no layer, where kfxgen keeps it. An infinite border width, or a NaN or
infinite padding, on a side kfxgen writes is a `GenerateError::Model` naming the runs, where
kfxgen raises too (`abs()` of a str when it serializes it); a 400-digit `border-width` gives
the first, and a 309-digit em padding at font-size 2em (1e308 times 2) the second. A run
carrying two languages alone is `GenerateError::Unsupported`: kfxgen would write the first in
set order.

## Rubies of another shape

The converter writes a ruby as `("ruby", (serial, reading))`, an int and a string
(`make_ruby_flag`, `inline_style.py:328`). The port reads exactly that; anything else is a
`GenerateError::Model` naming the runs, where kfxgen raises on most shapes it can't unpack
and writes a reading of another type as that Ion type. A run under two rubies is
`GenerateError::Unsupported`: kfxgen would take the first in set order.

## Vertical-text run flags of another shape

The converter writes a run's text-orientation and emphasis marks as `("orientation", value)`
and `("emphasis-marks", value)`, the value a string (`inline_style.py:547`, :550), and 縦中横
as `("tcy", (serial, text))`, an int and a string (`make_tcy_flag`, :378). The port reads
exactly those; anything else is a `GenerateError::Model` naming the runs, where kfxgen writes
nothing for an orientation or mark of another type but keeps the run's style apart, and raises
on most 縦中横 it can't unpack. A run carrying two of one kind is
`GenerateError::Unsupported`: kfxgen would take the first in set order.

## Link colours of another shape

The converter writes a link's colour as `("link-colour", (link, text))`, `link` an ARGB int or
None and `text` an ARGB int (`converter.py:2653`). The port reads exactly that; anything else
is a `GenerateError::Model` naming the runs, where kfxgen writes a value of another type as
that Ion type or raises measuring it against the page. A run carrying two link colours is
`GenerateError::Unsupported`: kfxgen would take the first in set order.

## Run margins of another shape

The converter writes a span's own margins as `("run-margin-left" | "run-margin-right", (mag,
unit))`, a pair of strings (`with_run_margin`, `inline_style.py:679` at kfxgen 3641f3d). The
port reads exactly that, the magnitude one deckle-kfx's decimal holds (above); anything else
is a `GenerateError::Model` naming the runs, where kfxgen raises on most values it can't
unpack or write. A run carrying two margins on one side, which no converter makes, is
`GenerateError::Unsupported`: kfxgen would take the first in set order. Smallest input: a
model whose run's flags are `{("run-margin-left", ("1", "$308")), ("run-margin-left", ("2",
"$308"))}`.

## Table cell spacing of another shape

The converter writes a table's `spacing` as None or two `(number, unit)` pairs, the number a
float and the unit `$318` or `$308` (`_table_spacing`, `converter.py:4018` at kfxgen 1bf329c),
and its `collapse` as a bool. The port reads `collapse` by its truth and a truthy `spacing` as
pairs, the first two of them, as `_table_entry_keys`' `zip` does, each number an int or a
finite float and each unit `$` and a number (above). Anything else is a `GenerateError::Model`
naming the spacing, where kfxgen raises on most of it (a pair of another length, an infinite
number when it serializes it) but writes a book for a bool number, which `round()` reads as 0
or 1. A 400-digit `border-spacing` gives an infinite number: both fail the book.

## Contents entries of another shape

The converter writes a chapter's `sub_entries` as dicts of a `title` string, a `key` string
or None and a `level` int (`converter.py:7705`, #363), and a contents line's `target_key` as a
string or None (:8665). The port reads exactly those; anything else is a `GenerateError::Model`
naming the entry, where kfxgen opens the chapter for a key of another type, writes a title of
another type as that Ion type, and raises on a missing key or title.

## Typography of another shape

The converter writes a block style's `small_caps`, `text_transform`, `text_orientation` and
`text_emphasis` as strings, its `letter_spacing` as a `(magnitude, unit)` pair of strings,
its `colour` as an ARGB int (`css_typography`, `inline_style.py:866`) and its `drop_cap` as an
int (`converter.py:6385`), and a run's `("small-caps" | "transform" | "spacing" | "colour", value)`
flags the same way. The port reads exactly those; anything else is a `GenerateError::Model`
naming the key or the runs, where kfxgen writes nothing for a keyword of another type but
keeps the style apart, writes a colour of another type as that Ion type, and raises on most
spacings it can't unpack. A run carrying two values of one kind is
`GenerateError::Unsupported`: kfxgen would take the first in set order. A drop cap whose
initial is so large that its line count passes 2^63 is a model error, where kfxgen writes
Python's unbounded int.

## Turned text, lists and picture places of another shape

The converter writes text set the other way from its line as `("turn", (serial, mode, text,
spans))`, an int, `"horizontal"` or `"vertical"`, a string and runs (`make_turn_flag`,
`inline_style.py:407` at ad38ec8); a list's `list` as a `type` that is one of KFX's own
symbols, a `start` int or None and an `inside` flag (`converter.py:6580`), an item's
`list_item` or `item` as `n` and `value` ints or None and an `empty` flag (:6627); and a block's
`picture_boxes` as `(left, right)` pairs, each a block style's `(magnitude, unit)` length or
None (:7400). The port reads exactly those; anything else is a `GenerateError::Model` naming the
key or the runs, where kfxgen raises on a mode it has no style for and on most shapes it can't
unpack, writes a list type of another name as a symbol (which can be one the book already has,
as for units), and writes a start or value of another type as that Ion type. A run carrying two
turned texts is `GenerateError::Unsupported`: kfxgen would take the first in set order. An item
numbered 2^63 − 1, whose next number passes an i64, is a model error, where kfxgen counts on in
Python's unbounded int.

## Contents nested more than 32 levels deep

kfxgen nests contents entries by level (`_nest_nav_entries`, `native_generator.py:2119`) and
writes them recursively; called directly under Python's default recursion limit (1,000), it
writes contents up to 162 levels deep and raises `RecursionError` at 163. The port writes them
recursively too, and a debug build on a 2 MiB thread overflowed its stack, aborting the
process, at 80 levels (72 passed). So contents nested more than 32 levels deep are
`GenerateError::Unsupported`, checked before any recursion: a book kfxgen writes at 33 to 162
levels is refused. No fixture or corpus book nests more than 3.

## Boxes nested more than 32 levels deep

kfxgen reads and writes a box's blocks recursively; called directly under Python's default
recursion limit (1,000), it writes the `boxes` fixture's box nested up to 245 deep and raises
`RecursionError` at 246. The port reads and writes them recursively too (`read_block` and
`read_box`), and a debug build on a 2 MiB thread overflowed its stack, aborting the process,
at about 60 levels (55 passed; a release build at about 250). So boxes nested more than 32
levels deep are `GenerateError::Unsupported`, checked while the model is read, before any
deeper recursion: a book kfxgen writes at 33 to 245 levels is refused. No fixture nests more
than 2, no corpus book more than 1. A model loaded from JSON can't reach the limit:
serde_json stops at 128 levels, which `load_model` reaches at 27 nested boxes.

## Three hand-made values the port reads differently

Found by running both generators on edited models (issue #13). The converter writes none of
them, and the port keeps its own behaviour:

- **A size too small to divide by.** A `font_size` of 5e-324 makes a ratio of infinity. kfxgen
  raises when it serializes it (`abs()` of a str, `ion_binary.py:728`). The port writes the
  infinite decimal as 0 and makes a book.
- **A font table whose `_by_family` disagrees with its `faces`.** kfxgen matches a family
  against `_by_family` as the model gives it. The port builds the same grouping from `faces`
  and does not read `_by_family`. The converter always derives one from the other.
- **A tate-chu-yoko run that starts before the paragraph.** Python's slice wraps a negative
  start round to the paragraph's end. The port clamps it to the start.

## The month of a year-only date

The `epub` module reads the book as Calibre hands it to kfxgen (`oeb_view`). A `dc:date`
that gives only a year takes the 15th of the current month in Calibre: `utils/date.py`
`parse_date` fills what is missing from today's date, with the day set to 15. The port fills
January 15, so the same book gives the same date whenever it is converted. A year and month
take the 15th in both. The `cascade/` test compares such a date without its month
(`package_quirks` was dumped in December 2026, under calibre 9.21.0).

## Dates in other forms

Calibre reads `dc:date` with `dateutil`, which accepts almost any form ("March 4, 2021",
"4/3/2021"). The port reads ISO 8601 forms only: a year, a year and month, a full date, then
an optional time and zone. A date in another form is skipped as one Calibre cannot parse is,
so the book may have no date where Calibre has one.

## Language codes

Calibre writes a book's languages as ISO 639-3 codes (`canonicalize_lang`). The port maps the
184 two-letter codes with Calibre's own table and keeps a three-letter code as it is. Calibre
keeps a three-letter code only when ISO 639-3 has it, and also reads English language names
(`english` as `eng`); the port drops a name and keeps any three letters.

## A book with no language

With no `dc:language` Calibre gives the book the language of its own interface (`get_lang`),
which depends on the computer it runs on. The port gives `en`, what Calibre gives on an English
system.

## An HTML cover with no cover image

When an EPUB 2 book's guide names an HTML cover page that opens the spine, and the book has no
cover image, Calibre renders that page to `calibre_raster_cover.jpg` and makes it the cover
(`epub_input.py` `rationalize_cover2`). The port cannot render HTML, so that book has no cover
image; the page still leaves the spine and becomes the title page, as in Calibre.

## Linked files added to the spine

Calibre adds the documents the spine links to, but does not list, at the end of the spine as
non-linear (`reader.py` `_spine_add_extra`). It collects them in a Python set, so when there are
several their order can change from one run to the next. The port adds them in the order it
finds them: spine order, then document order.

## Spine entries marked neither yes nor no

Calibre keeps a `linear` value other than yes, no, true or false as the string itself, which
kfxgen reads as true unless it is empty. The port's `linear` is a bool: false for an empty
value, true for any other.

## Which files stay in the manifest

After flattening the CSS, Calibre drops every manifest file nothing uses (`trimmanifest.py`).
Two of its inputs differ in the port:

- **Files a stylesheet names.** Calibre keeps what its flattened stylesheet names: the fonts
  of every `@font-face` rule and the images of the rules that matched an element. The port
  keeps every file named by a `url()` in the stylesheets and `<style>` elements of the
  flattened documents, so an image only an unused rule names stays.
- **Metadata values.** Calibre keeps a file whose href or id equals any metadata value
  (identifiers and timestamps among them); the port checks the seven fields it reads.

## Calibre steps the book view leaves out

These change the book only in uncommon cases and are not ported:

- Files the documents link to that the manifest does not list are added by Calibre with ids
  `added`, `added1`… (`reader.py` `_manifest_add_missing`).
  So a stylesheet a document links to that the OPF does not list is read and applied by
  Calibre's Stylizer; the port's `book::file_sheets` skips it.
- `data:` URLs become manifest files (`transforms/data_url.py`).
- With no title, Calibre takes the title sort (`calibre:title_sort` or the title's file-as) as
  the title before falling back to `Unknown`.
- Calibre reads an OEB 1 package (the `…/oeb-package/1.0` namespace) and Dublin Core 1.0 and
  0.9 elements as OPF 2 and DC 1.1 (`reader.py` `_read_opf`, `_clean_opf`). The port refuses
  an OEB 1 package and does not read those older Dublin Core elements.
- With no NCX, nav or HTML contents page, Calibre takes the contents from an OEB 1 `<tour>`
  (`reader.py` `_toc_from_tour`). The port generates them instead.
- With no guide cover, Calibre makes the largest of the Microsoft cover images the guide names
  (`other.ms-coverimage-standard` and the like) the cover (`transforms/guide.py` `Clean`). The
  port drops those references as types it does not know.

## An NCX listed in the spine as a document

With no `toc` attribute on the spine, Calibre reads the first manifest item of the NCX type
as the contents, after its reader has turned spine entries whose root is an XHTML `<html>`
into documents (`reader.py` `_spine_from_opf`, then `_find_ncx`). `read_package` finds the NCX
before that step. If the first NCX-typed item is such a spine document, Calibre reads the next
NCX-typed item and the port reads none.

## One page_styles.css until the CSS is read

Calibre writes one `page_styles*.css` per distinct set of `@page` and `@font-face` rules among
the files it flattens (`flatcss.py` `collect_global_css`). Telling those sets apart needs the
book's CSS, which the css module reads (phase 2 Tasks 5 to 7); until then `oeb_view` writes one
`page_styles.css`. The `cascade/` test allow-lists the others by id (`css_quirks` has three).
The CSS is read now (phase 2's Task 7), but the port still writes one; this entry goes when it
writes them.

## XHTML that is not well-formed

Calibre reads a document that is not XML with `html5-parser` (`parse_utils.py` `html5_parse`),
and the port with `html5ever` (`src/dom/parse.rs`). Both follow the HTML 5 parsing algorithm, and
the book loads with all its text. On the `malformed` cascade book (tags left open, an unquoted
attribute) the two trees are the same; they can differ:

- `html5-parser` runs with `maybe_xhtml`, which reads `<p/>` as an empty paragraph;
  `html5ever` reads it as an opening tag, so what follows goes inside it.
- Names XML does not allow are made valid by replacing each bad character with `_`, which may
  not be `html5-parser`'s exact rewrite (`sanitize_names`).
- An attribute prefix (`epub:type`) gets its namespace only from a declaration on `<html>`.
- When the HTML tree is more than 100 levels deep, Calibre parses again with libxml2's HTML
  parser (`_html4_parse`), which keeps 256 levels (`<html>` as 1) and drops the rest of the file
  ("Files nested past 200 levels"). The port keeps `html5ever`'s tree up to `MAX_DEPTH` (256)
  levels below `<html>` and refuses the file past it (`dom::Error::TooDeep`), and also refuses
  one whose elements and attributes together outnumber its length in bytes plus 1,024
  (`dom::Error::TooLarge`): the algorithm
  copies each open formatting element, attributes and all, into every paragraph that follows.
  Both stop work that would otherwise grow with the square of the file's size.

## Encodings

Calibre decodes a document or a stylesheet by its byte-order mark, as UTF-8, by the encoding it
declares, or else by uchardet's guess (`base.py` `OEBBook.decode`, `chardet.py`
`xml_to_unicode`, `force_encoding`). The port decodes both the same way (`dom::parse`,
`book::file_sheets`) and differs in two places:

- **No declaration.** The port has no detector and decodes a file that is not UTF-8 and
  declares nothing as windows-1252 (Python's `cp1252`), uchardet's answer for most Western text.
  Calibre can guess another encoding, or UTF-8 when uchardet has no answer.
- **Declared encodings.** UTF-8, UTF-16, Latin-1 and ASCII are decoded as Python does, under
  any name Python gives them. Any other name is looked up in the WHATWG tables (`encoding_rs`),
  which can map a name to a wider encoding than Python's codec of that name (`iso-8859-9` to
  windows-1254, `euc-kr` to windows-949, for instance) or decode a few bytes differently.
  windows-1252 keeps Python's U+FFFD for its five undefined bytes. A name neither knows, or one
  the WHATWG tables mark as unsafe (`iso-2022-kr`, `hz-gb-2312`), is decoded as UTF-8 with
  replacement characters, as Calibre does with a name Python does not know.

## Entities a file defines

Calibre replaces the entities a document's DOCTYPE defines with their text, however much text
that makes (`parse_html`). A short value referenced many times multiplies: a 100 KB file can
name 100 MB. The port refuses a file whose entities would make more than 16 MiB
(`deckle_limits::MAX_ENTITY_TEXT`, `dom::Error::EntityText`). Every file the port parses with
its DOCTYPE (the OPF, the nav, the NCX, an XML item, and a page whose root is not `<html`,
such as `<h:html>`) is refused the same way before it is parsed, by
`deckle_limits::parse_xml_limiting_attributes`: it reads the DOCTYPE declaration by
declaration, as the parser does (comments, processing instructions and quoted values skipped),
takes each entity whatever its name and parameter entities too, and counts an entity naming
others with theirs, 11 levels deep (the parser expands 10)
(`book::Error::TooLarge`, "content.opf: this file's entities make more than 16 MiB of text").
Before, an OPF of 900 KB naming an entity of 4,000 bytes 300,000 times peaked at 2.4 GB, a
nav of 150 KB declaring it as a parameter entity at 2.5 GB, and a 9 KB `<h:html>` page at
2.4 GB. The count is an upper bound: names in comments count, and a name declared twice
counts its larger value where the parser takes the first; a character reference in a value
counts the bytes its character makes. A DOCTYPE that declares more than 1,024 entities
(`deckle_limits::MAX_ENTITY_DECLS`; XHTML 1.0's full set is 253) is refused the same way
("this file declares more than 1024 entities"): the parser looks each name up among all the
declarations, and 20,000 empty ones named 200,000 times (2.4 MB) took 8.8 s to parse, a 10 MB
page 466 s, past the time limit, which cannot stop a parse midway. At the limit, the slowest
16 MiB file (1,024 names of 4 characters, the last named throughout) took 6 to 14 s.

## Files too large to read

Calibre reads every document and XML file of a book whatever its size. The port refuses the
book (`book::Error::TooLarge`) when one it reads, the OPF included, is larger than
`deckle_limits::MAX_CONTENT_FILE_BYTES` (16 MiB), holds more than `MAX_DOM_NODES` nodes, or has
a start tag of more than `MAX_TAG_ATTRIBUTES` (256) attributes in the scan before the XML parse,
and when the documents it reads hold more than `MAX_BOOK_DOM_NODES` elements and attributes or
`MAX_BOOK_CONTENT_BYTES` (64 MiB) together; what a document's tree holds (its text, tails,
attribute values, comments and processing instructions) past its bytes, decoded from an
encoding such as GBK or windows-1252 or expanded from a DTD entity, counts the difference
against that limit too (80 pages of 16 KB growing to 16 MB each in an attribute converted at
1,350 MB before; they are refused at the fifth, at 89 MB). The nine Gutenberg books' largest file is 70 KB,
their largest book holds 7,718 elements and attributes and reads 989 KB, and no tag has more than
7 attributes.

Calibre copies the text below each metadata element it reads, below each landmark link, below
each `<style>` of a document, and below each link of the guide's `toc` page, so an element
nested in others of its kind copies its text once for each: `<dc:title>` nested 200 deep round
100 KB of text copies 20 MB. The port refuses the book (`epub::Error::TooLarge`) before making
the copies when they pass a bound:

- the copies of one field of the OPF (the Dublin Core title, creator, description, language,
  publisher or date; the EPUB 2 title, creators, languages or dates), or of the nav's
  landmarks' titles, past the OPF's or the nav's text as read ("repeated text adds up to more
  than the file's N bytes"). Elements apart hold text apart, so only nesting can pass it; text
  a DTD entity expands could too, in principle.
- the `<style>` texts of one document, or the link titles of the `toc` page, past the larger
  of the document's bytes and its text as read ("nested elements repeat more than the file's N
  bytes of text"). Only nesting can pass it: a page in GBK or Latin-1, whose text grows as it
  is decoded, and a DTD entity named many times in one `<style>` or link, are read.

Known gap: a tag the XML scan does not see is not counted when `html5ever` reads the file in the
HTML fallback, and `html5ever` compares each attribute with the ones before it. A `<p>` of
80,000 attributes after `<script><x y="</script>` (the scan reads one quoted value, `html5ever`
ends the script and reads the `<p>`) takes 12 s in a release build; 80,000 in a plain tag took
18 s before the scan counted them. `book::a_many_attribute_tag_read_as_html_is_a_known_gap`
records the cost; the outcome note's "Before phase 4" lists the options. The conversion's time
limit stops it ("Time for one book"): `html5ever` compares each attribute as it reads it, so
the work spreads over the 64-byte pieces it is fed, and a check between pieces reads the
deadline throughout.

## Calibre steps the element tree leaves out

- Comments and processing instructions are kept as child nodes, as lxml keeps them, but both
  are one kind of node: the tree does not say which, and a processing instruction keeps its
  value, not its target. A comment made only of dashes keeps them, where Calibre's HTML 4
  fallback parser strips the dashes first.
- `HTMLPreProcessor`'s rule sets for Baen books, Book Designer and calibre's own pdftohtml
  output, and the user's search and replace, are not run.
- A document whose root is `<ncx>` is kept as parsed; Calibre parses it again as XML
  (`base.py` `_parse_xml`).
- Forcing the XHTML namespace is done on the tree; Calibre writes the tree out and parses it
  again, with fallbacks for text that does not parse (`:=`, comments, `<meta>` tags), which the
  tree never needs.

## Import cycles

calibre 9.21 reads an imported sheet through the book's manifest each time it is imported
(`base.py` `_fetch_css`, which asks for the item's parsed sheet), so when sheets import each other
in a loop each import starts a new parse of the next sheet, until Python's recursion limit makes
the deepest import fail and kgcss drops it (`import-failed`). How many sheets that is depends on
how deep Python's stack already was and on which of the book's sheets calibre parsed first, which
follows a Python set of manifest items. On `css_quirks`, `cycle_a.css` linked gave 138 sheets (69
of each, `rules/001.json`); the same book run four times gave 138 three times and 139 once, and
other probes gave 139 or 140 (a cycle of three, one reached through another sheet, one imported
from a `<style>` element).

Calibre's count also grows with the length of the cycle, as each sheet of a longer cycle takes
less of Python's stack before the limit: run in `calibre-debug`, a cycle of 2 sheets gave 139, of
10 gave 146, of 50 gave 225, of 138 gave 409 and of 200 gave 524.

The port gives 138 for a cycle of any length: it follows a cycle until 138 sheets of it are on the
chain, counted from the first sheet the chain comes back to, and drops the import that would make
the 139th (`css/sheet.rs` `CYCLE_SHEETS`). Every import also stops 256 levels down (next entry),
so a cycle reached through a long chain can give fewer. A sheet that imports itself is dropped at once, as kgcss drops it
(`import-loop`). Each import followed is charged to the sheet's work budget, so a cycle whose
sheets import more than one sheet of it, whose rules double at each level in Calibre too, is
refused once the budget runs out.

## Imports more than 256 deep

calibre 9.21 follows a chain of different sheets as deep as it goes (a chain of 1,000 was read
whole). The port follows 256 levels below the sheet it is reading and drops an import further
down (`MAX_IMPORT_DEPTH`), so its own recursion is bounded. Each imported sheet is read once
however often, and under however many spellings of its address (`p.css`, `./p.css`,
`a/../p.css`), it is imported; every import read or followed counts toward `MAX_STYLE_RULES`,
and each sheet's text toward `MAX_STYLE_DECLS`.

## CSS nested past 32 levels

kgcss writes a value nested as deep as it goes (`f(g(h(…)))`: 2,000 levels were kept), reads
brackets in a media query at any depth, and calibre 9.21's `applicable_rules` applies `@media`
rules inside each other as deep as Python's recursion allows (300 levels applied; at 500 it
raises `RecursionError` and the conversion stops). The port reads 32 levels of each
(`css/value.rs` `MAX_NESTING`): it drops a declaration whose value goes deeper, skips the
rules of an `@media` more than 32 levels down without parsing them, and reads brackets more than
32 levels down in a media query as a condition it does not know, which does not match
(`css/media.rs`; `((((…(orientation)…))))` 40 deep applies in Calibre, not in the port).
Selectors are the same in both: kgcss refuses one nested past 32 levels itself (probed: `:not()`
33 deep raises "The selector is nested too deeply").

## Selectors of more than 256 parts

The port drops a selector of more than 256 parts in all (type, id, class, attribute and
pseudo-class selectors and pseudo-elements, those inside `:is()`, `:not()`, `:has()` and `of`
included; `css/select/mod.rs` `MAX_PARTS`), which bounds the tests matching makes per element.
Calibre 9.21's kgcss applies it (probed: `p` and 5,000 classes). kgcss raises only
`SelectorError`, which the Stylizer catches (probed: `p:root()`, `[a!=b]`, `[*|=b]`, `:not()`
nested 10,000 deep, an An+B of 5,000 digits), so no selector stops Calibre's conversion.

## An rgb() channel over 4,300 digits in a border shorthand

Calibre 9.21's `normalize_css` raises `ValueError: Exceeds the limit (4300 digits) for integer
string conversion` (Python's int-string limit) when it expands a `border`, `border-top`,
`border-right`, `border-bottom`, `border-left`, `border-color`, `border-width` or `border-style`
whose value holds an `rgb()` or `rgba()` channel of 4,301 digits or more, and ebook-convert
stops (probed in a rule and in a style attribute, each as the value alone and after `1px solid`).
The port keeps converting and leaves the declaration as it was written (`border-left: rgb(999…,
0, 0)` stays one declaration, none of its longhands is made). Calibre keeps the same value without error in
`color`, `background-color`, `background`, `outline`, `outline-color`, `column-rule`,
`text-decoration-color` and the four `border-<side>-color` longhands, and so does the port. A
channel of 4,300 digits, a percentage of 400 digits and an `hsl()` hue of 400 digits raise
nowhere in 9.21 (they stopped calibre 9.18).

## Selectors longer than 64 KiB

The port drops a selector whose text is longer than 64 KiB (`css/select/mod.rs`
`MAX_SELECTOR_BYTES`) without reading it, so a long one never holds its tokens in memory; Calibre
reads and applies it. The port's limit on a book file's CSS (`MAX_STYLE_DECLS`, which counts a
unit for each 64 bytes of a selector) already bounds how many such selectors a file holds.

## Work on one book file's selectors

The port counts the steps of matching every selector of a book file against it (an element a
compound is tested on, times its tests; an element a combinator moves through; 64 bytes of an
attribute value compared); past `deckle_limits::MAX_SELECTOR_WORK` `css::select` gives
`css::TooLarge` for that file. The limit is about 2 seconds of the port's slowest matching in a
release build (a class test, `:has()`, `:nth-child(of)`: about 20 ns a step); 2,000 rules of
the kinds books use on a file of 20,000 elements take 12% of it
(`real_books_stay_far_below_the_work_limit`). Calibre 9.21's kgcss has no such limit, and is
native code: measured in Task 1e-1, it matched 50,000 class selectors on a file of 100,005
elements in 0.23 s, and takes 0.06 s for `p` and 255 classes on 100,000 elements and 0.15 s for
200 `*` compounds over 200 nested divs holding 100,000 elements, where the port stops after a
few such selectors (`worst_case_selectors_are_refused`). A file with many of them converts in
Calibre and is refused by the port. kfxgen's marks before the flattener (`convert/marks.rs`)
match their rules' selectors again, and those steps count too: a file of 10,000 tables under
1,300 `border-spacing` rules no index narrows (`body > table:not(.xN)`) takes 52 million steps
in the first cascade and passes the limit in `mark_table_spacing`, where kfxgen 1bf329c
converts it in 23 s (`spacing_rules_past_the_selector_work_are_refused_in_the_mark`).

## Chapter headings in other namespaces

Calibre's default chapter expression tests `name()='h1' or name()='h2'`, the qualified name: an
element written with a prefix (`<x:h1>`) is not a heading to it. The element tree keeps no
prefixes, so `dom::mark_chapters` and `dom::generated_toc` take an `h1` or `h2` in any
namespace as a heading. Calibre's own parse writes XHTML without prefixes, so only an element of
another namespace given a prefix differs.

## Links to a bracketed host in generated contents

When a book has no contents and no chapter headings, Calibre lists its links, skipping one whose
href `urlparse` refuses. `urlparse` refuses a host in brackets (`//[...]`) that is not an IPv6
address or `v<hex>.<text>`, or that has text before the bracket or anything but a port after
it. `dom::generated_toc` refuses only unmatched brackets, so it lists such a link where Calibre
skips it. The link points outside the book either way.

## Comments in selectors

kgcss keeps a comment inside a selector in the rule's text (`p/**/.a`, `[title="X" /**/ i]`);
the port's sheet drops it from a selector it writes (`css/selector.rs`), but for the argument of
`:nth-child()` and the like, where it keeps it as kgcss does (`:nth-child(2n/**/+1)`), and a
selector it does not write, which it keeps as the source has it. Matching is the same either
way; only the text in `Cascaded::rules` differs.

kgcss also writes the line break in stray text before a rule's `{` as a space: a stylesheet
`b; color: red}\n.a { color: blue }` gives one rule whose selector text is `b; color: red} .a`
in kgcss, and the port keeps the line break (`b; color: red}\n.a`). Smallest input: that
stylesheet. The rule matches the same elements (none, the selector can't be read); only the text
in `Cascaded::rules` differs (kgcss's text from the Task 1e-2 report, item 3, there with
`.calibre2`; kfxgen not run).

## Declarations one book file's cascade stores

Calibre keeps a dictionary of declarations for every element, however many. The port shares one
copy among the elements the same rules and `style` attribute reach, and counts what it stores
(`deckle_limits::MAX_CASCADE_DECLS`): past it `css::cascade` gives `css::Error::Cascade` for that
file. The flattener's second cascade, and the copies the flattener makes where an attribute
changes an element's styles, count against the same limit, carried on from the first cascade, as
its selector matching counts against `deckle_limits::MAX_SELECTOR_WORK`; past either
`css::flatten` refuses the file. At the limit the first cascade alone takes about 85 MB, and
both together up to about 120 MB (118 MB measured for 45,000 paragraphs each styled its own way,
refused in the second cascade; 25,000 pass both, in 70 MB; release build). The 100 files of the
cascade fixtures use at most 475 units in the first cascade and 1,049 in both, the files of nine
Gutenberg books at most 1,701 in the first and 3,218 in both (measured at calibre 9.21's
reading); a file of 40,000 elements each styled its own way with 12 declarations exceeds it, and
one of 9,000 paragraphs each with a 1,200-byte declaration of its own passes the first cascade
but not the second. The port also counts the CSS rules of all a file's stylesheets
together against `deckle_limits::MAX_STYLE_RULES`, where `css::parse_sheet` counts each sheet's
own, and refuses a file the flattener gives more classes than that limit
(`stylesheet.css`'s rules for the file).

Calibre also holds every file's styles until the book is done, without limit. The port counts
the units of all a book's files together against `deckle_limits::MAX_BOOK_CASCADE_DECLS` (3
million, about 400 MB of styles) and refuses the book past it (`css::Error::BookCascade`): a book
of 200 files of 6,000 elements with 2,000 styles of their own each is refused at its 78th file,
in about 2 seconds. The fixture books use at most 14,680 units, 200 chapters of an ordinary novel
135,800.

## Class names from letters outside ASCII

The flattener names a class after the element's first class, made ASCII by Calibre's
`ascii_text` (its `Unihandecoder`). The port uses the deunicode crate, whose tables differ for
some letters, so a class first named by a non-ASCII class can get another name (`Ünter` is
`unter` in both; a CJK class name may be spelled differently). Which elements share a class,
and their styles, are the same.

## The order of the flattener's classes

Calibre writes `stylesheet.css` with the elements' classes sorted by `numeric_sort_key` (ICU
collation, numbers as numbers) and the pseudo-classes' after them. The port sorts names by runs
of digits as numbers and the rest by bytes, which differs from ICU for punctuation (`_`, `-`,
`.`) next to letters. The order changes styles only for an element two of the flattener's
element classes reach: one the flattener does not walk (in `<head>`, or under an element of
another namespace) whose own `class` attribute names two of them. Within a `class` attribute the
port writes the names in byte order; Calibre writes them in a Python set's order, which changes
from one run to the next (the dumps sort them).

## A negative line height

With `minimum_line_height` 0, the flattener sets `line-height: 0.0` only where an element's
line height (`Style.lineHeight`, inherited from the parent where the element sets none) is a
negative number of points and the element is not a drop cap. The port decides that from the
sign of the value as written (a number, or a length `unit_convert` reads), taking the font size
as positive and finite: where an element's font size is 0, infinite or NaN (`font-size: 0`,
`1e999pt`), Calibre leaves the line height and the port sets it.

## Values the flattener writes back

Calibre writes each class as text (`.name {key: value; …}`) and kgcss reads `stylesheet.css`
back. The port reads each class's block back with its own declaration reader, so `;` and
`!important` inside an attribute's value come back as Calibre's do. A `}` inside one (`<font
face="a}b">`) ends the rule in Calibre's sheet and changes the rules after it; the port reads it
within its own block only.

## Fake margins on elements the flattener leaves

`RemoveFakeMargins` removes a margin from a class, which every element of the book with that class
then lacks. The port works out again the styles of the elements the flattener gave that class.
An element the flattener does not walk, whose own `class` attribute happens to name a class the
flattener made and edited, keeps the margin in the port.

## Property names in style values

`css::Styles` answers a property by its CSS name only. calibre 9.21's `Style[name]` first turns
the name into a Python attribute name (`dom_name`: `font-size` is `fontSize`) and answers by
that attribute where `Style` has one, so `fontSize` also reaches the font size; kfxgen asks by
CSS names.

## The nav and NCX kfxgen reads beside Calibre's OPF

kfxgen opens the nav and the NCX that Calibre's rewritten OPF names with lxml's XML parser
(`converter.py` `_container_parser`, entities left unresolved). The port reads them only when
they are UTF-8 (a file in another encoding counts as missing, as elsewhere in phase 2), refuses an
entity holding markup and a file past `deckle_limits`' node or attribute limits by treating it as
missing, as kfxgen treats a file lxml cannot parse, and expands an entity of plain text, where
lxml's `itertext` gives the reference as written (`&e;`, checked with lxml 6.0.2). An NCX item written with the misspelt
`mediatype` attribute counts as an NCX; kfxgen's XPath asks for `media-type` only. kfxgen logs
each href it rejects to its security log; the port has no such log.

## Run flags and numbers in the inline helpers

`inline_style.py`'s helpers read Python values, and the port holds them in Rust ones
(`src/convert/inline_style.rs`, `src/convert/font_table.rs`, at d43b54f):

- A font weight past an i64 (`parse_weight`, `int()` of up to 4,300 digits) is `i64::MAX` or
  `i64::MIN`; Python keeps the whole number. Whether a run is bold comes out the same.
- A run's flags are a set kept sorted, so two are equal when their members are. Python compares
  frozensets by `==`, where `-0.0` equals `0.0` and a NaN only itself; the port compares floats
  by bits. kfxgen puts no zero and no NaN in a flag: sizes are above 0, colours are ints.
- Of two flags of one kind on a run (`flag_value`), kfxgen takes whichever its set's hash
  order gives first, which changes from run to run; the port takes the smaller.
- An anchor mark is read only with a string id; kfxgen reads any value but None, and only
  ever makes string ones (`make_anchor_mark`).
- A nested shift whose depth is a digit `isdigit()` takes and `int()` refuses (`"sub@²"`)
  is no nested shift, where kfxgen raises. kfxgen writes the depth itself, in ASCII.

Where kfxgen raises on a value from the book, the helper returns `Raised` naming the exception.
Since kfxgen b6d1fa5 these helpers raise on one value only: an `rgb()` channel of more than
4,300 digits all but three or fewer of them leading zeros, which `int()` refuses (`ValueError`).
No book reaches it: calibre's CSS parser writes a channel's number without its leading zeros,
as the port's does, and fails the conversion on a channel of more than 4,300 digits (seen with
4,301 ones), where the port writes the book. A length unit whose "i" is U+0130 or U+0131 is no
unit (`re.A`), a number that is no finite float (`1.2.3`, `.`, 400 digits) is no length or no
colour, and any other channel is at most 255. This is no difference by itself: kfxgen catches
these higher up, and its callers' handling is what the port's callers follow. Raised inside the
style resolver's `resolve` (`converter.py` `_build_style_resolver`, a box's or cell's fill),
the element resolves to None; raised anywhere else in a spine item's extraction, the item is
left out with a warning (`extract_chapters_from_oeb`'s `except Exception`, "Spine item parse
failed"), and the book is still made.

## The inline walk

`_walk_inline` and its helpers (`src/convert/inline.rs`, `quotes.rs`, `bidi.rs`, at d43b54f):

- kfxgen recurses once per nested element, and past Python's recursion limit raises
  `RecursionError`, which leaves the spine item out. The port walks with a stack of its own
  and refuses an element nested more than 256 levels inside a paragraph (`Error::TooLarge`).
  `read_book` refuses a file nested that deep first, so only a tree built by hand gets there.
- A run's flags are one set object that kfxgen's segments share; the port copies them into
  each element and each segment, and charges the text in each copy (link targets, rubies'
  readings, languages) to the file's style text budget, as it charges the resolver's reads. A
  file whose flags hold long text over many runs (a 1 MiB link target around 2,000 words) is
  refused where kfxgen makes the book. So is a file whose tate-chu-yoko are nested so that their
  text is read over and over (each is read once more for every one around it).
- A CSS escape of a surrogate code point in a `<q>`'s `quotes` or `content` (`"\D800"`) is
  U+FFFD; Python's `chr` gives a lone surrogate.
- `_turned_parts` takes the `data-kfxgen-horizontal` and `-vertical` marks off every element
  inside a turned element, in the tree, for good. The port keeps that in the walk of the file
  (`Walk`), so the walk's output is the same. kfxgen's style resolver reads one of the marks
  (`_vertical_box`, a vertical element's margins and paddings) and a second pass walks the same
  tree: the port's resolver and a second pass's new `Walk` still see the marks. The inline walk
  reads no margins or paddings. The spacing steps of the block walk read the styles of block
  elements, their ancestors and those ancestors' children only, never an element inside a
  turned one, so they see no difference either; later steps are not checked.

## Pictures in text and initials

The picture tokens and the initial (`src/convert/pictures.rs`, `initial.rs`, at d43b54f):

- An inline `<svg>` that draws shapes and nothing kfxgen takes from it (no `<image>`, no
  `<text>`, not hidden by its own style or attributes) is refused (`Error::Unsupported`, "SVG
  pictures"). kfxgen draws it with Qt as a picture of its own and names it by a hash of lxml's
  text of it (plan decision 2). An `<svg>` kfxgen leaves out (hidden, or its shapes only inside
  definitions or a nested `<svg>`) is left out here too.
- A picture source that is a `data:` URI (an `<img>`'s `src`, an SVG `<image>`'s href, a
  background picture's `url()`; `data:` in any case, nothing before it) is refused
  (`Error::Unsupported`, "pictures embedded as data: URIs" for an `<img>`, "pictures embedded
  as data: URIs in SVG or CSS" for the others) before it is copied, until
  calibre's `DataURL` step is ported. calibre's conversion runs that step before kfxgen
  (`ebooks/oeb/transforms/data_url.py`, from `plumber.py`): an `<img src="data:image/…">` it can
  decode becomes a file of the manifest, so kfxgen writes a token naming that file.
  `read_book` has no such step. An SVG `<image>` or CSS background `data:` source, and an
  `<img>` one calibre cannot decode, reach kfxgen as they are, and kfxgen writes the URI into
  the token (the generator then finds no picture by that name); the port refuses those too.
- The text a token copies out of the book (an `<img>`'s `src` and `alt`, an SVG `<image>`'s
  href) is charged to the file's style text budget. A file whose pictures' sources pass it
  (about 32 MB) is refused where kfxgen makes the book.
- kfxgen's SVG helpers and `_leading_float` recurse once per level, and past Python's
  recursion limit raise `RecursionError`, which leaves the spine item out. The port uses loops.
  `read_book` refuses a file nested deep enough for either, so only a tree built by hand gets
  there.

## The block walk

`extract_blocks_from_html`'s walk (`src/convert/blocks/`, `block_bidi.rs`, at d43b54f):

- kfxgen recurses four calls per nested container (`_walk`, `_walk_flow`, `_walk_element`,
  `_walk_container`), and past Python's recursion limit raises `RecursionError`, which leaves
  the spine item out. kfxgen 3641f3d's `extract_blocks_from_html`, called by name from a script
  under Python 3.13.18's default limit (1,000) with lxml 6.0.2 and no style resolver, raises at
  248 `<div>`s nested in the `<body>` round a `<p>`, and at 124 nested `<ul><li>` pairs round a
  `<p>` (125 round bare text); inside a calibre conversion its stack starts deeper, so it
  raises a little sooner (not run). Before its walk
  kfxgen unwraps a deep file's plain wrappers ("Files nested past 200 levels"), so only a file
  whose deep chain is kept (boxes, lists, tables, wrappers with words of their own) reaches
  that limit: kfxgen leaves it out, and the port converts it (or refuses boxes nested more
  than 32 deep in the generator). The port walks with a stack of its own and refuses an element
  more than 256 levels below the body (`Error::TooLarge`), which only a tree built by hand
  reaches.
- A block holding a MathML `<math>` that is not shown (hidden, or in a part the walk leaves
  out) is refused (`Error::Unsupported`, "math"), as a shown one is (plan decision 2). kfxgen
  writes the block with `label_texts`, its equations' text for matching a contents label;
  the generator refuses `label_texts` anyway.
- Each anchor key a block gets is a copy of the file's href and an id. The copies are charged to
  the file's style text budget, so a file with a very long href and very many ids is refused
  where kfxgen makes the book. The keys the per-file loop makes (`src/convert/chapters.rs`) for
  a file that shows nothing (one for each of its ids) and for the ids ending a file are charged
  too, but in whole 64-byte units, so a key under 64 bytes costs nothing: the book's node limit,
  not the budget, bounds how many there are. A file past its budget stops the conversion with
  `Error::TooLarge`, "<file>: converting this file copies or reads more than 32000000 bytes of
  its text and styles" (the budget, 500,000 units of 64 bytes, counts the text and styles the
  converter copies or reads, not only CSS). Each pass of the loop has its own budget for each
  file: what the first pass charged does not count on the second. The second pass (kfxgen's,
  printing the contents listings) also reads the listings the first left out, so a file with a
  very large listing can be refused there when the first pass was not.
- A span with its own left or right margin looks through its parts for its first and last
  with words, once for each such span round them (`_with_span_margins`), as kfxgen does. Each
  part looked at is charged a unit of the file's style text budget (not its text), so spans with
  margins nested deep round many parts with no words are refused where kfxgen makes the book.
  Smallest input: 253 nested `<span style="margin-left: 1em">` in a `<p>` round 1,977
  `<br/>`s and no text (1,976 convert, charged 499,928 of the 500,000 units).
- A `<div>`, `<p>` or heading drawn `inline` or `inline-block` looks through everything below
  it for a block, and then for words (`_inline_blocks_as_spans`, `_is_spacer`), once for each
  such element round them, as kfxgen does. Each element looked at is charged a unit of the
  file's style text budget each time, and the white space the words look reads (it stops at
  the first word, which it does not read), so such elements nested deep round many elements
  are refused where kfxgen makes the book. Smallest input: 253 nested `<div class="w">y` with
  `.w { display: inline }`, each holding a word of its own so that none is unwrapped, round
  the word "x" and 1,833 empty `<span>`s (1,832 convert, charged 499,851 of the 500,000
  units). That kfxgen makes this book is worked out (it has no such budget), not run; its
  `extract_blocks_from_html`, run by name outside calibre on the same `<div>`s without their
  "y"s, made its one paragraph. Without the "y"s, the `<div>`s past 100 levels are unwrapped
  first, as kfxgen unwraps them, and the search then costs too little to refuse.
- An inline element drawn as a block looks through everything below it for a picture, once
  for each such element round them (`_picture_spans_as_blocks`, kfxgen 987304d), as kfxgen
  does; then each paragraph it splits looks through its children for a block, and through
  what comes before its first picture for words (`_rename_by_display`). Each element looked
  at is charged a unit of the file's style text budget each time, and the white space the
  words look reads, so such elements nested deep round many elements are refused where
  kfxgen makes the book. Input: 100 `<span class="c">` (`.c { display: block }`) below a
  `<p>`, each but the first in a `<div>` in the one before, round 1,558 empty `<span>`s and a
  picture, through the extraction (1,557 convert, charged 499,857 of the 500,000 units).
  kfxgen's `extract_blocks_from_html` at 987304d and at 8402740, run by name outside calibre
  on the same markup under Python 3.13.18 (a resolver giving each element its class's CSS),
  made its one centred picture in 10.5 s. kfxgen resolves every element below the body there
  and looks below each such element; the port resolves and looks below only one that can be
  renamed: an `<img>`, an element whose tag `_draws_as_block` refuses whatever its display,
  one that is not a child of a `<p>`, `<div>` or `<blockquote>`, an `<a href>`, and an `<a>`
  that holds no element, are passed over before they are resolved. None of these is renamed, and every element renamed
  or moved (an initial moved into a box) is resolved before it is, so the fill behind each
  and its font size, worked out up the ancestors to the nearest one already answered, are
  the same when the walk asks. Spans drawn as blocks nested straight in each
  other cost little so (190 such round 2,533 empty spans convert).
- An inline element set `inline-block` at half the line's width or more looks through its
  siblings for words beside it, up to a line break or a block on each side, and through what
  each sibling holds (`_has_words_beside`, kfxgen cbdec7b), as kfxgen does. The port stops at
  the first word or picture (kfxgen joins all the words, then strips them, so the result is
  the same), and charges a unit of the file's style text budget for each sibling and each
  element below one looked at, and the white space it reads. Siblings are read by the wide
  element nearest on each side, so a paragraph of many costs units in proportion to them
  (the fixture `wide_inline_blocks` holds 300); wide elements nested in each other with
  no words read each level below once for each above it, so many such levels round many
  empty elements are refused where kfxgen makes the book. Only a wide element that is a child
  of a `<p>`, `<div>` or `<blockquote>` looks (kfxgen looks for each, and renames only
  those). Smallest input at the deepest nesting the reader allows: 252 nested
  `<div class="i">`s (`.i { display: inline; border-left: 1px solid }`, so none is walked as a
  span or ends the words beside) in a `<p>`, the `<p>` and each `<div>` but the last holding
  an empty `<span class="w">` (`.w { display: inline-block; width: 60% }`), and each `<div>`
  but the last 14 empty `<span>`s, through the renaming (13 charge 485,439 of the 500,000
  units). The same levels nested in `<span>`s cost little.
  A shallower nesting needs more empty elements at each level. An ordinary book does not
  reach it: it takes about 250 levels with no words, each holding a box 50 to 92% wide.
  That kfxgen makes this book is worked out (it has no such budget), not run.
- A picture not alone in a floated parent looks up through its ancestors for a floated element
  holding nothing else a reader sees (`_float_wrapper`, kfxgen 840c590), and at each looks
  through what is below it for words or a drawn element, as kfxgen does. The port stops each
  look at the first of either (kfxgen reads all the words, then looks for a drawn element, and
  ends with None on either, so the result is the same), and charges each element looked at a
  unit of the file's style text budget and each string read by its length. Only elements with
  no words or drawn element, which kfxgen also looks through again for every picture, cost
  much: empty wrappers nested `n` deep cost about `n²/2` units, so a picture under many of
  them is refused where kfxgen makes the book. Smallest input: a floated `<div>`, 996 empty
  `<div>`s in each other and a `<p>` holding a picture, walked from the `<p>` (995 levels
  charge 499,499 of the 500,000 units, 996 charge 500,499). That kfxgen makes this book is
  worked out (it has no such budget), not run. The same for flat empty siblings: in one `<div>`,
  N empty `<p/>` and then M paragraphs each holding a picture cost each picture N + 9 units
  (N + 11 for the first), about N × M in all. Smallest input: 4,991 empty `<p/>` then 100
  pictures (4,900 charge 490,902 of the 500,000 units; 5,000 charge past them and the file
  is refused). kfxgen converts it, worked out, not run. A book that `read_book` takes has plain
  wrappers past 100 levels unwrapped and at most `deckle_limits::MAX_DEPTH` levels, so each
  picture there costs at most about 33,000 units.
- The budgets of all a book's files also count together in each pass, and in the footnote
  scan: past 2,000,000 units (`deckle_limits::MAX_BOOK_TEXT_BUDGET`, 128,000,000 bytes) the
  book is refused at the charge that passes it (`Error::TooLarge`, "converting this book copies
  or reads more than 128000000 bytes of its text and styles"), where kfxgen, which shares the
  strings the port copies, makes the book. Smallest input: 20 files, each a link to an id of
  32,000 letters round 240 words in `<i>` (each word's run copies the target); 5 such files
  convert. The nine Gutenberg books charge at most 5,409 units in a pass.
- A pass that makes more than 150,000 blocks (`deckle_limits::MAX_BOOK_BLOCKS`), each cell of
  a native table counted as a block (the generator makes each like one; kfxgen's table is one
  block), is refused
  inside the file that passes it, at the first element its walk enters past the limit, or at
  the next picture or line of text of an `<svg>` (`Error::TooLarge`, "this book has more than
  150000 paragraphs and other blocks"); kfxgen makes the book, however long it takes. The walk
  counts the blocks it makes, so a book whose last blocks past the limit would be dropped
  later is refused too, and so is one whose file past the limit kfxgen fails on further in:
  kfxgen leaves that file out ("Spine item N parse failed") and makes the book. Each block
  costs about 6 KB while the KFX is made. Input: an `<svg>` of 499,900 `<image>`s (refused at
  698 MB in 9.5 s, release build); 149,900 `<p>x</p>` in 4 files convert; 400,000 one-word
  cells in tables of 20 columns are refused at 700 MB (149,900 convert). The nine Gutenberg
  books make at most 3,498 blocks and cells (pg98, as the converter counts them).
- A book whose generator makes more than 10,000 distinct styles (`deckle_limits::MAX_BOOK_STYLES`,
  one `$157` each, for paragraphs, runs, tables and boxes, and for pictures: each size,
  placing or float of a picture alone in its paragraph, each size of a picture among words)
  is refused (`GenerateError::TooLarge`, "this book has more than 10000 different styles of
  text and paragraphs"); kfxgen makes the book. Past the limit the generator makes no more
  styles, and the book is refused before the next paragraph; the pictures' styles past it are
  refused before they are made. A run of a style of its own costs about 10.6 KB at the peak, a
  plain one 3.5 KB. Inputs: 10,001 words each in a `<span>` of a colour and size of its own
  (9,900 convert); one paragraph of 10,001 words each in a language of its own; 149,000
  pictures each of a width of its own (1,205 MB converted before they were counted); 20,000
  pictures among words each of a width of its own. The fixtures make at most 133 styles
  (74 of text and paragraphs, 59 of pictures) and the nine Gutenberg books 49 (pg76, 3 of them
  pictures').
- A pass whose blocks hold more than 170,000 run units (`deckle_limits::MAX_BOOK_RUNS`: each
  entry of every `spans`, a table's cells included, counts 1, or `NOTE_MARKER_RUNS`, 3, when
  its flags hold `noteref`; each picture among words, a picture token in a `text` that holds
  more than that one picture, `INLINE_PICTURE_RUNS`, 2; and each distinct link target in them
  `LINK_TARGET_RUNS`, 1, once)
  is refused at the end of the file that passes it (`Error::TooLarge`, "this book has more
  styled parts and notes than the built-in converter takes"); kfxgen makes the book. Each run
  costs about 4.1 KB while the KFX is made, and about 1.5 KB more of each run of the
  paragraph being made, so the worst case is every run in one paragraph: 170,000 alternating
  `<i>` and `<b>` in one paragraph peak at 961 MB (240,000 at 1,354 MB, which the limit of
  250,000 before let through). A place a link leads to costs about 2.3 KB more, a note
  marker, whose note becomes a pop-up, about 8.6 KB. A marker whose target is not a footnote
  counts 3 too: the footnotes are found after the pass. A note marker whose text is one
  picture counts 4 (3, and 1 for its target), not the 6 a marker and a picture among words
  would: a picture alone in its text is not counted (42,500 such
  markers in one paragraph convert at 484 MB, measured by the review). Smallest inputs: 171 paragraphs of
  1,000 words in `<i>` (170 convert); 42,501 note markers each naming a note of its own in a
  footnote aside (42,500 convert); 85,001 pictures among words, 1,000 to a paragraph
  (85,000 convert; 400,000 peaked at 1,625 MB before they were counted). The nine Gutenberg
  books hold at most 1,410 units (pg76, as the converter counts them), 1/120 of the limit.
  Real books this refuses (worked out, not run): a study Bible whose 93,306 cross-reference
  links are marked `noteref` counts 279,918 units for its markers and one more for each verse
  they lead to (up to 31,102), about 311,000, 1.8 times the limit; the same links unmarked
  count 93,306 for the links, 31,102 for the verses they lead to and 31,102 for the verse
  numbers if each is a styled run, 155,510 (91% of the limit), and convert. An index or
  concordance of 200,000 links to 50,000 places counts 250,000 and is refused; one of 4 links
  a place fits up to 136,000 links to 34,000 places. A dictionary whose entries each hold a
  bold headword and an italic part of speech fits 85,000 entries (more are refused); with a
  cross-reference link to another entry each, 4 units an entry, 42,500. A book of 85,000
  pictures among words (formulas set as pictures, say) fits, and no more. The largest honest
  reference book worked out to fit: the unmarked study Bible above, at 155,510 units.
- An `<svg>`'s own ids go on each picture block it draws (`_emit_image_block`), twice a block;
  kfxgen copies them without a limit. The port charges the copies to the same budget before
  making them, so `<svg id="(1 MiB)">` with 200 `<image href="a"/>` stops the file
  (`Error::TooLarge`, "more than 32000000 bytes") where kfxgen writes 200 blocks.

## Files nested past 200 levels

kfxgen 3641f3d unwraps the plain wrappers (`<div>`, `<span>`, `<section>`, `<b>` and the like)
more than 100 levels deep in a spine file nested more than 200 levels deep, before its walk
(`_flatten_deep_nesting`); so does the port (`src/convert/blocks/nesting.rs`), in kfxgen's order,
changing the file's tree for good, as kfxgen does: the walk, a second pass and the footnote scan
read it unwrapped. `tests/it/deep_nesting.rs` checks the trees it leaves against kfxgen's
function run by name on 33 shapes, and the `deep_nesting` source against its recordings. It
differs:

- Calibre's parser keeps 256 levels of a file (`<html>` as 1) and drops everything after its
  deepest point: of `deep_nesting`'s 300-level file, kfxgen gets 254 `<div>`s, the last empty,
  and no `INNERWORD` or `AFTERWORD`. The port's reader reads a file as XML up to 256 levels;
  past that the XML parse refuses it and it is read as HTML, whose limit of 256 counts from
  `<html>`'s children, so 257 levels are read too. A deeper file is refused, which stops the
  book ("this file is nested more than 256 levels deep"): 256 and 257 levels convert, 258 is
  refused (`a_file_at_the_readers_limit_converts`). So a file of 258 levels or more is refused
  where kfxgen makes the book from what Calibre keeps (smallest input: 255 nested `<div>`s
  round a `<p>`), and a file of 257 levels converts whole where Calibre would drop its deepest
  element and all that follows it (inferred from the 300-level recording; not run).
- kfxgen's second pass (`keep_nav_listings`) builds a new Stylizer on the unwrapped tree. The
  book's own selectors reach it as Calibre's flattened classes, so they match as before, but
  Calibre's `html.css` is matched again: `table > tr` and `table[align="center"] > caption`
  can match a row or caption whose wrapper was unwrapped. The port keeps the styles it read.
  Smallest input: a book that gets a second pass, with
  `<table><div><tr><td>a</td></tr></div></table>` more than 100 levels down a file nested more
  than 200 deep. kfxgen's second pass gives the cell `valign` middle (`$633`); the port gives
  none (reasoned from the code; `_cell_valign` run by name). `_footnote_keys` reads only
  `display`, which no `html.css` rule sets by tree shape, so it agrees.
- Each element below the depth-100 ones costs a unit of the file's budget before it is looked
  at, and each unwrap the nodes it moves and the siblings it renumbers, and the text it moves.
  kfxgen moves the same nodes, unbudgeted. Smallest input: a chain of 131 wrappers unwrapped
  into a parent holding 3,754 comments (3,753 convert, charged 499,937 of the 500,000 units),
  where kfxgen makes the book. A file of 50,000 wrappers side by side past 100 levels costs
  150,784 units, and its time is linear; kfxgen's reads their parent once for each.

## Lists

kfxgen's list code (`src/convert/blocks/lists.rs`, at d43b54f):

- Python's int has no bound, so an `<ol start>` or `<li value>` of any length up to 4,300 digits
  is a number to kfxgen. The port reads it exactly within an i128. A typed marker past that, or
  a native list's `start`, an item's `value` or its number past an i64 (the model's integers),
  stops the file (`Error::Unsupported`, "list numbers too large"), where kfxgen writes the
  number. A number that is only read, never written (an item that spells out its own marker, a
  marker no text takes), changes nothing.
- To tell whether a list's items type their own markers, kfxgen joins each item's whole text,
  once for each list round the item. The port reads only the first characters it needs, and
  charges each node it reads to the file's style text budget, so lists nested deep whose items
  hold many elements and no text are refused where kfxgen makes the book.
- A nested list's box copies its items' texts and ids once more at each level (`_list_box`); the
  copies are charged to the same budget.

## Boxes

kfxgen's boxes (`src/convert/blocks/boxes.rs`, at d43b54f):

- A box copies its blocks' texts and ids once more at each level of nesting (`_make_box`, as
  `_list_box`); the copies are charged to the file's style text budget. 32 bordered `<div>`s
  nested round one paragraph of 999,806 characters (32 is the deepest the generator writes) stop
  the file (`Error::TooLarge`, "more than 32000000 bytes"); 999,805 characters convert. kfxgen
  writes the 32 nested boxes, each holding the
  paragraph's whole text (about 32 MB in its model). At 64 levels the limit is 499,838
  characters, at 128 levels 249,854.
- Each block a bordered, filled, sized or turned container looks at costs one unit of the same
  budget. A container that draws no box round its blocks (a width round no picture, a contents
  entry naming a block past the first) leaves them for each such container round it to look at
  again, so a file is refused where kfxgen makes the book only past 500,000 such looks (with the
  file's other charges).
- A block box, a table or a cell writes an infinite top or bottom padding, or an infinite
  border width, as 0 (`g6` in `table_styles.rs`, `apply_border`). kfxgen raises when it
  serializes the number (`abs()` of a str, `serialize_vlsint`) and fails the book. Smallest
  input: `<div style="border: 1px solid; font-size: 2em; padding-top: 1[308 zeros]em">` (an
  infinite top padding), or `border: 1[400 zeros]px solid black` on the `<div>`; kfxgen refuses
  the book (worked out from the code, not run), the port writes it with no such padding or
  border. A left or right padding is refused in the port, as in kfxgen (`quantize_milli`). A run
  of words refuses both since Task 7 (`a_bordered_run_of_an_infinite_width_is_a_model_error`),
  as kfxgen does (run on those books), so the two paths differ.

## Tables

kfxgen's native tables (`src/convert/blocks/tables.rs`, at d43b54f):

- A table holding an `<epub:switch>` anywhere in it stops the file (`Error::Unsupported`,
  "tables holding an epub:switch") when native tables are on. kfxgen's `_shown_tree` deep-copies
  such a table (or cell) to drop the switch's cases, then asks the style resolver whether each
  row, cell and caption of the copy is hidden, and `_is_nav_listing` whether it is a contents
  listing; calibre never styled the copies, and the copy's root has no `data-kfxgen-source`, so
  what kfxgen decides there is not known here. Smallest input: `<table><tr><td><epub:switch>
  <epub:case required-namespace="…">…</epub:case><epub:default>x</epub:default></epub:switch>
  </td></tr></table>`; kfxgen writes a native table (or rows, if its copy reads as hidden).
- Each cell of a table (`<td>` or `<th>` anywhere below the `<table>`, a nested table's cells
  too) is charged three units of the file's style text budget, counted from the tree before
  anything is resolved, on top of what reading the table charges (about one unit a cell of a
  word). The file stops (`Error::TooLarge`, "more than 32000000 bytes") for 166,667 cells or more
  before any cell is read, and for about
  125,000 cells of a word each once they are read (124,990 convert and 125,010 are refused, in
  rows of 10, measured). Smallest refused input: `<table><tbody>` with 12,500 rows
  of ten `<td>cell</td>`. kfxgen converts these tables. Its `_fostered_content` tests every element
  of the table against a list of the table, its row groups and its rows, so its work grows
  with rows times cells: about 1.6 billion comparisons for 125,000 cells in rows of 10 (worked
  out from the code, not run). A table inside a table already counted is not counted again:
  kfxgen reads each nested table's whole tree again when the rows path reaches it.
- Each paragraph a row holding a table writes (`_walk_split_row`) costs one unit of the file's
  style text budget, and again for each such row round it, which looks at it again (to mark it
  a row, and to make it bold in a header cell). Tables nested 62 deep in cells, the innermost
  cell holding 10,000 paragraphs, stop the file (`Error::TooLarge`, "more than 32000000 bytes");
  5,000 paragraphs convert (317,759
  units). kfxgen converts both.
- A `<col span="N">` repeats its width N times (up to 1,000) in the model's column widths. Each
  repeat is charged to the file's style text budget before it is made, so a table whose `<col>`
  spans add up to about a million widths stops the file (`Error::TooLarge`, "more than 32000000
  bytes"): 2,000 `<col span="1000">` are refused
  after about 1,000 of them. kfxgen writes the two million widths.

## The book's pictures and cover

The pictures and cover handed to the generator (`src/convert/images.rs`, at d43b54f). kfxgen
decodes, scales, blends and writes pictures with Qt through calibre; the port uses the `image`
crate.

- A picture kfxgen re-encodes (a GIF made a PNG, a CMYK JPEG made RGB, a picture over 1,920 px
  or 1 MiB) has kfxgen's format and size, not its bytes: the encoders and the scaling filter
  differ. A GIF's PNG is RGB here, drawn onto white (its clear pixels white, as kfxgen mixes
  its palette's clear colour with white), a palette PNG in kfxgen; a CMYK JPEG's colours may
  differ.
  A picture kept as it is keeps the EPUB's bytes in both.
- A PNG with transparent pixels (an alpha channel, or a tRNS chunk, on a picture that is not a
  palette) is drawn onto white with its pixels, colour type (RGB, or grey for a grey one), bit
  depth (8) and dimensions equal to kfxgen's, but not its bytes. kfxgen's are written by libpng
  through Qt at zlib level 9, the port's by `image`'s encoder; matching them would need a deflate
  that gives zlib's bytes and libpng's choice of row filters. kfxgen's also carry a pHYs chunk
  and the port's do not: it is Qt's default of 3,937 pixels a metre (100 dpi), the same on
  every picture Qt wrote, not a resolution taken from the book (no recorded source PNG has a
  pHYs), and neither generator reads it, so it is left out. The KFX then differs in those
  pictures only (`transparent_pngs` is compared with kfxgen's pictures swapped in). A palette
  PNG is drawn onto white in its palette, and its bytes are kfxgen's. A drawn picture over
  1,920 px is fitted from the drawn pixels, which is what kfxgen's fitting decodes from the PNG
  it writes, without the port writing it whole first. Smallest input: `transparent_pngs`'s
  `rgba.png`, 16 × 12.
- A drawn picture within 1,920 px is written whole at the encoder's best level, as kfxgen
  writes its own at a high one (each of the 12 drawn PNGs recorded from kfxgen marks zlib level
  7 to 9 in its zlib header). It costs time an opaque picture kept as it is does not: 1.7 s in
  a release build (load 10 to 23) for a 1,920 × 1,920 grey picture of 1-bit noise with a
  clear colour, against 2 ms for the same picture with none. The level is kept: whether the
  drawn PNG is over 1 MiB, and so re-encoded, depends on it, as it does in kfxgen.
- A re-encoded PNG with no alpha is the smaller of the PNG and a JPEG at quality 85 in both, but
  the sizes being compared are each encoder's, so the format chosen can differ. kfxgen also
  tries a palette PNG for a palette source, which the port does not. So whether a picture
  re-encoded for its bytes comes out smaller than it was, and is kept, can differ too. Smallest
  input: a PNG over 1,920 px with no alpha (`pictures_more`'s `wide.png` comes out a PNG in
  both).
- Which pictures decode is `image`'s answer, not Qt's: a picture neither can read is left out
  with a warning in both, but Qt fills in a JPEG cut short and the port may not, and the two
  disagree on other damaged files. A PNG with a chunk after its picture data that runs past
  the end of the file is left out by kfxgen (libpng reads to IEND and fails) and kept here as
  it is, transparency and all, as its chunks don't parse (recorded once on a 4 × 2 palette PNG
  with a clear colour whose IEND is replaced by a `tEXt` stating 1,000 bytes over 5; the same
  shape, 2 × 1 with another palette, is `past_end_palette.png` in
  `damaged_transparent_pngs_are_kept_drawn_or_left_out`, its kfxgen outcome worked out from that
  recording). A PNG
  with an alpha channel cut inside IEND's CRC is likely left out by kfxgen too (worked out
  from libpng, not run) and is drawn onto white here. A palette one with a clear colour so cut
  is read in both: kfxgen writes its chunks again, IEND whole (`transparent_pngs`'s
  `palette_cut.png`). A palette PNG whose PLTE length is not a multiple of 3 is left out
  before it is decoded, as kfxgen leaves it out (libpng refuses it; worked out, not run). A
  palette PNG with a
  clear colour and a second PLTE after its picture data (4 bytes) is kept here, its palette
  drawn onto white: the rewrite, kfxgen's, makes every PLTE the first one mixed, and the
  decode that follows reads the file. libpng refuses a second PLTE, so kfxgen likely leaves it
  out (worked out, not run).
- A PNG's iCCP, zTXt and iTXt chunks, whose bodies are compressed, are taken out of the copy
  the port decodes when they stand between IHDR, the first chunk, and the first IDAT, the only
  place the decoder inflates a profile; anywhere else the decoder refuses the file (before
  IHDR, between IDATs, as libpng does) or does not inflate them (after the picture data, a
  second iCCP), so they are left in and which pictures decode does not change. The copy is
  not charged: it is no larger than the file and held only while the picture is decoded.
  Before, an iCCP of about 1 MB whose profile inflates to 1 GiB made reading one such
  picture allocate about 1.1 GB, outside the picture limits
  (`a_png_profile_inflating_to_1_gib_is_not_inflated`, with its first two pictures:
  2,230,491,173 bytes allocated and a 2.17 GB peak before; 7,358,535 bytes and a 28 MB peak
  after). The pixels do not depend on them. A picture kept as it is, or a palette one whose
  chunks are written again, keeps its profile in both. A picture the port draws onto white,
  fits or re-encodes carries no profile, as before. Whether Qt carries a profile into the
  picture kfxgen draws is not known: no recorded picture, source or kfxgen's, has one.
- A picture whose header states more than 100 megapixels (`deckle_limits::MAX_IMAGE_PIXELS`),
  or that needs more than `image`'s 512 MiB to decode, refuses the book (`Error::TooLarge`)
  before it is decoded. calibre lets Qt allocate up to 1,024 MB for a picture
  (`set_image_allocation_limit`), so kfxgen scales one of up to about 268 megapixels at 4
  bytes a pixel and leaves out a larger one (worked out from the code, not run). Smallest
  input: a PNG whose header says 10,001 × 10,000. A GIF counts the larger of its screen and
  its first frame, which `image` decodes at the frame's own size: a GIF of a 1 × 1 screen
  whose frame says 11,000 × 10,000 is refused too. A 16-bit PNG also counts the 8-bit copy
  drawing it onto white makes (3 bytes a pixel) against the 512 MiB, so 16-bit RGBA refuses
  the book from about 48.8 megapixels (8 + 3 bytes a pixel; 67.1 before), 16-bit RGB from
  59.7. A PNG within these limits whose header states more pixel bytes than 1,032 for each
  byte of its IDAT chunks (deflate makes no more) is left out as undecodable before anything is
  allocated; kfxgen leaves it out too (worked out from libpng, not run).
- A JPEG over about 48.8 megapixels refuses the book (`Error::TooLarge`) before it is decoded.
  zune-jpeg keeps 2-byte coefficient planes for up to 4 components outside `image`'s 512 MiB
  allocation limit (a progressive JPEG, or a first scan naming fewer components than the
  frame: a 200-byte progressive 10,000 × 10,000 file reached 900 MB), so 8 bytes a pixel are
  taken off that limit for every JPEG. With 3 bytes a pixel of RGB output (a CMYK JPEG is
  decoded to RGB too), 11 × pixels must stay within 536,870,912 bytes: 48,806,446 pixels at
  most. A grey JPEG (1 byte a pixel out, 9 in all) may have 59,652,323. kfxgen converts these.
  Smallest input: a baseline RGB JPEG of 7,000 × 7,000 (49 megapixels; worked out, not run).
- The pictures a book decodes may state 10 gigapixels together
  (`deckle_limits::MAX_BOOK_IMAGE_PIXELS`), counted from each header before its decode, every
  decode counted: a GIF, a CMYK JPEG, and a PNG with an alpha channel or a tRNS, twice (a PNG
  drawn onto white and fitted, once). The picture that passes it refuses the book
  (`Error::TooLarge`). kfxgen has no such limit. Smallest input: 101 pictures whose headers
  each say 10,000 × 10,000 (the 101st is refused). A book just under it (100 pictures of
  10,000 × 10,000) took 29 s in a release build for RGB JPEGs and 9.5 s for grey PNGs.
- The pictures a book keeps, as they go into the KFX (its cover too), may come to 256 MiB
  together (`deckle_limits::MAX_BOOK_IMAGE_BYTES`); the picture that passes it refuses the
  book (`Error::TooLarge`, "<href>: this book's pictures come to more than 256 MiB together").
  kfxgen has no such limit. Smallest input: 257 JPEGs of 1 MiB (one pixel each, padded with
  comments, so kept as they are; the 257th is refused). The nine Gutenberg books keep at most
  26 MB (pg86).
- An SVG file of the manifest, and an `<svg>` drawn only with shapes in a spine page (not in
  another `<svg>`, in a page that is not itself an SVG), refuse the book (`Error::Unsupported`,
  "SVG pictures"), even where no text shows it. kfxgen draws them with Qt. Since 3b4340d it
  draws a manifest SVG after the chapters, each side no larger than the largest em size the
  chapters' picture tokens show it at (`_drawn_picture_px`, 53.3 px to the em, rounded up),
  unless a token shows it unsized or in another unit; that bound is not ported, as the port
  draws no SVG. The port refuses SVGs before the chapters, where kfxgen draws them after, so
  a book with an SVG whose chapters the port also refuses (math, which kfxgen draws, say) is
  refused here for the SVG, where kfxgen's order would refuse it for the chapters.
- When several manifest pictures have "cover" in their id or href and the book names no other
  cover, the port takes the first by href. calibre's manifest is a set, so which one kfxgen
  takes varies from run to run.

## The book's fonts

`convert::font_table` (`font_table.py`) differs here:

- A WOFF2 that is tried refuses the book (`Error::Unsupported`, "WOFF2 fonts"): every `src`
  before it failed, including a damaged WOFF2 kfxgen would skip in favour of a later `url()`.
  fontTools rebuilds a WOFF2's glyph tables with its own compiler, which the port does not
  have, so it cannot tell a good WOFF2 from a damaged one. A WOFF2 over 50 MiB, or given after
  a `src` that is chosen, is skipped as in kfxgen. Smallest input:
  `src: url(bad.woff2), url(good.woff)`, where kfxgen would embed `good.woff` (read, not run:
  kfxgen's WOFF2 path needs brotli).
- The fonts a book embeds may come to 256 MiB together: a WOFF is charged the declared size of
  its tables before it is inflated (whether or not it is then embedded), a TTF/OTF its size
  before it is kept. Each file is charged once, however many rules or hrefs name it (rules
  naming one href still give one face, and hrefs finding one file by its file name give a face
  each, sharing its bytes, as in kfxgen). The font that passes it refuses the book
  (`Error::TooLarge`). kfxgen has no such limit; calibre holds every file in memory. Smallest
  input: six TTFs of 50 MiB (the sixth is refused); a 1 MB EPUB of twenty deflated ones held
  1,000 MiB as faces before. Five WOFFs of 65,535 entries each inflating 49.8 MB, the most a
  WOFF may ask for, took 3.3 s in a debug build before the sixth was refused.
- A WOFF is unpacked to the bytes fontTools 4.60.1 writes, compared on the `fonts_woff` model
  and on WOFFs made in the tests; the version calibre bundles was not read.
- When two manifest files share a file name and a `src` names neither by href, the port takes
  the last in the OPF. calibre's manifest is a set, so which one kfxgen takes varies from run
  to run.
- A font family is lower-cased by the Rust toolchain's Unicode version (17.0 for rustc 1.99),
  not Python's (16.0 for 3.14). The 28 code points Unicode 17 gave lower-case forms (U+A7CE,
  U+A7D2, U+A7D4, U+16EA0–U+16EB8) are lower-cased by Rust and left as they are by Python, so a
  family holding one gets another `css_family` and name hash than in kfxgen. Smallest input:
  `font-family: "\16EA0 x"`.
- `KFXGEN_MAX_FONT_BYTES` is not read; the cap is its default, 50 MiB. kfxgen's warnings for a
  skipped face are not reported, "Skipping @font-face rule with no font-family" (182f4df)
  among them.

## Added files of one name

kfxgen puts the files Calibre added to the spine (`_spine_in_order`) in the order of the first
contents entry naming each one's file name, then by file name, with a stable sort. Two added
files of one file name in different folders sort alike whether or not an entry names that
name, so kfxgen keeps Calibre's set order for them, which changes from run to run, and with it
which of two spellings up to letter case or percent-encoding it keeps. Names are compared
decoded, a bad sequence decoded as U+FFFD, so `%FF%FE.xhtml` and `%C0%80.xhtml` are one name
too. The port (`src/convert/toc.rs`) sorts them by href, and of two such spellings keeps the
first by href. Smallest input: a page
linking to `A/x.xhtml` and `B/x.xhtml`, neither in the OPF's spine, with or without a contents
entry naming `A/x.xhtml`; the port gives `A/x.xhtml` first every time.

## Note and link keys under a long path

`_note_pair_ids`, `_book_link_targets` and `_footnote_keys` (`src/convert/notes.rs`) make a
key holding the file's path for each id or link they keep, and read the path again for each
link they resolve. The port charges each key made, and each path read, to the file's style
text budget, as the anchor keys are; the budget counts whole 64-byte units per charge, so keys
under 64 bytes cost nothing and the book's node limit bounds the rest. Measured: 5 files of
95,000 noteref links each held about 720 bytes a link (peak 761 MB, 6.3 s in a debug build). For
example, a file at a path of 2,000 characters with 40,000 note markers linking to notes that
link back stops the conversion (`Error::TooLarge`, "more than 32000000 bytes") where kfxgen
makes the book; at a path of 100 characters it converts.

## Headings a contents page repeats

When kfxgen rebuilds the book's contents page (`_rebuild_contents_page`), each heading on the
page that is also a link the page gives more than once becomes a line of its own, a copy of
that entry's line: its title and, for a place in a chapter, its key. A heading matches an
entry when their words agree after `_normalize_title`, which joins runs of white space and
strips punctuation from both ends, so a short heading can match a very long title, or a short
title with a very long key (`<file>#<id>` from the contents' own link), and these are copied
once for each such heading (kfxgen shares the strings; the port copies them). The port
(`src/convert/contents_page.rs`) counts the bytes of the titles and keys these lines copy
before it makes them, and past 16,777,216 bytes (`MAX_CONTENT_FILE_BYTES`, the size a content
file may have) stops the conversion (`Error::TooLarge`, "the contents page repeats more than
16777216 bytes of contents entry titles and keys") where kfxgen makes the book. A heading in a
real book is about as long as the title it repeats, the page's headings are in one file under
that size, and a key is a file name and an id, so only a crafted title or link reaches the
limit. Smallest inputs: a contents entry titled `"!" * 2_000_000 + "A"`, or a second entry
titled "A" in the section of the entry before it (a place) linking to an id of 2,000,001
characters, and a "Contents" page of a heading "Contents" and nine headings "A", each a link:
nine copies, over 18,000,000 bytes, are refused; with eight headings the page is made.

## Titles and keys chapters repeat

Three more steps copy a string kfxgen gives several chapters or entries
(`src/convert/assemble.rs`, `src/convert/chapters.rs`). Each counts the bytes it is about to
copy and, past 16,777,216 bytes (`MAX_CONTENT_FILE_BYTES`) in the book, stops the conversion
(`Error::TooLarge`, "the contents repeat more than 16777216 bytes of titles and keys") where
kfxgen makes the book. The two assembly copies share one count; the split and the contents
page's count above each have their own, so together they hold at most three times that.

- **Contents entries on one block.** A contents entry landing on the block of the entry before
  it gets that entry's key in the chapter's `sub_entries`; kfxgen's entries share the one
  string, the port copies it for each. Smallest input: one page, an entry naming it, an entry
  naming an id of 100,000 letters no block has (it snaps to the page's last block), and 168
  entries naming other missing ids, each snapping to the same block; with 167 the book
  converts.
- **Pages that keep a dropped contents listing.** Each contents entry that makes a page of no
  blocks keeping a listing gets the listing's keys (`_listing_keys`, `"<file>#<id>"` for each
  id). Since kfxgen `fc578fd` the pages keeping one listing share one list of its keys; the
  port makes them for each page and counts them, so it refuses this book where kfxgen makes
  it. Each key counts its bytes and 48 more, so many short keys count too. Smallest input: a
  page with a `<div class="toc">` of 5,000 `<a id>` and 112 entries titled "Copyright", naming
  its first id and the page by turns (56 such pages, 303,890 bytes counted each); with 110
  entries (55 pages) the book converts.
- **A chapter cut where the writing mode changes.** Each part after the first gets the
  chapter's title (`_split_by_writing_mode`); kfxgen's parts share it. Smallest input: 19
  files alternately horizontal and vertical and two entries, the first titled with 1,000,000
  letters (17 copies); 18 files convert.

## Warnings

`convert` returns the warnings kfxgen logs (`Converted::warnings`, `src/convert/mod.rs`); no
oracle records kfxgen's log, so they were compared with the pinned Python by reading. They
differ from it here:

- A `repr` in kfxgen's text (`{entry['title']!r}`, `{href!r}`) is written as Rust's `{:?}`:
  double quotes, and Rust's escapes.
- "Spine item N parse failed (href): …" ends with the Python exception's name and what raises
  it, in the port's words (`Raised`), where kfxgen prints the exception's own message.
- When kfxgen reads the book a second time to keep its contents listings, it logs the first
  pass's warnings too, then drops what that pass made; the port keeps the second pass's only,
  and the first pass's for a file it unwrapped ("Files nested past 200 levels"), since the
  unwrapping lasts and the second pass finds nothing more to unwrap.
- Calibre's reader leaving a spine item out because it is no document (a stylesheet or a
  picture listed in the spine) is said in the port's words, not Calibre's. A spine `idref`
  naming no manifest item is dropped without a warning.
- A CMYK JPEG or a transparent PNG kept as it is because it can't be decoded says "it can't be
  decoded", where kfxgen prints calibre's message.
- The warning "Skipping the cover …: it can't be decoded" comes before the warnings "Skipping
  image …: it can't be decoded" of the body pictures. `optimize_images` (`image_optimize.py`)
  checks the body pictures first and the cover after them, so kfxgen warns about the cover
  last. Smallest input: a cover that is a truncated JPEG and one body picture that is a
  truncated JPEG; the port lists the cover's warning first (worked out from the code, not
  run). The same warnings are returned; only their order differs.
- The read-aloud narration is looked for in the OPF Calibre reads (the container's first);
  kfxgen reads every OPF the container names.
- kfxgen's `log.info` lines and the font table's messages about skipped faces (one with no
  font-family too, 182f4df) are not returned.
- The warnings are bounded where kfxgen logs every one in full: a title, file name or link
  from the book is cut at 200 characters (`MAX_WARNING_CHARS`), ending "…", and past 999
  warnings the 1,000th line (`MAX_WARNINGS`) only counts the rest ("and N more warnings").
  Smallest input: a contents entry with a title of 201 characters naming a manifest document
  left out of the spine (Calibre not run on it). Without the bounds a 20 MB NCX of such
  entries gave 20 MB of warnings (`warnings_are_bounded_in_number_and_length`,
  `tests/it/convert_book.rs`), 70 MB when the titles are combining marks, which `{:?}` writes
  escaped. The 200 characters are counted before that escaping, so a kept line can reach about
  1.8 KB. When the first pass of chapters gives more than 999 warnings and a second pass runs,
  the first pass's warnings for unwrapped files past the cap are lost with its count, not
  carried on.
- kfxgen has logged its warnings by the time it raises. `convert_into` keeps those said
  before an error in the caller's list, but for the pictures' warnings when the pictures
  themselves are refused; `convert` drops them all with the error.

## Time for one book

kfxgen runs as long as a book takes. The port stops a conversion once it has run
`deckle_limits::MAX_CONVERT_SECONDS` (300 seconds) and refuses the book (`TimedOut` in
`book::Error`, `convert::Error` and `GenerateError`: "this book took too long to convert"),
where kfxgen would finish it. The deadline belongs to the thread that converts
(`src/cancel.rs`), and the loops a book controls check it: each file read and styled, each
64 bytes of a file read as HTML and each pass over it before, the selector matching, each
element of the search for blocks drawn inline (`inline_blocks_as_spans`) and of the block and
inline walks, the note and link scans, each picture, each font, and each block and piece of
text the generator writes. A deadline set inside another keeps the earlier of the two, and a
stop seen inside ends the outer run too, when the outer has a deadline. Smallest known input: about 180 PNGs of
1,920 × 1,920 pixels of 1-bit noise with a clear colour, each drawn onto white and written
whole at the encoder's best level in 1.7 s (release build; worked out from the time of one,
not run). The nine Gutenberg books convert in 2.7 s together.

No check divides one picture's decode, drawing and encoding (1.63 s for the picture above,
0.25 s for one of 100 megapixels fitted to 1,920 pixels), `roxmltree`'s parse of one XML file
(1.0 s for a 31 MiB file of 256-attribute tags, with the tree built from it, when the file
limit was 32 MiB), the generator's work on one block (0.80 s for one paragraph of 30 MB of text,
then), or the KFX written and read
back at the end (0.43 s for 240,000 paragraphs; 1.2 to 1.5 s for 480,000 in 8 files, a book
the write then refuses as holding too many values), so a conversion can run that long past
its deadline. The longest is the picture: a conversion stops at most about 1.7 s after its
deadline, about 300 s plus 1.7 s in all (release build, measured).

## Math written as its text

kfxgen draws each MathML `<math>` as an image. The port refuses a book holding one
(`Error::Unsupported`, "math"), as before. With `ConvertOptions::unsupported_as_text` on (the
app turns it on when Kindle Previewer is missing) the book converts and each `<math>` is
written as its text: its `alttext` attribute, trimmed, or without one its own text with
whitespace collapsed to single spaces. That own text leaves out each `<annotation>` and
`<annotation-xml>` (in MathML's namespace or none), another form of the formula such as the TeX
source pandoc writes, so a formula is written once. A fraction, power, index or root keeps
its shape in plain characters, `1/2`, `c^2`, `x_1`, `x_i^2`, `√(x)` and `√[3](x)`, with a part
longer than one number or name in brackets (`(a+b)/2`, `e^(-x)`); one with the wrong number of
parts, and every part past 32 levels deep, is its plain text. The text is an ordinary run of the
paragraph around it, charged to the file's text budget like any text, and a `<math>` drawn as
a block is a line of its paragraph as other inline blocks are. A `<math>` that is not shown
writes nothing, and a block holding one is no longer refused. One warning per book says how
many were written so: "math written as its text in N places: the built-in converter can't
draw math yet" ("1 place" for one). With the switch off nothing changes.

## `data:` pictures written as their alt text

kfxgen embeds a picture whose source is a `data:` address. The port refuses a book holding one
(`Error::Unsupported`, "pictures embedded as data: URIs"), as before. With
`ConvertOptions::unsupported_as_text` on, an `<img>` with a `data:` source is written as its
`alt` text instead (nothing when it has none; one standing alone as a block becomes its own
paragraph of that text, or no block), charged to the file's text budget like any text;
the source is not copied. An SVG `<image>` or a CSS background picture with a `data:` address
is refused still, with the switch on or off, under its own name ("pictures embedded as data:
URIs in SVG or CSS"), so a book refused for one is not converted a second time with the switch
on. One warning per book says how many `<img>`s were written so: "pictures with data:
addresses written as their alt text in N places" ("1 place" for one). A file left out of the
book (kfxgen raises on it) counts nothing in this warning or the math one. With the switch off
nothing changes.
