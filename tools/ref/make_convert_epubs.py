# SPDX-License-Identifier: GPL-3.0-only
"""Build the small sources for the converter's dumps: python3 make_convert_epubs.py OUT_DIR

Run with kfxgen's Python (Pillow and fontTools). Writes, into OUT_DIR (fixtures/kfxgen/sources),
each a few kilobytes of hand-written markup, named for what it holds:

- text_edges.epub: text where Python and Rust differ (plan Review Focus 3): a paragraph of only
  no-break spaces, U+001C in text (in a file of its own, as XML refuses it), a tab in <pre>,
  a literal U+2028, astral characters before a link; shifts inside shifts (<sup> in <sup>,
  <sub> in a raised span), a not-bold span in bold text and in a heading, <sub>,
  line-through by <s>, <del> and CSS.
- preformatted.epub: preformatted text whose edges kfxgen trims on the right only (#202): a
  <pre> opening on a blank line, a white-space: pre paragraph opening on a line break, a line
  break after a picture in <pre>; and a floated picture among the words of a <pre>, which
  kfxgen does not wrap in a frame.
- block_edges.epub: <pre> with spaces, tabs and blank lines; hidden elements (the hidden
  attribute, display: none, a hidden span in a paragraph); an <epub:switch> with a case and a
  default; page breaks before and after; clear after a float; a comment inside a paragraph,
  and one between paragraphs.
- tables_more.epub: a table on the rows path (a hidden row, text loose in a row group); a
  notes table (two cells a row, markers in the first, every row linked from the text); a row
  holding a table (split); a caption; colspan and rowspan; cells of paragraphs.
- pictures_more.epub: a GIF, a CMYK JPEG, a 2,400 px PNG of one flat grey, an <svg> wrapping
  an <image>, and a page drawn by a CSS background picture. No SVG file, no SVG of shapes.
- fonts_woff.epub: one WOFF 1 face, Liberation Serif (from fixtures/kfxgen/sources/fonts.epub,
  licence beside it as LiberationSerif-OFL.txt) cut to the glyphs the book uses. No WOFF 2.
- package_more.epub: landmarks from the OPF guide only, an NCX pageList, four dates (a full
  one padded with white space first, an empty one, one in words, a year alone), a publisher,
  a contents page listing in a class="toc" block, and a dedication.
- listing_rerun.epub: a contents listing (class="toc") on an opening page that also holds the
  title and a byline, no chapter titled Contents and no heading-sized page with the listing,
  so kfxgen gets no Contents page and converts the book again keeping the listing
  (_listing_without_contents, the second pass with keep_nav_listings).
- marks.epub: link colours (a:link, a class's a:visited, a bare a:visited, a link's own style
  colour, a link with no href) in a horizontal file of a vertical Japanese book, and a
  vertical-rl file with a horizontal block, vertical text again inside it.

One for each kfxgen commit from ad38ec8 to 3641f3d that changes what it makes:

- inline_blocks.epub (62ea586): <div>, <p> and <h3> set display: inline or inline-block,
  straight under <body> (the text-into-<body> branch) and inside a <div>, a list item and a
  cell; ones kept as blocks: holding a <p> or a <span> set display: block, holding only a <br>
  or a no-break space, with a side margin (left or right alone), a border, side padding (left
  or right alone) or a width, an inline-block set left in a centred blockquote; one with a fill,
  its words in a colour near it.
- span_margins.epub (6b1512e): spans' left and right margins in em, px and nested; opening a
  paragraph (to its indent, negative ones held in its margin), a heading, a list item, a cell;
  of their own size; floated; a link's; opening a line after an empty one.
- contents_under_entries.epub (dc001b1): a contents heading whose NCX children are headings
  over tables of links, in its own file.
- transparent_pngs.epub (2c1e339): a palette PNG with a clear and a half-clear colour, an RGBA
  and a grey-and-alpha PNG with clear pixels, a grey PNG with a tRNS colour, an RGBA PNG whose
  alpha is all 255; palettes with no tRNS, an all-opaque one, one longer than the palette,
  wrong CRCs, IEND cut short, bytes after IEND; every alpha over three colours and over grey,
  the 24 where Qt's rounding parts from round(); RGB with a tRNS colour, 16-bit RGBA and grey
  and alpha, Adam7, an IDAT that does not inflate, an APNG, and a clear cover picture.
- cell_trailing_id.epub (6fe3d9e): an id after a rule at a table cell's end, rules and a
  space after the table, a cell holding only a rule and an id, links to both ids from another
  file.
- unreadable_values.epub (b6d1fa5): one file per value kfxgen ad38ec8 raised on or read as
  infinite, each in a place it is read (see unreadable_values()).
- deep_nesting.epub (3641f3d): a file of 201 nested <div>s (one at 150 set centred and italic,
  with an id a later file links to; one at 160 bordered; at 100, beside the chain, wrappers
  with a margin, a fill, display: none, words of their own, and a list) and one of 300
  (calibre keeps about 256 levels).

And for kfxgen 3b4340d:

- pictures_ex.epub (3b4340d): PNGs sized and shifted in ex among words, as a block (`10EX`),
  by a width attribute, with a negative width, and as a block in a vertical-rl page.

And for kfxgen 1bf329c:

- table_spacing.epub (1bf329c): kfxgen's 26 table cases of border-collapse, border-spacing
  and cellspacing (its integration test's page and stylesheet), with `rules="all"`, a spacing
  of 1.23456789em, 1e307px and Unicode digits, `cellspacing="10000000"` and U+0661, and an
  em space between two lengths.

And for kfxgen 987304d:

- block_span_pictures.epub (987304d): pictures in spans drawn as blocks inside a paragraph,
  which kfxgen splits round them: words on both sides, a raised initial, a drop cap, a
  paragraph opening with the picture, a linked and a floated span left whole, a blockquote.

And for kfxgen 840c590:

- wrapper_floats.epub (840c590): a picture floated with a floated wrapper further up: Euclid's
  wrapper round an empty paragraph, one round a non-breaking space, one holding words, one
  holding two pictures, and the first again in a link.

And for kfxgen cbdec7b:

- inline_borders.epub (cbdec7b): borders and the padding inside them on words in a sentence.
- wide_inline_blocks.epub (cbdec7b): inline-blocks half the line wide or more, each a block
  of its own: code lines, a floated initial moved into the first line, words beside a line,
  a vertical-rl page that keeps them inline, 300 sibling inline-blocks in one paragraph;
  its first page lists the others, so kfxgen converts it again with the listing kept.

And for kfxgen f76bcee:

- notes_toc_nested.epub, notes_toc_flat.epub (f76bcee): a notes file headed "Notes" past the
  last contents entry kept, which the NCX names only at its first note, as "Endnotes": with
  "Note 2" nested under that entry, "Endnotes" names the file; alone, the heading does.

No <math> anywhere. Fixed zip dates and fonts saved without a new timestamp: the same script
with the same Pillow and fontTools makes the same bytes.
"""

import io
import struct
import sys
import zipfile
import zlib
from pathlib import Path

XHTML_NS = "http://www.w3.org/1999/xhtml"
EPUB_NS = "http://www.idpf.org/2007/ops"
CONTAINER = (
    '<?xml version="1.0"?><container version="1.0" '
    'xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles>'
    '<rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>'
    "</rootfiles></container>"
)
SOURCES = Path(__file__).resolve().parents[2] / "fixtures" / "kfxgen" / "sources"
CSS = "p { margin: 0; text-indent: 1em }\nh1 { text-align: center }\n"


def png(w, h, rgb=None, grey=None):
    """A PNG of one flat colour (or one grey, a byte a pixel)."""
    pixel = bytes([grey]) if grey is not None else bytes(rgb)
    return png_rows(w, h, 0 if grey is not None else 2, [pixel * w] * h)


def png_chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)


def png_rows(w, h, colour_type, rows, chunks=(), depth=8, interlace=0, after=()):
    """A PNG of `depth`-bit samples: `rows` the bytes of each row (each Adam7 pass's rows in
    turn when `interlace`), `chunks` ((type, body), ...) between IHDR and IDAT (PLTE, tRNS),
    `after` between IDAT and IEND."""
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, colour_type, 0, 0, interlace))
        + b"".join(png_chunk(t, d) for t, d in chunks)
        + png_chunk(b"IDAT", zlib.compress(b"".join(b"\x00" + row for row in rows), 9))
        + b"".join(png_chunk(t, d) for t, d in after)
        + png_chunk(b"IEND", b"")
    )


def adam7_rows(w, h, pixel):
    """The rows of a `w` × `h` picture interlaced by Adam7, pass by pass; `pixel(x, y)` the
    bytes of each pixel. A pass with no column or no row has no rows."""
    passes = ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2),
              (0, 1, 1, 2))
    rows = []
    for x0, y0, dx, dy in passes:
        xs = range(x0, w, dx)
        if xs:
            rows += [b"".join(pixel(x, y) for x in xs) for y in range(y0, h, dy)]
    return rows


def with_bad_crc(data, kind):
    """`data` with the CRC of its first `kind` chunk wrong."""
    at = data.index(kind)
    end = at + 4 + struct.unpack(">I", data[at - 4 : at])[0]
    return data[:end] + bytes(b ^ 0xFF for b in data[end : end + 4]) + data[end + 4 :]


def page(title, body, css="style.css", lang=None, body_attrs=""):
    link = f'<link rel="stylesheet" type="text/css" href="{css}"/>' if css else ""
    lang = f' xml:lang="{lang}" lang="{lang}"' if lang else ""
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        f'<html xmlns="{XHTML_NS}" xmlns:epub="{EPUB_NS}"{lang}>'
        f"<head><title>{title}</title>{link}</head>\n"
        f"<body{body_attrs}>\n{body}\n</body>\n</html>\n"
    )


def ncx(title, points, extra="", navmap=None):
    """An NCX of ``points`` ((label, src), in order, all at the top level), or of ``navmap``,
    the navMap's own navPoints, when given."""
    nav = navmap if navmap is not None else "".join(
        f'<navPoint id="n{i}" playOrder="{i}"><navLabel><text>{label}</text></navLabel>'
        f'<content src="{src}"/></navPoint>'
        for i, (label, src) in enumerate(points, 1)
    )
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/>'
        f"<docTitle><text>{title}</text></docTitle><navMap>{nav}</navMap>{extra}</ncx>\n"
    )


MEDIA = {
    "xhtml": "application/xhtml+xml",
    "css": "text/css",
    "png": "image/png",
    "gif": "image/gif",
    "jpg": "image/jpeg",
    "woff": "application/font-woff",
}


def book(out, name, title, pages, files=(), lang="en", metadata="", guide="", ncx_extra="",
         spine_attrs="", css=CSS, navmap=None):
    """Write ``out/name.epub``, an EPUB 2: ``pages`` ((id, label or None, xhtml), in spine
    order; a label puts it in the NCX), ``files`` ((name, bytes), in the manifest only);
    ``navmap``, the NCX's navPoints in place of the labels'."""
    items = [("style.css", css)] + [(f"{pid}.xhtml", text) for pid, _, text in pages]
    items += list(files)
    manifest = "\n".join(
        ['<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>']
        + [
            f'<item id="i{n}" href="{fname}" media-type="{MEDIA[fname.rpartition(".")[2]]}"/>'
            for n, (fname, _) in enumerate(items)
        ]
    )
    spine = "".join(f'<itemref idref="i{n}"/>' for n in range(1, len(pages) + 1))
    opf = f"""<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
<dc:identifier id="id">urn:uuid:00000000-0000-4000-8000-{sum(map(ord, title)):012d}</dc:identifier>
<dc:title>{title}</dc:title><dc:creator opf:role="aut">Fixture Author</dc:creator>
<dc:language>{lang}</dc:language>{metadata}
</metadata>
<manifest>
{manifest}
</manifest>
<spine toc="ncx"{spine_attrs}>{spine}</spine>
{guide}
</package>
"""
    points = [(label, f"{pid}.xhtml") for pid, label, _ in pages if label]
    with zipfile.ZipFile(out / f"{name}.epub", "w") as zf:

        def write(fname, data, method=zipfile.ZIP_DEFLATED):
            info = zipfile.ZipInfo(fname, date_time=(2026, 11, 14, 0, 0, 0))
            info.compress_type = method
            zf.writestr(info, data)

        write("mimetype", "application/epub+zip", zipfile.ZIP_STORED)
        write("META-INF/container.xml", CONTAINER)
        write("OEBPS/content.opf", opf)
        write("OEBPS/toc.ncx", ncx(title, points, ncx_extra, navmap))
        for fname, data in items:
            write(f"OEBPS/{fname}", data)


def text_edges(out):
    nbsp = " "
    edges = page(
        "Edges",
        "<h1>Text edges</h1>\n"
        f"<p>{nbsp}</p>\n"
        f"<p>{nbsp}{nbsp}{nbsp}</p>\n"
        "<p>A line broken by a literal line separator.</p>\n"
        "<pre>tab\tstop\n\tindented by one tab\nend</pre>\n"
        '<p>\U0001d518\U0001f600\U00020000 then <a href="#target">a link after astral '
        "characters</a>.</p>\n"
        '<p id="target">The target paragraph.</p>',
    )
    shifts = page(
        "Shifts",
        "<h1>Shifts <span class=\"light\">and weights</span></h1>\n"
        "<p>x<sup>2<sup>n</sup></sup> and H<sub>2<sub>o</sub></sub> and "
        '<span class="up">up <sub>down</sub> up</span> and <sub>low</sub> text.</p>\n'
        '<p><b>Bold <span class="light">not bold</span> bold again.</b></p>\n'
        '<p><s>struck</s>, <del>deleted</del> and <span class="through">crossed</span>.</p>',
    )
    controls = page("Controls", "<p>One\x1ctwo, split by U+001C.</p>")
    css = CSS + (
        ".light { font-weight: normal }\n.up { vertical-align: super }\n"
        ".through { text-decoration: line-through }\n"
    )
    book(
        out,
        "text_edges",
        "Text Edges",
        [("edges", "Edges", edges), ("shifts", "Shifts", shifts), ("controls", None, controls)],
        css=css,
    )


def preformatted(out):
    edges = page(
        "Edges",
        "<h1>Preformatted edges</h1>\n"
        "<pre>\n\nafter a blank first line</pre>\n"
        '<p class="pre">\n  a paragraph kept as written</p>\n'
        '<pre>words before <img src="p.png" alt=""/>\nthe next line</pre>\n'
        '<pre>words <img class="fl" src="p.png" alt=""/> and more words</pre>\n'
        "<p>A plain paragraph.</p>",
    )
    book(
        out,
        "preformatted",
        "Preformatted",
        [("edges", "Edges", edges)],
        files=[("p.png", png(8, 6, rgb=(90, 90, 90)))],
        css=CSS + ".pre { white-space: pre }\n.fl { float: left }\n",
    )


def block_edges(out):
    pre = page(
        "Preformatted",
        "<h1>Preformatted</h1>\n"
        "<pre>  two leading spaces\n\tone tab\n\n\nafter two blank lines   \n"
        "<b>bold</b> inside</pre>\n"
        "<p>Before a comment<!-- a comment inside the paragraph --> and after it.</p>\n"
        "<!-- a comment between paragraphs -->\n"
        "<p>The next paragraph.</p>",
    )
    hidden = page(
        "Hidden",
        "<h1>Hidden</h1>\n"
        "<p hidden=\"hidden\">Hidden by the attribute.</p>\n"
        '<div class="none"><p>Hidden by CSS.</p></div>\n'
        '<p>Shown, with <span class="none">a hidden span</span> inside.</p>\n'
        "<epub:switch>"
        '<epub:case required-namespace="urn:example:none"><p>A case.</p></epub:case>'
        "<epub:default><p>The default, shown.</p></epub:default>"
        "</epub:switch>\n"
        "<p>After the switch.</p>",
    )
    breaks = page(
        "Breaks",
        "<h1>Breaks</h1>\n"
        '<p class="before">A page break before this paragraph.</p>\n'
        '<p class="after">A page break after this one.</p>\n'
        '<p><span class="float">Float</span>Text beside a float.</p>\n'
        '<p class="clear">Cleared below the float.</p>',
    )
    css = CSS + (
        ".none { display: none }\n.before { page-break-before: always }\n"
        ".after { break-after: page }\n.float { float: left; font-size: 2em }\n"
        ".clear { clear: both }\n"
    )
    book(
        out,
        "block_edges",
        "Block Edges",
        [("pre", "Preformatted", pre), ("hidden", "Hidden", hidden), ("breaks", "Breaks", breaks)],
        css=css,
    )


def tables_more(out):
    tables = page(
        "Tables",
        "<h1>Tables</h1>\n"
        "<p>Notes<a href=\"#n1\">1</a>, <a href=\"#n2\">2</a> and <a href=\"#n3\">3</a>.</p>\n"
        "<table><caption>Spans and paragraphs</caption><tbody>"
        '<tr><th colspan="2">Two columns</th><th rowspan="2">Two rows</th></tr>'
        "<tr><td><p>First paragraph.</p><p>Second paragraph.</p></td><td>Plain</td></tr>"
        "</tbody></table>\n"
        "<table><tbody>"
        "<tr><td>Shown row</td><td>a</td></tr>"
        '<tr class="none"><td>Hidden row</td><td>b</td></tr>'
        "Loose text in the row group"
        "<tr><td>Last row</td><td>c</td></tr>"
        "</tbody></table>\n"
        "<table><tbody>"
        "<tr><td>Before the inner table"
        "<table><tbody><tr><td>inner</td><td>cells</td></tr></tbody></table>"
        "</td><td>Beside it</td></tr>"
        "<tr><td>Second row</td><td>d</td></tr>"
        "</tbody></table>\n"
        "<h2>Notes</h2>\n"
        "<table><tbody>"
        '<tr id="n1"><td>1.</td><td>The first note.</td></tr>'
        '<tr id="n2"><td>2.</td><td>The second note.</td></tr>'
        '<tr id="n3"><td>3.</td><td>The third note.</td></tr>'
        "</tbody></table>",
    )
    book(
        out,
        "tables_more",
        "Tables More",
        [("tables", "Tables", tables)],
        css=CSS + ".none { display: none }\ntd, th { border: 1px solid black }\n",
    )


def pictures_more(out):
    from PIL import Image

    def save(image, fmt, **kw):
        buf = io.BytesIO()
        image.save(buf, fmt, **kw)
        return buf.getvalue()

    gif = save(Image.new("P", (16, 12), 1), "GIF")
    cmyk = save(Image.new("CMYK", (24, 16), (0, 128, 255, 32)), "JPEG", quality=90)
    pictures = page(
        "Pictures",
        "<h1>Pictures</h1>\n"
        '<p><img src="small.gif" alt="A GIF"/></p>\n'
        '<p><img src="cmyk.jpg" alt="A CMYK JPEG"/></p>\n'
        '<p><img src="wide.png" alt="A wide grey PNG"/></p>',
    )
    wrapper = page(
        "Wrapper",
        '<div><svg xmlns="http://www.w3.org/2000/svg" '
        'xmlns:xlink="http://www.w3.org/1999/xlink" version="1.1" width="100%" height="100%" '
        'viewBox="0 0 30 40" preserveAspectRatio="xMidYMid meet">'
        '<image width="30" height="40" xlink:href="page.png"/></svg></div>',
    )
    background = page("Background", '<div class="bg"></div>')
    book(
        out,
        "pictures_more",
        "Pictures More",
        [
            ("pictures", "Pictures", pictures),
            ("wrapper", "Wrapper", wrapper),
            ("background", "Background", background),
        ],
        files=[
            ("small.gif", gif),
            ("cmyk.jpg", cmyk),
            ("wide.png", png(2400, 1200, grey=0x80)),
            ("page.png", png(30, 40, rgb=(200, 160, 80))),
            ("back.png", png(30, 40, rgb=(60, 120, 90))),
        ],
        css=CSS + ".bg { background-image: url(back.png); background-repeat: no-repeat; "
        "height: 100% }\n",
    )


FONT_TEXT = "Fonts WOFF: set in a face packed as WOFF one."


def fonts_woff(out):
    import logging

    from fontTools import subset
    from fontTools.ttLib import TTFont

    # It says it drops the FFTM table, which is no glyph.
    logging.getLogger("fontTools.subset").setLevel(logging.ERROR)

    with zipfile.ZipFile(SOURCES / "fonts.epub") as z:
        ttf = z.read("OEBPS/LiberationSerif-Regular.ttf")
    font = TTFont(io.BytesIO(ttf), recalcTimestamp=False)
    options = subset.Options()
    options.flavor = "woff"
    sub = subset.Subsetter(options)
    sub.populate(text=FONT_TEXT)
    sub.subset(font)
    buf = io.BytesIO()
    font.flavor = "woff"
    font.save(buf)
    chapter = page("Fonts WOFF", f'<h1>Fonts WOFF</h1>\n<p class="woff">{FONT_TEXT}</p>')
    book(
        out,
        "fonts_woff",
        "Fonts WOFF",
        [("c1", "Fonts WOFF", chapter)],
        files=[("serif.woff", buf.getvalue())],
        css=CSS + '@font-face { font-family: "Fixture WOFF"; src: url(serif.woff) }\n'
        '.woff { font-family: "Fixture WOFF", serif }\n',
    )


def package_more(out):
    contents = page(
        "Contents",
        "<h1>Contents</h1>\n"
        '<div class="toc"><p><a href="c1.xhtml">Chapter One</a></p>'
        '<p><a href="c2.xhtml">Chapter Two</a></p></div>',
    )
    dedication = page(
        "Dedication",
        '<div class="dedication" epub:type="dedication"><p>For the fixtures.</p></div>',
    )
    c1 = page(
        "Chapter One",
        '<h1>Chapter One</h1>\n<p><span id="p1"/>The first page starts here.</p>\n'
        '<p><span id="p2"/>The second page starts here.</p>',
    )
    c2 = page("Chapter Two", '<h1>Chapter Two</h1>\n<p><span id="p3"/>The third page.</p>')
    page_list = (
        "<pageList><navLabel><text>Pages</text></navLabel>"
        + "".join(
            f'<pageTarget id="pg{n}" type="normal" value="{n}" playOrder="{n + 10}">'
            f'<navLabel><text>{n}</text></navLabel><content src="{src}"/></pageTarget>'
            for n, src in ((1, "c1.xhtml#p1"), (2, "c1.xhtml#p2"), (3, "c2.xhtml#p3"))
        )
        + "</pageList>"
    )
    guide = (
        "<guide>"
        '<reference type="toc" title="Contents" href="contents.xhtml"/>'
        '<reference type="dedication" title="Dedication" href="dedication.xhtml"/>'
        '<reference type="text" title="Start" href="c1.xhtml"/>'
        "</guide>"
    )
    book(
        out,
        "package_more",
        "Package More",
        [
            ("contents", "Contents", contents),
            ("dedication", None, dedication),
            ("c1", "Chapter One", c1),
            ("c2", "Chapter Two", c2),
        ],
        # Dates as written stay so in calibre's OPF: kfxgen takes the first, stripped.
        metadata="<dc:date>\n  2020-05-06T10:00:00Z  \n</dc:date><dc:date/>"
        "<dc:date>1 March 2021</dc:date><dc:date>2020</dc:date>"
        "<dc:publisher>Fixture Press</dc:publisher>",
        guide=guide,
        ncx_extra=page_list,
    )


def listing_rerun(out):
    opening = page(
        "Opening",
        "<h1>Listing Rerun</h1>\n<p>By Fixture Author</p>\n"
        '<div class="toc"><p><a href="c1.xhtml">Chapter One</a></p>'
        '<p><a href="c2.xhtml">Chapter Two</a></p></div>',
    )
    c1 = page("Chapter One", "<h1>Chapter One</h1>\n<p>The first chapter.</p>")
    c2 = page("Chapter Two", "<h1>Chapter Two</h1>\n<p>The second chapter.</p>")
    book(
        out,
        "listing_rerun",
        "Listing Rerun",
        [("opening", "Opening", opening), ("c1", "Chapter One", c1), ("c2", "Chapter Two", c2)],
    )


def marks(out):
    links = page(
        "リンク",
        "<h1>リンク</h1>\n"
        '<p><a href="#a">赤いリンク</a>、<span class="blue"><a href="#b">青いリンク</a></span>、'
        '<a href="#c" style="color: #008000">緑のリンク</a>、<a>リンクではない</a>。</p>\n'
        '<p id="a">一</p>\n<p id="b">二</p>\n<p id="c">三</p>',
        lang="ja",
    )
    vertical = page(
        "縦書き",
        "<h1>縦書き</h1>\n<p>縦書きの文章です。</p>\n"
        '<div class="h"><p>Horizontal text in a vertical book.</p>'
        '<p class="v">縦書きに戻る。</p></div>\n'
        "<p>また縦書き。</p>",
        lang="ja",
        body_attrs=' class="vrl"',
    )
    css = CSS + (
        "a:link { color: #a00000 }\na:visited { color: #00a0a0 }\n"
        ".blue a:visited { color: #0000a0 }\n"
        ".vrl { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl }\n"
        ".h { writing-mode: horizontal-tb; -epub-writing-mode: horizontal-tb; margin: 1em }\n"
        ".v { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl }\n"
    )
    book(
        out,
        "marks",
        "Marks",
        [("links", "リンク", links), ("vertical", "縦書き", vertical)],
        lang="ja",
        spine_attrs=' page-progression-direction="rtl"',
        css=css,
    )


def inline_blocks(out):
    w = 'class="w"'
    # Straight under <body>, so the walk takes the text-into-<body> branch.
    loose = page(
        "Loose",
        f"<div {w}><b>CONSERVE</b></div><div {w}><br/>\n(</div>"
        f"<div {w}><i>Sufficient to Serve Six</i></div><div {w}>)\n\n</div>\n"
        "<ul><li>1 qt. berries</li></ul>\n"
        f"<p {w}>first p</p><p {w}>second p</p><h3 {w}>heading</h3>\n"
        '<div class="ib">a</div><div class="ib">b</div>\n'
        f'<div class="wc">centred inline</div><div {w}> joins</div>\n'
        f"<div {w}>before <p>inner</p> after</div>\n"
        f"<p>before</p><div {w}><br/>\n</div><p>after</p>\n"
        f"<div {w}> </div><p>last</p>",
    )
    nested = page(
        "Nested",
        "<h1>Nested</h1>\n"
        f'<div class="boxed"><div {w}>one</div><div {w}> two</div><p>para</p>'
        f"<div {w}>three</div></div>\n"
        f"<ul><li><div {w}>a</div><div {w}> b</div></li></ul>\n"
        f"<table><tr><td><div {w}>c</div><div {w}> d</div></td><td>other</td></tr></table>\n"
        '<div><div class="mlb">left</div><div class="mlb">right</div></div>\n'
        '<div><div class="bb">left</div><div class="bb">right</div></div>\n'
        '<div><div class="pad">left</div><div class="pad">right</div></div>\n'
        '<div><div class="wid">left</div><div class="wid">right</div></div>\n'
        '<div><div class="pl">left</div><div class="pl">right</div></div>\n'
        '<div><div class="mr">left</div><div class="mr">right</div></div>\n'
        f'<div {w}>a <span class="sb">b</span> c</div>\n'
        '<div><div class="wf">on <span class="lt">grey</span></div> words</div>\n'
        '<blockquote class="mid"><p class="lib">left words</p></blockquote>\n'
        '<p class="rule">ruled</p><p class="rule">twice</p>',
    )
    css = CSS + (
        ".w { display: inline }\n.ib { display: inline-block }\n"
        ".wc { display: inline; text-align: center }\n"
        ".mlb { display: inline-block; margin-left: 1em }\n"
        ".bb { display: inline-block; border: 1px solid black }\n"
        ".pad { display: inline; padding: 0 10px }\n"
        ".wid { display: inline-block; width: 10em }\n"
        ".pl { display: inline; padding-left: 10px }\n"
        ".mr { display: inline; margin-right: 1em }\n"
        ".sb { display: block }\n"
        ".wf { display: inline; background-color: #333333 }\n.lt { color: #444444 }\n"
        "div.boxed { font-style: normal }\nblockquote.mid { text-align: center }\n"
        "p.lib { display: inline-block; text-align: left }\n"
        "p.rule { display: inline-block; border-bottom: 1px solid black }\n"
    )
    book(
        out,
        "inline_blocks",
        "Inline Blocks",
        [("loose", "Loose", loose), ("nested", "Nested", nested)],
        css=css,
    )


def span_margins(out):
    runs = page(
        "Runs",
        "<h1>Runs</h1>\n"
        '<p>\n<span style="margin-left: 5em;">Potato meal.</span><br/>\n'
        '<span style="margin-left: 5em;">Sugar.</span><br/>\n</p>\n'
        '<p>mid <span class="m2">inside <b>bold</b> end</span> after</p>\n'
        '<p>pxx <span style="margin-left: 20px">inside</span> after</p>\n'
        '<p>rgt <span class="mr">inside</span> after</p>\n'
        '<p>a <span class="m2"><span style="margin-left: 1em">nested</span></span> b</p>\n'
        '<p>u <span style="margin-left: 10px"><span class="m2">units</span></span> v</p>\n'
        '<p>lnk <a class="m2" href="#lt">link</a> after</p><p id="lt">link target</p>\n'
        '<p><span style="float: left; margin-left: -2.5em">12</span>Floated number line.</p>\n'
        '<p><span style="float: left; margin-right: 0.2em; font-size: 3em">D</span>rop cap.</p>',
    )
    openings = page(
        "Openings",
        "<h1>Openings</h1>\n"
        '<p><span class="m2">starts</span> the paragraph</p>\n'
        '<h2><span class="m2">Heading</span> words</h2>\n'
        '<p class="hang"><span class="neg">1</span> hanging note</p>\n'
        '<p class="flat"><span class="neg">no</span> margin</p>\n'
        '<p class="narrow"><span class="neg2">held</span> at the margin</p>\n'
        '<p><span style="margin-left: 2em; font-size: 2em">Big</span> own size</p>\n'
        '<p class="hang"><span style="margin-left: -1em; font-size: 1.5em">B</span> own size</p>\n'
        '<p style="text-indent: 1pt"><span class="m2">other</span> unit</p>\n'
        '<ul><li><span class="m2">item</span> words</li></ul>\n'
        '<ul><li><span class="neg">neg item</span> words</li></ul>\n'
        '<table><tr><td><span class="neg">cell</span> words</td>'
        '<td><span class="m2">pos</span> cell</td></tr></table>\n'
        # The page's 1em indent less 1em: none. 24pt less 1em: kept, in its own unit.
        '<p><span class="neg">zero</span> sum</p>\n'
        '<p style="text-indent: 24pt"><span class="neg">pt</span> indent</p>\n'
        # Margins passing over a no-break space and a picture to the words.
        '<p>lead <span class="m2"><span>&#160;</span><img src="p.png" alt=""/> pic words '
        '<img src="p.png" alt=""/></span> end</p>\n'
        # A cell's own margin, and a row's opening margin, in rows (a hidden row keeps the
        # table out of native tables). A leaf cell, which strips as a row does, would hold a
        # paragraph with a block style, which the generator port refuses in a cell.
        '<table><tr><td class="mc"><span class="neg">row</span> cell</td><td>z</td></tr>'
        '<tr style="display: none"><td>hidden</td></tr></table>',
    )
    cuts = page(
        "Cuts",
        "<h1>Cuts</h1>\n"
        "<p>cut first<br/>\n<br/>\n<span style=\"margin-left: 1em;\">after blank</span><br/>\n"
        "<br/>\ncut last</p>\n"
        '<p>neg first<br/>\n<br/>\n<span class="neg">neg piece</span> rest</p>\n'
        '<ul><li>li first<br/>\n<br/>\n<span class="neg">li piece</span> rest</li></ul>',
    )
    css = CSS + (
        ".m2 { margin-left: 2em }\n.mr { margin-right: 2em }\n"
        ".neg { margin-left: -1em }\n.neg2 { margin-left: -2em }\n"
        ".hang { margin-left: 4em; text-indent: 0 }\n.flat { text-indent: 0 }\n"
        ".narrow { margin-left: 1em; text-indent: 0 }\n"
        ".mc { margin-left: 2em }\n"
    )
    book(
        out,
        "span_margins",
        "Span Margins",
        [("runs", "Runs", runs), ("openings", "Openings", openings), ("cuts", "Cuts", cuts)],
        files=[("p.png", png(8, 6, rgb=(90, 90, 90)))],
        css=css,
    )


def contents_under_entries(out):
    def table(ids):
        rows = "".join(
            f'<tr><td>{i} recipe</td><td><a href="c0.xhtml#{i}">13</a></td></tr>' for i in ids
        )
        return f"<table>{rows}</table>"

    def point(n, label, src, kids=""):
        return (
            f'<navPoint id="n{n}" playOrder="{n}"><navLabel><text>{label}</text></navLabel>'
            f'<content src="{src}"/>{kids}</navPoint>'
        )

    recipes = page(
        "Breads",
        "<h1>C0 Breads</h1>\n"
        + "".join(f'<p id="{i}">{i} words of the recipe.</p>' for i in ("r1", "r2", "r3")),
    )
    contents = page(
        "Contents",
        '<h2 id="toc">CONTENTS.</h2>\n<h3 id="s1">BREADS.</h3>\n'
        + table(["r1", "r2"])
        + '\n<h3 id="s2">EGGS.</h3>\n'
        + table(["r3"]),
    )
    licence = page("Licence", "<h2>C2 License</h2>\n<p>C2 words.</p>")
    navmap = (
        point(1, "C0 Breads", "c0.xhtml")
        + point(
            2,
            "CONTENTS.",
            "c1.xhtml#toc",
            point(3, "BREADS.", "c1.xhtml#s1") + point(4, "EGGS.", "c1.xhtml#s2"),
        )
        + point(5, "C2 License", "c2.xhtml")
    )
    book(
        out,
        "contents_under_entries",
        "Contents Under Entries",
        [("c0", None, recipes), ("c1", None, contents), ("c2", None, licence)],
        navmap=navmap,
    )


def transparent_pngs(out):
    w, h = 16, 12
    pictures = {
        # A palette whose first colour is clear and second half clear; the third has no
        # tRNS entry, so it is opaque.
        "palette.png": png_rows(
            w,
            h,
            3,
            [bytes([0] * 4 + [1] * 4 + [2] * 8)] * h,
            [(b"PLTE", bytes([200, 0, 0, 0, 0, 200, 0, 160, 0])), (b"tRNS", bytes([0, 128]))],
        ),
        "rgba.png": png_rows(
            w,
            h,
            6,
            [bytes([0, 0, 200, 128]) * 8 + bytes([0, 0, 0, 0]) * 4 + bytes([200, 0, 0, 255]) * 4]
            * h,
        ),
        "grey_alpha.png": png_rows(w, h, 4, [bytes([60, 128]) * 8 + bytes([0, 0]) * 8] * h),
        # A grey whose black is clear by tRNS.
        "grey_trns.png": png_rows(
            w, h, 0, [bytes([0]) * 8 + bytes([90]) * 8] * h, [(b"tRNS", struct.pack(">H", 0))]
        ),
        # An alpha channel that is all 255: no transparent pixel.
        "opaque_rgba.png": png_rows(w, h, 6, [bytes([0, 120, 60, 255]) * w] * h),
    }

    # Palettes of 4 x 2: red, blue, green.
    plte = (b"PLTE", bytes([200, 0, 0, 0, 0, 200, 0, 160, 0]))
    indexes = [bytes([0, 1, 2, 0]), bytes([2, 1, 0, 1])]
    clear = png_rows(4, 2, 3, indexes, [plte, (b"tRNS", bytes([0, 64]))])

    def u16(i, k):
        """A 16-bit sample that looks random, so each rounding shows."""
        return ((i * 2654435761 + k * 40503 + 977) >> 7) & 0xFFFF

    # Alphas where 16-bit and 8-bit rounding part: 65407 is the least Qt reads as 255.
    alphas16 = [0, 65535, 65407, 65406, 1, 128, 129, 255, 256, 257, 32767, 32768, 32896]

    def a16(i):
        return alphas16[i] if i < len(alphas16) else u16(i, 3)

    pictures |= {
        # A palette with no tRNS, one whose tRNS is all opaque: left as they are.
        "palette_plain.png": png_rows(4, 2, 3, indexes, [plte]),
        "palette_opaque.png": png_rows(4, 2, 3, indexes, [plte, (b"tRNS", bytes([255, 255]))]),
        # A tRNS longer than its palette of two: the extra alphas are not used.
        "palette_long.png": png_rows(
            4, 2, 3, [bytes([0, 1, 1, 0])] * 2,
            [(b"PLTE", bytes([200, 0, 0, 0, 0, 200])), (b"tRNS", bytes([0, 128, 7, 9]))],
        ),
        # Wrong CRCs on tRNS and IDAT; IEND cut short of its CRC; bytes after IEND: kfxgen
        # rebuilds the chunks.
        "palette_bad_crc.png": with_bad_crc(with_bad_crc(clear, b"tRNS"), b"IDAT"),
        "palette_cut.png": clear[:-4],
        "palette_tail.png": clear + b"after the end",
        # Every alpha once, each with three colours.
        "rgba_ramp.png": png_rows(16, 16, 6, [
            b"".join(
                bytes([(i * 37 + 11) % 256, (i * 101 + 7) % 256, 255 - i, i])
                for i in range(16 * y, 16 * y + 16)
            )
            for y in range(16)
        ]),
        # Every grey opaque, then greys over every alpha.
        "grey_ramp.png": png_rows(16, 32, 4, [
            b"".join(bytes([i, 255]) for i in range(16 * y, 16 * y + 16)) for y in range(16)
        ] + [
            b"".join(bytes([(i * 53 + 5) % 256, i]) for i in range(16 * y, 16 * y + 16))
            for y in range(16)
        ]),
        # RGB whose green is clear by tRNS.
        "rgb_trns.png": png_rows(
            4, 2, 2, [bytes([0, 160, 0, 0, 0, 200]) * 2] * 2,
            [(b"tRNS", struct.pack(">HHH", 0, 160, 0))],
        ),
        "rgba16.png": png_rows(16, 16, 6, [
            b"".join(
                struct.pack(">HHHH", u16(i, 0), u16(i, 1), u16(i, 2), a16(i))
                for i in range(16 * y, 16 * y + 16)
            )
            for y in range(16)
        ], depth=16),
        # 16-bit alphas that are all 255 at 8 bits, one under 65535.
        "rgba16_near.png": png_rows(
            2, 1, 6, [struct.pack(">8H", 1000, 2000, 3000, 65535, 40000, 50000, 60000, 65450)],
            depth=16,
        ),
        "grey_alpha16.png": png_rows(8, 8, 4, [
            b"".join(struct.pack(">HH", u16(i, 4), a16(i)) for i in range(8 * y, 8 * y + 8))
            for y in range(8)
        ], depth=16),
        "interlaced.png": png_rows(
            5, 5, 6,
            adam7_rows(5, 5, lambda x, y: bytes([x * 50, y * 50, 100, (x + y) * 30])),
            interlace=1,
        ),
        # Chunks that parse around data that does not inflate.
        "bad_zlib.png": b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 4, 4, 8, 6, 0, 0, 0))
        + png_chunk(b"IDAT", b"not a zlib stream")
        + png_chunk(b"IEND", b""),
        # An APNG of two frames: the first is the default picture, half clear.
        "apng.png": png_rows(
            4, 2, 6, [bytes([0, 0, 200, 0, 0, 0, 200, 128]) * 2] * 2,
            [
                (b"acTL", struct.pack(">II", 2, 0)),
                (b"fcTL", struct.pack(">IIIIIHHBB", 0, 4, 2, 0, 0, 1, 10, 0, 0)),
            ],
            after=[
                (b"fcTL", struct.pack(">IIIIIHHBB", 1, 4, 2, 0, 0, 1, 10, 0, 0)),
                (b"fdAT", struct.pack(">I", 2)
                 + zlib.compress((b"\x00" + bytes([200, 0, 0, 255]) * 4) * 2, 9)),
            ],
        ),
        # The 24 grey and alpha pairs where Qt's (c·a + (c·a >> 8) + 128) >> 8 and
        # round(c·a / 255) part.
        "rgba_halves.png": png_rows(8, 3, 6, [
            b"".join(bytes([c, c, c, a]) for c, a in row)
            for row in zip(*[iter([
                (c, a) for c in range(256) for a in range(256)
                if (c * a + (c * a >> 8) + 128) >> 8 != (2 * c * a + 255) // 510
            ])] * 8)
        ]),
        # kfxgen takes the first manifest picture with "cover" in its href as the cover, of
        # more than 100 bytes.
        "cover_clear.png": png_rows(8, 8, 6, [
            b"".join(bytes([(i * 67 + 3) % 256, (i * 29) % 256, 120, (i * 41) % 256])
                     for i in range(8 * y, 8 * y + 8))
            for y in range(8)
        ]),
    }
    body = page(
        "Pictures",
        "<h1>Transparent pictures</h1>\n"
        + "\n".join(f'<p><img src="{name}" alt="{name}"/></p>' for name in pictures),
    )
    book(
        out,
        "transparent_pngs",
        "Transparent PNGs",
        [("pictures", "Pictures", body)],
        files=list(pictures.items()),
    )


def cell_trailing_id(out):
    cells = page(
        "Cells",
        "<h1>Cells</h1>\n<p>Before the table.</p>\n"
        "<table><tr><td><p>B1 first cell line.</p><p>B2 second cell line.</p>"
        '<hr/><a id="leak"></a></td><td><p>B3 other cell.</p></td></tr></table>\n'
        "<p>After the table.</p>\n<hr/>\n<p>After the loose rule.</p>\n"
        "<p>&#160;</p>\n<p>After the space.</p>\n"
        '<table><tr><td><hr/><a id="lone"></a></td><td><p>L1 rule cell.</p><p>L2 rule cell.</p>'
        "</td></tr></table>\n<p>After the rule cell.</p>",
    )
    later = page(
        "Later",
        "<h1>Later</h1>\n<hr/>\n<p>After the later rule.</p>\n"
        '<p><a href="c1.xhtml#leak">Back to the cell</a>.</p>\n'
        '<p><a href="c1.xhtml#lone">Back to the rule cell</a>.</p>',
    )
    book(
        out,
        "cell_trailing_id",
        "Cell Trailing Id",
        [("c1", "Cells", cells), ("c2", "Later", later)],
    )


#: kfxgen b6d1fa5's unreadable values: a number of 400 digits (infinite as a float), and an
#: rgb() percentage of 308 digits, finite but infinite once kfxgen takes 256 of it. calibre
#: 9.18.0 let through neither a colour part of two points or none (its CSS parser dropped the
#: declaration, in a rule, a <font color> or a bgcolor), nor an rgb() channel over 4,300
#: digits or a percentage of 400 (its parser raised and ebook-convert failed), nor a length in
#: inches spelled with U+0130 (it was lower-cased to "i" and U+0307 first). calibre 9.21.0 keeps
#: most of the CSS ones as written (probed 2026-12-29, fixtures/kfxgen/README.md); the fixtures
#: were not made again to hold them.
def clears(out):
    """CSS `clear` on each kind of block the generator writes it for (kfxgen #381)."""
    words = page(
        "Words",
        "<h1>Clears</h1>\n"
        '<p class="left">Cleared on the left.</p>\n'
        '<p class="right">Cleared on the right.</p>\n'
        '<p class="both">Cleared on both sides.</p>\n'
        '<h2 class="both">A cleared heading</h2>\n'
        '<p class="both"><b>Bold</b> first in a cleared paragraph, then <i>italic</i>.</p>\n'
        '<p class="both"><img src="dot.png" alt="A dot"/> A picture first, then words.</p>\n'
        '<p class="both"><a href="blocks.xhtml"><img src="dot.png" alt="A linked dot"/></a> '
        "A linked picture first.</p>\n"
        "<p>Not cleared.</p>",
    )
    blocks = page(
        "Blocks",
        "<h1>Cleared blocks</h1>\n"
        '<div class="box both"><p>A cleared box.</p><p>Its second paragraph.</p></div>\n'
        '<hr class="both"/>\n'
        '<table class="left"><tr><td>A cleared</td><td>table</td></tr></table>\n'
        '<p class="both"><img src="wide.png" alt="A cleared picture"/></p>\n'
        '<img class="block right" src="wide.png" alt="A cleared block picture"/>\n'
        '<img class="float both" src="dot.png" alt="A cleared float"/>\n'
        "<p>After the float.</p>\n"
        '<ul><li class="both">A cleared item.</li><li>Its neighbour.</li></ul>',
    )
    css = CSS + (
        ".left { clear: left }\n.right { clear: right }\n.both { clear: both }\n"
        ".box { border: 1px solid black; padding: 0.5em }\n"
        ".block { display: block }\n.float { float: left }\n"
    )
    book(
        out,
        "clears",
        "Clears",
        [("words", "Words", words), ("blocks", "Blocks", blocks)],
        files=[
            ("dot.png", png(12, 12, rgb=(40, 80, 160))),
            ("wide.png", png(240, 60, grey=0x60)),
        ],
        css=css,
    )


def shifts(out):
    """A superscript or subscript inside another: a run layered on the outer one (kfxgen
    #536), one keeping its parent's size and one back on the line (#638)."""
    body = page(
        "Shifts",
        "<h1>Shifts in shifts</h1>\n"
        "<p>x<sup>2<sup>n</sup></sup> and H<sub>2<sub>o</sub></sub>.</p>\n"
        "<p>Three deep: a<sup>b<sup>c<sup>d</sup></sup></sup>.</p>\n"
        "<p>Mixed: a<sup>b<sub>c</sub></sup> and a<sub>b<sup>c</sup></sub>.</p>\n"
        '<p>A styled span in a tag: a<sup>1<span class="up">2</span></sup>.</p>\n'
        '<p>Keeping its size: a<sup>1<span class="up same">2</span></sup>.</p>\n'
        '<p>Back on the line: a<sup>1<span class="base">2</span>3</sup>.</p>\n'
        '<p>At the top: a<sup>1<span class="top">2</span></sup>.</p>\n'
        '<p>In a link: <a href="#end">see<sup>1<sup>2</sup></sup></a>.</p>\n'
        "<p>With emphasis: a<sup><b>b<sup><i>c</i></sup></b></sup>.</p>\n"
        "<table><tr><td>cell<sup>1<sup>2</sup></sup></td></tr></table>\n"
        '<p id="end">The end.</p>',
    )
    css = CSS + (
        ".up { vertical-align: super }\n.same { font-size: 100% }\n"
        ".base { vertical-align: baseline }\n.top { vertical-align: text-top }\n"
    )
    book(out, "shifts", "Shifts", [("shifts", "Shifts", body)], css=css)


HUGE = "9" * 400
PERCENT = f"rgb(1{'0' * 307}%, 0, 0)"
#: 1e307 written out: finite, infinite once kfxgen takes 72pt an inch of it (10mm a cm of
#: it is 1e308, still finite, and a run margin of 309 digits the port refuses: DIVERGENCES).
BIG = "1" + "0" * 307


def unreadable_values(out):
    cases = {
        "indent_attr": ("", '<p style="text-indent: 1ın">INDENTWORD dotless.</p>'),
        "indent_rule": (".k { text-indent: 1ın }", '<p class="k">RULEWORD dotless.</p>'),
        "margin_rule": (
            ".ml { margin-left: 1ın }",
            '<div class="ml"><p>MARGINWORD dotless.</p></div>',
        ),
        "width_rule": (
            ".wd { width: 1ın; border: 1px solid black }",
            '<div class="wd"><p>WIDTHWORD dotless.</p></div>',
        ),
        "table_width": (
            "",
            '<table width="1.2.3%"><tr><td>TABLEWORD table.</td><td>x</td></tr></table>',
        ),
        "cell_width": (
            "",
            '<table><tr><td width="1.2.3%">CELLWORD cell.</td><td>x</td></tr></table>',
        ),
        "img_width": ("", f'<p>WIDEWORD a <img src="p.png" alt="" width="{HUGE}"/> picture.</p>'),
        "img_height": (
            "",
            f'<p>TALLWORD a <img src="p.png" alt="" height="{HUGE}"/> picture.</p>',
        ),
        "float_width": (
            f".fw {{ float: left; width: {HUGE}px }}",
            '<div class="fw"><img src="p.png" alt=""/></div><p>FLOATWORD after.</p>',
        ),
        "padding": (
            f".pd {{ padding-left: {HUGE}px; border: 1px solid black }}",
            '<div class="pd"><p>PADWORD padded.</p></div>',
        ),
        "hidden_rule": (
            f".hr {{ border: none; margin-top: {HUGE}px }}",
            '<p>before</p><hr class="hr"/><p>HRWORD after.</p>',
        ),
        "colour_percent": (
            f".c {{ color: {PERCENT} }}",
            '<p>COLOURWORD <span class="c">coloured</span>.</p>',
        ),
        "fill_percent": (
            f".f {{ background-color: {PERCENT}; border: 1px solid black }}",
            '<div class="f"><p>FILLWORD filled.</p></div>',
        ),
        "shorthand_percent": (
            f".s {{ background: {PERCENT}; border: 1px solid black }}",
            '<div class="s"><p>SHORTWORD filled.</p></div>',
        ),
        "border_percent": (
            f".b {{ border: 1px solid; border-color: {PERCENT} }}",
            '<div class="b"><p>BORDERWORD bordered.</p></div>',
        ),
        "length_huge": (f".lh {{ text-indent: {HUGE}px }}", '<p class="lh">LENGTHWORD huge.</p>'),
        "unit_overflow": (f".uo {{ text-indent: {BIG}in }}", '<p class="uo">INCHWORD over.</p>'),
        "span_margin": (
            f".sh {{ margin-left: {HUGE}px }} .sd {{ margin-right: 1ın }}"
            f" .so {{ margin-left: {BIG}in }}",
            '<p>SPANWORD <span class="sh">huge</span> <span class="sd">dotless</span>'
            ' <span class="so">over</span> after.</p>',
        ),
        "channels": (
            ".cl { color: rgb(50%, 0, 0) } .cd { color: rgb(1000, 0, 0) }"
            " .cz { color: rgb(0001, 0, 200) }",
            '<p>CHANNELWORD <span class="cl">half</span> <span class="cd">long</span>'
            ' <span class="cz">zeros</span>.</p>',
        ),
        "img_limit": (
            ".fl { float: left; width: 9999999999px }",
            '<p>LIMITWORD a <img src="p.png" alt="" width="1000000000"/> b'
            ' <img src="p.png" alt="" height="9999999999"/> pictures.</p>\n'
            '<div class="fl"><img src="p.png" alt=""/></div><p>LIMITFLOAT after.</p>',
        ),
        "col_width": (
            "",
            '<table><colgroup><col width="1.2.3%"/><col/></colgroup>'
            "<tr><td>COLWORD col.</td><td>x</td></tr></table>",
        ),
        "inline_div": (
            f".ip {{ display: inline; padding-left: {HUGE}px }}"
            f" .ib {{ display: inline; border: 1px solid; border-color: {PERCENT} }}"
            " .iq { display: inline; padding-left: 1.2.3px }",
            '<div><div class="ip">INLINEWORD padded</div> <div class="ip">two</div></div>\n'
            '<div><div class="ib">bordered</div> <div class="ib">two</div></div>\n'
            '<div><div class="iq">points</div> <div class="iq">two</div></div>',
        ),
    }
    # Each case's rule in its own file's <style>, and each case a file: kfxgen ad38ec8 left
    # out the whole file of a value it raised on.
    pages = [
        (
            name,
            name,
            page(name, f"<h1>{name}</h1>\n{body}").replace(
                "</head>", f"<style>{css}</style></head>" if css else "</head>"
            ),
        )
        for name, (css, body) in cases.items()
    ]
    pages.append(("end", "End", page("End", "<h1>End</h1>\n<p>ENDWORD last.</p>")))
    book(
        out,
        "unreadable_values",
        "Unreadable Values",
        pages,
        files=[("p.png", png(8, 6, rgb=(90, 90, 90)))],
    )


def deep_nesting(out):
    def nest(levels, inner, open_=lambda n: "<div>"):
        return "".join(open_(n) for n in range(1, levels + 1)) + inner + "</div>" * levels

    def d201(n):
        # At 150 a wrapper set centred and italic, with an id (unwrapped: its look is lost,
        # its id kept as an <a id>); at 160 one with a border (kept). At 100, beside the
        # chain, wrappers kept for a margin, a fill and display: none, for words of their
        # own or their parent's, and a list's tags, which are not wrappers.
        if n == 100:
            return (
                '<div><div class="mg"><div class="fill"><div class="gone">'
                "<p>GONEWORD here.</p></div></div></div></div>"
                "<div>LOOSEWORD<div><p>INWORD here.</p></div></div>"
                "<ul><li><p>LISTWORD here.</p></li></ul><div>"
            )
        if n == 150:
            return '<div id="d150" class="look">'
        if n == 160:
            return '<div class="boxed">'
        return "<div>"

    deep = page("Two oh one", "<h1>Two oh one</h1>\n" + nest(201, "<p>DEEPWORD here.</p>", d201))
    deeper = page(
        "Three hundred",
        "<h1>Three hundred</h1>\n<p>ABOVEWORD here.</p>\n"
        + nest(300, "<p>INNERWORD here.</p>")
        + "\n<p>AFTERWORD here.</p>",
    )
    end = page("End", '<h1>End</h1>\n<p><a href="d201.xhtml#d150">Back to the deep one</a>.</p>')
    book(
        out,
        "deep_nesting",
        "Deep Nesting",
        [("d201", "Two oh one", deep), ("d300", "Three hundred", deeper), ("end", "End", end)],
        css=CSS + ".look { text-align: center; font-style: italic }\n"
        ".boxed { border: 1px solid black }\n"
        ".mg { margin-left: 2em } .fill { background-color: #eeeeee } .gone { display: none }\n",
    )


def pictures_ex(out):
    """Pictures sized and shifted in ex, which kfxgen 3b4340d writes in em (kfxgen #844): among
    words, as a block, by an attribute, a negative width, and a block picture in vertical-rl."""
    words = page(
        "Ex",
        "<h1>Pictures in ex</h1>\n"
        '<p>Let <img src="a.png" alt="d" '
        'style="vertical-align:-0.5ex; width:1.176ex; height:1.595ex"/> be small.</p>\n'
        '<p>A <img src="b.png" alt="f" style="height:4.588ex; vertical-align:-1.552ex"/> '
        "fraction.</p>\n"
        '<div><img src="c.png" alt="block" style="height:10EX"/></div>\n'
        '<p><img src="d.png" alt="attr" width="3ex"/></p>\n'
        '<p><img src="e.png" alt="neg" style="width:-2ex; vertical-align:.5ex"/></p>',
    )
    vertical = page(
        "縦書き",
        "<h1>縦書き</h1>\n<p>縦書きの文章です。</p>\n"
        '<div><img src="f.png" alt="縦" style="height:2ex"/></div>',
        lang="ja",
        body_attrs=' class="vrl"',
    )
    css = CSS + ".vrl { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl }\n"
    book(
        out,
        "pictures_ex",
        "Pictures in Ex",
        [("words", "Ex", words), ("vertical", "縦書き", vertical)],
        files=[
            ("a.png", png(20, 26, rgb=(200, 40, 40))),
            ("b.png", png(40, 60, rgb=(40, 160, 40))),
            ("c.png", png(300, 200, grey=0x50)),
            ("d.png", png(30, 20, rgb=(40, 40, 200))),
            ("e.png", png(16, 16, grey=0xA0)),
            ("f.png", png(200, 300, rgb=(160, 120, 40))),
        ],
        css=css,
    )


#: kfxgen 1bf329c's cases (tests/integration/test_calibre_table_spacing.py, probe P850 and QA on
#: kfxgen #852), as written: id: (table attributes, table style, wrapper style).
TABLE_SPACING = {
    "T01": ("", "", None),
    "T02": ("", "border-collapse:collapse", None),
    "T03": ("", "border-collapse:separate", None),
    "T04": ('cellspacing="0"', "", None),
    "T05": ('cellspacing="5"', "", None),
    "T06": ('cellspacing="10"', "", None),
    "T07": ("", "border-spacing:0", None),
    "T08": ("", "border-spacing:4px", None),
    "T09": ("", "border-spacing:1em", None),
    "T10": ("", "border-spacing:3pt", None),
    "T11": ("", "border-spacing:4px 12px", None),
    "T12": ('cellspacing="10"', "border-collapse:collapse", None),
    "T13": ("", "", "border-collapse:collapse"),
    "T14": ("", "border-spacing:0.5em", None),
    "T15": ('cellspacing="0"', "border-spacing:6px", None),
    "T16": ("", "border-collapse:collapse;border-spacing:6px", None),
    "T17": ("", "border-spacing:1rem", None),
    "T18": ('cellspacing="2"', "", None),
    "T19": ("", "", "border-spacing:6px"),
    "T20": ("", "border-spacing:0.3em", None),
    "Q01": ('class="c2" cellspacing="0"', "", None),
    "Q11": ('class="c2" cellspacing="0"', "border-collapse:collapse", None),
    "Q13": ('cellspacing="7"', "border-spacing:2px", None),
    "S12": ('cellspacing="5"', "BORDER-SPACING:2px", None),
    "N01": ("", "border-spacing:4PX", None),
    "N02": ('cellspacing=" 5 "', "", None),
    # Deckle's: calibre's UA collapse for `rules`, rounding to 4 places, Python's `:g` past six
    # digits (4.5e+06 and 4.5e+306), Unicode digits in the attribute and the CSS, and an em
    # space between two lengths (Python's split()).
    "D01": ('rules="all"', "", None),
    "D02": ("", "border-spacing:1.23456789em", None),
    "D03": ('cellspacing="10000000"', "", None),
    "D04": ('cellspacing="\u0661"', "", None),
    "D05": ("", "border-spacing:1" + "0" * 307 + "px", None),
    "D06": ("", "border-spacing:\u0661px \u0662em", None),
    "D07": ("", "border-spacing:1px\u20032px", None),
}


def table_spacing(out):
    """Tables' border-collapse and cell spacing, which kfxgen 1bf329c writes (kfxgen #850):
    kfxgen's own cases with its stylesheet, then Deckle's. A 400-digit `border-spacing` is not
    here: kfxgen fails the book on it (tests/it/convert_blocks.rs)."""
    body = []
    for cid, (attrs, style, wrap) in TABLE_SPACING.items():
        st = f' style="{style}"' if style else ""
        table = (
            f"<table {attrs}{st}><tr><td>{cid}</td><td>b</td></tr>"
            "<tr><td>c</td><td>d</td></tr></table>"
        )
        body.append(
            f'<p>{cid}</p><div style="{wrap}">{table}</div>' if wrap else f"<p>{cid}</p>{table}"
        )
    tables = page("Tables", "<h1>Table borders</h1>" + "".join(body))
    book(
        out,
        "table_spacing",
        "Table Spacing",
        [("tables", "Tables", tables)],
        css="td { border: 2px solid black; padding: 0.25em }\n.c2 { border-spacing: 2px }\n",
    )


def block_span_pictures(out):
    """Pictures in spans drawn as blocks inside a paragraph, round which kfxgen 987304d splits
    it (kfxgen #851): words on both sides, a raised initial and a drop cap repeated on each
    piece of words, a paragraph opening with the picture, two left whole (a link and a floated
    span), a blockquote, split as a paragraph is, and a comment before the span, which adds
    only its tail to the words before it (kfxgen 987304d raised on it and left the file out;
    cbdec7b reads it)."""
    img = '<img src="a.png" alt="A"/>'
    pics = page(
        "Pictures",
        "<h1>Block span pictures</h1>\n"
        f'<p>Before <span class="c">{img}</span> after</p>\n'
        f'<p class="d">Once <span class="c">{img}</span> again</p>\n'
        f'<p class="dd">Twice <span class="c">{img}</span> more</p>\n'
        f'<p><span class="c">{img}</span> words</p>\n'
        f'<p>x <a href="#y" class="c">{img}</a> y</p>\n'
        f'<p>x <span class="fl">{img}</span> y</p>\n'
        f'<blockquote>q <span class="c">{img}</span> r</blockquote>\n'
        f'<p>a <!-- c --><span class="c">{img}</span> b</p>\n'
        '<p id="y">The end.</p>',
    )
    css = CSS + (
        ".c { display: block; text-align: center }\n"
        ".d::first-letter { font-size: 3em }\n"
        ".dd::first-letter { float: left; font-size: 3em }\n"
        ".fl { display: block; float: left }\n"
    )
    book(
        out,
        "block_span_pictures",
        "Block Span Pictures",
        [("pictures", "Pictures", pics)],
        files=[("a.png", png(40, 30, rgb=(200, 40, 40)))],
        css=css,
    )


def wrapper_floats(out):
    """A picture that floats with a floated wrapper further up, which kfxgen 840c590 writes
    (kfxgen #845): Euclid's wrapper holding an empty paragraph and the picture's, one holding
    only a non-breaking space, one holding words and one a second picture (left unfloated), and
    the first again in a link (kept as written, the wrapper's box). A list item and a table cell
    are not here: the generator does not write a picture in either yet."""
    img = '<img src="a.png" alt="A"/>'
    wrapped = f'<div class="wr"><div><p></p><p>{img}</p></div></div>'
    pics = page(
        "Pictures",
        "<h1>Wrapper floats</h1>\n"
        f"{wrapped}\n"
        f'<div class="wl"><p>&#160;</p><p>{img}</p></div>\n'
        f'<div class="wl"><p>text</p><p>{img}</p></div>\n'
        f'<div class="wl"><p>{img}<img src="b.png" alt="B"/></p></div>\n'
        f'<a href="#x">{wrapped}</a>\n'
        '<p id="x">The end.</p>',
    )
    book(
        out,
        "wrapper_floats",
        "Wrapper Floats",
        [("pictures", "Pictures", pics)],
        files=[
            ("a.png", png(40, 30, rgb=(200, 40, 40))),
            ("b.png", png(30, 40, rgb=(40, 40, 200))),
        ],
        css=CSS + ".wr { float: right; width: 40% }\n.wl { float: left }\n",
    )


def inline_borders(out):
    """Borders and the padding inside them on words in a sentence, which kfxgen cbdec7b writes
    on one run (kfxgen #859): a box round bold words, one side in a colour, a line under exactly
    a link's words (not drawn) and a box round a link (drawn), a box with a direction and a
    language, a % padding in a heading, and boxes in a vertical-rl page, whose padding is in a
    block's slots there: one even, one of four sides of their own."""
    words = page(
        "Borders",
        "<h1>Inline borders</h1>\n"
        '<p>a <span class="b">boxed <b>word</b></span> b</p>\n'
        '<p><span class="s">side</span></p>\n'
        '<p><a class="u" href="#t">link</a> and '
        '<span class="b"><a href="#t">in box</a></span></p>\n'
        '<p><span class="b" dir="rtl" lang="he">\u05e9\u05dc\u05d5\u05dd</span></p>\n'
        '<h2>H <span class="p">pct</span></h2>\n'
        '<p id="t">The end.</p>',
    )
    vertical = page(
        "縦書き",
        '<h1>縦書き</h1>\n<p>縦書きの<span class="b">囲み</span>文章です。</p>\n'
        '<p>四辺<span class="v4">別々</span>です。</p>',
        lang="ja",
        body_attrs=' class="vrl"',
    )
    css = CSS + (
        ".b { border: 1px solid red; padding: 0.2em }\n"
        ".s { border-left: 2px solid blue }\n"
        "a.u { border-bottom: 1px solid }\n"
        ".p { border: 1px solid; padding: 5% }\n"
        ".v4 { border: 1px solid; padding: 0.1em 0.2em 0.3em 0.4em }\n"
        ".vrl { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl }\n"
    )
    book(
        out,
        "inline_borders",
        "Inline Borders",
        [("words", "Borders", words), ("vertical", "縦書き", vertical)],
        css=css,
    )


def wide_inline_blocks(out):
    """Inline-blocks half the line wide or more, which kfxgen cbdec7b writes as blocks of their
    own (kfxgen #855): Linux Voice's code lines, a 60% span between words (kept inline) and
    before a line break (its own block), a floated initial before the lines (moved into the
    first, with and without normal white space in the lines: only normal repeats the drop on
    the next; the lines are nowrap, as the port's generator writes no preformatted text yet),
    a comment before a line, a 96% line between words, a paragraph's own floated first letter
    before a line, a link of 96% (kept inline), and an initial alone before a picture span
    (written dropped). The first page lists the others, so the book is converted
    again with its listing kept; a vertical-rl page keeps its 96% lines inline; a last page
    holds a paragraph of 300 sibling inline-blocks between two 60% spans (each looks
    through all of them for words beside it; the port's tests take the count higher) and
    100 60% spans side by side."""
    img = '<img src="a.png" alt="A"/>'
    opening = page(
        "Opening",
        "<h1>Wide Inline Blocks</h1>\n<p>By Fixture Author</p>\n"
        '<div class="toc"><p><a href="lines.xhtml">Lines</a></p>'
        '<p><a href="vertical.xhtml">Vertical</a></p>'
        '<p><a href="many.xhtml">Many</a></p></div>',
    )
    normal = ' style="white-space: normal"'
    lines = page(
        "Lines",
        "<h1>Lines</h1>\n"
        '<p><code class="code">line 1</code><code class="code">line 2</code></p>\n'
        '<p>a <span class="h">half</span> b</p>\n'
        '<p><span class="h">half</span><br/>after</p>\n'
        '<p><span class="cap">O</span><code class="code">nce</code>'
        '<code class="code">more</code></p>\n'
        f'<p><span class="cap">O</span> <code class="code"{normal}>nce</code>'
        f'<code class="code"{normal}>more</code></p>\n'
        '<p><!-- c --><code class="code">x</code></p>\n'
        '<p>type <code class="code">x = 1</code> then press Enter.</p>\n'
        '<p class="dc">Once a <code class="code">x = 1</code> b</p>\n'
        '<p><a class="w96" href="#e">link</a> words</p>\n'
        f'<p><span class="cap">O</span><span class="pic">{img}</span>nce a</p>\n'
        '<p id="e">The end.</p>',
    )
    vertical = page(
        "縦書き",
        '<h1>縦書き</h1>\n<p><code class="code">一行目</code><code class="code">二行目</code></p>',
        lang="ja",
        body_attrs=' class="vrl"',
    )
    siblings = "".join('<span class="ib">w</span> ' for _ in range(300))
    side_by_side = "".join(f'<span class="h">{i}</span>' for i in range(100))
    many = page(
        "Many",
        "<h1>Many</h1>\n"
        f'<p><span class="h">first</span> {siblings}<span class="h">last</span></p>\n'
        f"<p>{side_by_side}</p>",
    )
    css = CSS + (
        # nowrap, not Linux Voice's pre: the port's generator writes no preformatted text yet.
        "code.code { display: inline-block; width: 96%; background: #eee; white-space: nowrap;"
        " font-size: 0.8em }\n"
        ".h { display: inline-block; width: 60% }\n"
        ".w96 { display: inline-block; width: 96% }\n"
        ".cap { float: left; font-size: 3em }\n"
        ".dc::first-letter { float: left; font-size: 3em }\n"
        ".pic { display: block }\n"
        ".ib { display: inline-block }\n"
        ".vrl { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl }\n"
    )
    book(
        out,
        "wide_inline_blocks",
        "Wide Inline Blocks",
        [
            ("opening", "Opening", opening),
            ("lines", "Lines", lines),
            ("vertical", "Vertical", vertical),
            ("many", "Many", many),
        ],
        files=[("a.png", png(40, 30, rgb=(200, 40, 40)))],
        css=css,
    )


def notes_toc(out, nested):
    """A notes file past the last contents entry kept, which the book's NCX names only at its
    first note, as kfxgen's `test_a_notes_file_the_books_toc_names_at_a_note` builds it
    (kfxgen f76bcee, #860): a chapter of note references, then `notes.xhtml`, headed "Notes",
    of endnotes linking back. The NCX's last entry is "Endnotes" at the first note; `nested`
    puts "Note 2", at the second, under it, so "Endnotes" names the file; else its heading
    does. Every entry at a note is passed over as one, so the file is a tail file."""
    claims = " ".join(
        f'Claim {n}<a id="r{n}" epub:type="noteref" href="notes.xhtml#n{n}"><sup>{n}</sup></a>.'
        for n in range(1, 4)
    )
    chapter = page("Chapter", f"<h1>Chapter</h1>\n<p>{claims}</p>")
    notes = page(
        "Notes",
        "<h1>Notes</h1>\n"
        + "".join(
            f'<aside epub:type="endnote" role="doc-endnote" id="n{n}"><p>'
            f'<a href="ch.xhtml#r{n}">{n}</a>. Note {n} text.</p></aside>'
            for n in range(1, 4)
        ),
    )

    def point(n, label, src, kids=""):
        return (
            f'<navPoint id="n{n}" playOrder="{n}"><navLabel><text>{label}</text></navLabel>'
            f'<content src="{src}"/>{kids}</navPoint>'
        )

    child = point(3, "Note 2", "notes.xhtml#n2") if nested else ""
    name = "notes_toc_nested" if nested else "notes_toc_flat"
    book(
        out,
        name,
        "Notes Toc Nested" if nested else "Notes Toc Flat",
        [("ch", None, chapter), ("notes", None, notes)],
        navmap=point(1, "Chapter", "ch.xhtml") + point(2, "Endnotes", "notes.xhtml#n1", child),
    )


def notes_toc_nested(out):
    notes_toc(out, nested=True)


def notes_toc_flat(out):
    notes_toc(out, nested=False)


def main(out):
    out = Path(out)
    for build in (
        text_edges,
        preformatted,
        block_edges,
        tables_more,
        pictures_more,
        fonts_woff,
        package_more,
        listing_rerun,
        marks,
        inline_blocks,
        span_margins,
        contents_under_entries,
        transparent_pngs,
        cell_trailing_id,
        clears,
        shifts,
        unreadable_values,
        deep_nesting,
        pictures_ex,
        table_spacing,
        block_span_pictures,
        wrapper_floats,
        inline_borders,
        wide_inline_blocks,
        notes_toc_nested,
        notes_toc_flat,
    ):
        build(out)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(f"usage: {sys.argv[0]} OUT_DIR")
    main(sys.argv[1])
