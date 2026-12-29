# The Director’s Cut · 0.19

Turn a reflowable DRM-free EPUB in Books into a separate collector’s
edition. The reader can compare the original with the new design before
saving. Work offline. Never edit or overwrite the input, send its text to
a service, guess historical facts, or substitute machine-written prose.

## Acceptance plan

- [x] Add a Director’s Cut workspace in Books for an EPUB from the queue
  or library. Offer a reusable design, configurable title-page imprint,
  an optional editor’s introduction and chapter decorations.
- [x] Ship Victorian Gothic with a richly framed binding, original
  engraved landscape plates, decorated endpapers, an ornamental title
  leaf, period typography, chapter headpieces, drop caps and dividers.
  Supply a factual, optional introductory note for Stoker’s Dracula.
- [x] Keep reflow, source markup, illustrations, internal links, navigation,
  accessibility attributes, credits and license. Retain the source cover
  inside the book when replacing the visible jacket. Validate the input
  and reject unsupported books. Separate new work from the author’s text.
- [x] Use the same rendering code for preview and export. Support desktop
  Save As and web download. Check source and design against the preview
  before writing. Keep book markup confined in the preview.
- [x] Test the unmodified Project Gutenberg 345 fixture. Check every
  chapter, text and links, package integrity, customization, stale input
  and source safety. Render the exported book beside its source, inspect
  in Chromium and embed current screenshots in the 0.19 draft PR.

## Design and verification

Use a separate OPF identifier for the edition and synchronize its NCX.
A source TOC with a labeled doc-toc and no heading gets the same label
as a heading for EPUBCheck. Preserve the navigation targets. Package the
press resources beside the OPF, with the original Gutenberg cover wrapper
before the colophon. Match numbered or semantic chapter headings with
a substantial following paragraph. Skip unrecognized chapters.

The sandbox preview quotes plain text, with the same headpiece and fonts
as the exported book. Reader CSS can change the result. The saved design
is local to the device and excludes the editor’s note. A fingerprint of
the input file and settings ties each export to its preview. Validate the
temporary package and publish under a new name without replacing files.

The unmodified Gutenberg 345 fixture yielded 27 decorated chapters.
EPUBCheck 5.4.0 found no errors or warnings in either the illustrated
edition or a green variant with no note, chapter plates or drop caps.
The regression compares chapter text, anchors, links and image references.
See [the exported opening](../../screenshots/directors-cut/pages.png).
