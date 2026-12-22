// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { emptyDesk, follow, mix } from "./desk";

test("follow normalizes spaces and ignores duplicates without changing the paper defaults", () => {
  const desk = follow(emptyDesk, "  Town   council  ");
  expect(desk.following).toEqual(["Town council"]);
  expect(follow(desk, "town COUNCIL")).toBe(desk);
  expect(follow(desk, " ")).toBe(desk);
  expect(emptyDesk.following).toEqual([]);
});

test("news minutes include related articles once and exclude merged copies", () => {
  const story = { section: "Town", source: "Gazette", title: "Markets", words: 110 };
  const coverage = { secondary: true, following: null, reports: [], change: null };
  const stats = mix([
    { ...story, coverage: { ...coverage, secondary: false, change: { previous: "Old", current: "New" },
      reports: [true, false].map(duplicate => ({ ...story, duplicate })) } },
    { ...story, section: "Business", coverage },
  ]);
  expect(stats).toEqual({ sections: new Map([["Town",1],["Business",1]]), minutes: 1, duplicates: 1, related: 1, changes: 1 });
  expect(mix([{ ...story, words: 221, coverage: null }]).minutes).toBe(2);
});
