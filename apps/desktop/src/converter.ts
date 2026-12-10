// SPDX-License-Identifier: GPL-3.0-or-later
// What makes the Kindle book (native KFX design, "Integration (phase 4)"): Kindle Previewer or
// the built-in converter. Only a fixed-layout book still needs Previewer, and fails on its own row
// without it.
import type { BookRow, PreviewerStatus, Settings } from "./types";

export const CONVERTERS: { value: Settings["kindle_converter"]; label: string }[] = [
  { value: "auto", label: "Built-in converter, then Kindle Previewer for books it can't do" },
  { value: "previewer", label: "Kindle Previewer when installed" },
  { value: "native", label: "Built-in converter (beta)" },
];

/** The Sending card's words when Previewer isn't there, after "Kindle Previewer wasn't found". */
export const PREVIEWER_MISSING = "Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books.";

type Row = Pick<BookRow, "path" | "mode" | "fixed_layout">;

/** A Kindle file (deckle-mobi `is_mobi_file`): fixed layout, it is already what Previewer makes. */
const KINDLE_FILE = /\.(mobi|azw|azw3|prc)$/i;

/** A fixed-layout book still to convert: only Kindle Previewer makes it. */
export const needsPreviewer = (b: Row) => b.fixed_layout && b.mode !== "ready" && !KINDLE_FILE.test(b.path);

/** Previewer was looked for, isn't there, and a book in `books` needs it. */
export const previewerMissingFor = (previewer: PreviewerStatus | null, books: Row[]) => !!previewer && !previewer.found && books.some(needsPreviewer);

/** The header's "Kindle Previewer not found": on the desktop, once the search is done, when a
 * book in the list needs it. */
export function previewerPill(previewer: PreviewerStatus | null, books: Row[], web: boolean): boolean {
  return !web && previewerMissingFor(previewer, books);
}

/** The one-time question after the update: the settings say Kindle Previewer (a settings file
 * from a release before the setting reads so), Previewer is installed, the welcome is out of the
 * way, and the settings file reads (a save is refused while it is damaged). */
export function offerConverter(s: Settings, previewer: PreviewerStatus | null): boolean {
  return s.kindle_converter === "previewer" && !s.converter_offer_seen && s.welcome_seen && !s.damaged && !!previewer?.found;
}
