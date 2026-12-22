// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { recurring, sunday } from "./magazine";
import type { MagazineIssue } from "./types";

test("magazine dates stay on the local calendar Sunday across years and DST", () => {
  expect(sunday("2026-12-27")).toBe("2026-12-27");
  expect(sunday("2026-12-28")).toBe("2027-01-03");
  expect(sunday("2027-03-14", -1)).toBe("2027-03-07");
  expect(sunday("2027-03-14", 1)).toBe("2027-03-21");
});

test("recurring columns only offer the latest earlier byline and no copy", () => {
  const issue = (date: string, byline: string): MagazineIssue => ({
    date, included: true, cover: { name: "Weekend", lines: "", headline: "" },
    stories: [{ layout: "column", column: "At home",
      piece: { id: "1", date: null, letter: false, title: "Old", body: "Private", byline } }],
  });
  const magazines = [issue("2027-01-10", "New"), issue("2027-01-03", "Old"), issue("2027-01-17", "Next")];
  expect([...recurring({ revision: 3, pieces: [], magazines }, "2027-01-17")]).toEqual([["At home", "New"]]);
});
