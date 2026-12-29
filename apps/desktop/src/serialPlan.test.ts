// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { serialOpening, calendarMonths, previousWeek, releasedIssues, validDates } from "./serialPlan";

test("diary entries can share a day but cannot run backwards", () => {
  const day = "2027-05-03";
  expect(validDates([day, day, "2027-05-06"], day)).toBe(true);
  for (const dates of [[], [""], ["2027-05-02"], ["2027-05-06", day]]) {
    expect(validDates(dates, day)).toBe(false);
  }
});

test("calendar retains all installments across repeated dates and years", () => {
  const m = calendarMonths(["2027-05-03", "2027-05-03", "2027-06-01", "2028-05-03"]);
  expect([...m.keys()]).toEqual(["2027-05", "2027-06", "2028-05"]);
  expect(m.get("2027-05")?.get(3)).toEqual([0, 1]);
  expect(m.get("2028-05")?.get(3)).toEqual([3]);
});

test("a catch-up week groups same-day parts, skips gaps and excludes tomorrow", () => {
  const parts = ["18", "19", "20", "20", "22", "23", "24", "25", "26"].map((day) => ({ date: "2026-09-" + day, minutes: 3 }));
  const issues = releasedIssues(parts, "2026-09-25");
  expect(previousWeek(issues)).toBe("2026-09-18");
  expect(issues.slice(1)).toHaveLength(6);
  expect(issues[2]).toEqual({ date: "2026-09-20", first: 3, last: 4, minutes: 6 });
  expect(issues.at(-1)?.last).toBe(8);
  expect(releasedIssues(parts, "2026-09-17")).toEqual([]);
  expect(previousWeek(issues.slice(1))).toBe("");
});

test("a bookmark never advances the story preview to an unreleased issue", () => {
  const dates = ["2026-09-18", "2026-09-19", "2026-09-19", "2026-09-22"];
  expect(serialOpening(dates, dates[0], dates[1], dates[3])).toBe(1);
  expect(serialOpening(dates, dates[1], dates[1], dates[3])).toBe(2);
  expect(serialOpening(dates, null, dates[1], dates[3])).toBe(3);
});
