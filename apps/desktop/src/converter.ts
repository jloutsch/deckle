// SPDX-License-Identifier: GPL-3.0-or-later
// What makes the Kindle book (native KFX design, "Integration (phase 4)"): Kindle Previewer or
// the built-in converter. Only a fixed-layout book still needs Previewer.
import type { BookRow, PreviewerStatus, RunTarget, Settings } from "./types";

export const CONVERTERS: { value: Settings["kindle_converter"]; label: string }[] = [
  { value: "previewer", label: "Kindle Previewer when installed" },
  { value: "native", label: "Built-in converter (beta)" },
  { value: "auto", label: "Built-in converter, then Kindle Previewer for books it can't do" },
];

/** The Sending card's words when Previewer isn't there, after "Kindle Previewer wasn't found". */
export const PREVIEWER_MISSING = "Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books.";

type Row = Pick<BookRow, "mode" | "fixed_layout">;

/** A fixed-layout book still to convert: only Kindle Previewer makes it. */
export const needsPreviewer = (b: Row) => b.fixed_layout && b.mode !== "ready";

/** Sending `books` to `target` stops for Previewer: it isn't there and one of them needs it. A
 * reMarkable gets an EPUB or a PDF, never a Kindle book. */
export function sendNeedsPreviewer(previewer: PreviewerStatus | null, target: RunTarget, books: Row[]): boolean {
  return !previewer?.found && target.kind !== "remarkable" && books.some(needsPreviewer);
}

/** The header's "Kindle Previewer not found": on the desktop, once the search is done, when a
 * book in the list needs it. */
export function previewerPill(previewer: PreviewerStatus | null, books: Row[], web: boolean): boolean {
  return !web && !!previewer && !previewer.found && books.some(needsPreviewer);
}
