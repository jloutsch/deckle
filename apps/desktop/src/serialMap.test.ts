// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { entries, mentions, project, frame } from "./serialMap";

const london = { name: "London", lat: 51.5, lon: -0.1, quote: "Leaving London" };
const port = { name: "Varna", lat: 43.2, lon: 27.9, quote: "At Varna" };
const first = { part: 1, date: "2001-05-03", heading: "May", source: "Journal", quote: "Morning", places: [london] };
const events = [
  first,
  { ...first, part: 2, places: [] },
  { ...first, part: 3, date: "2001-07-06", source: "Log", places: [port, london] },
];

test("timeline keeps unlocated parts and filters by document and place", () => {
  expect(entries(events, "", "").map((e) => e.part)).toEqual([3, 2, 1]);
  expect(entries(events, "London", "journal")).toEqual([first]);
  expect(entries(events, "", "VARNA")).toEqual([events[2]]);
  expect(mentions(events)).toEqual([london, port]);
});

test("rewinding hides later pins, search matches and extent", () => {
  const early = events.slice(0, 2);
  expect(mentions(early)).toEqual([london]);
  expect(entries(early, "", "Varna")).toEqual([]);
  const view = frame(mentions(early), 400, 320);
  expect(view.x).toEqual(project(london).x);
  expect(view.scale).toBeGreaterThan(frame(mentions(events), 400, 320).scale);
});
