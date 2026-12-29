// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { gothic, preset, restore } from "./cutDesign";

test("reuse binding options without carrying a note into another book", () => {
  const d = { ...gothic, green: true, plate: 2, introduction: "Private note" };
  expect(preset(d)).not.toContain("Private note");
  expect(restore(preset(d))).toEqual({ ...d, introduction: null });
  expect(restore(JSON.stringify(d)).introduction).toBeNull();
  expect(restore(preset({ ...d, plate: -1 }))).toEqual(gothic);
  expect(restore("{")).toEqual(gothic);
});
