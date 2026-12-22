// SPDX-License-Identifier: GPL-3.0-or-later
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import TomorrowsPaper from "./TomorrowsPaper";
import type { NextPaper, Tile } from "./types";

const date = "2026-12-21";
const tile = (title: string): Tile => ({
  key: "local", kicker: "Local", title, reason: null, dashed: false,
  story: { section: "local", id: title, title },
});
const lead = tile("Station reopens");
const edits = { lead: null, limit: null, omitted: [] };
const draft: NextPaper = {
  date, paper: "The Daily", place: "Southern Pines", number: 355, checked: null,
  press: { edition: date, at: null, stopped: null, next: null, since: date },
  edits, editError: null, weather: true, pages: 20,
  lead, tiles: [], inside: [tile("Train times")], plan: [], off: [], week: [],
};

function render(changes: Partial<NextPaper>) {
  return renderToStaticMarkup(
    <TomorrowsPaper next={{ ...draft, ...changes }} onSections={() => {}} onChange={() => {}} locked={false}>
      <span>Press controls</span>
    </TomorrowsPaper>,
  );
}

test("the dated draft includes inside headlines and can keep the automatic lead", () => {
  const html = render({});
  expect(html).toContain("21 December 2026");
  expect(html).toContain("Keep as lead");
  expect(html).toContain("More headlines (1)");
  expect(html).toContain("Train times");
  expect(html).not.toContain("Printed this morning");
});

test("pinning survives a refresh and a missing lead can return to automatic selection", () => {
  const pinned = { ...edits, lead: lead.story };
  expect(render({ edits: pinned })).not.toContain("Keep as lead");
  const fallback = render({ edits: pinned, lead: null });
  expect(fallback).toContain("Your chosen lead is unavailable");
  expect(fallback).toContain("Choose the lead automatically");
});

test("a damaged edits file leaves the press available and hides editing controls", () => {
  const html = render({ editError: "Unable to read edition-edits.json" });
  expect(html).toContain('role="alert"');
  expect(html).not.toContain("News story limit");
  expect(html).toContain("Press controls");
});

test("the live reader is opt-in and keeps the issue controls available", () => {
  const html = render({});
  expect(html).toContain('aria-pressed="true">Headlines');
  expect(html).toContain('aria-pressed="false">Live preview');
  expect(html).not.toContain("proof-frame");
  expect(html).toContain("News story limit");
});

test("a locked issue reopens in the reader with no source refresh or editing", () => {
  const html = render({ locked: true });
  expect(html).toContain("Unlock edition");
  expect(html).toContain("proof-frame");
  expect(html).not.toContain("Reload sources");
  expect(html).not.toContain("News story limit");
  expect(html).toContain("Press controls");
});
