// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { matches, stepDay } from "./archivePage";

test("archive dates do not shift with the reader's timezone", () => {
  expect(stepDay("1912-04-16", -1)).toBe("1912-04-15");
  expect(stepDay("1912-03-01", -1)).toBe("1912-02-29");
  expect(stepDay("1930-12-31", 1)).toBe("");
  expect(stepDay("1756-01-01", -1)).toBe("");
});

test("search quotes OCR literally and preserves its spelling", () => {
  expect(matches("TITANIC. Titanic?", "titanic")).toEqual(["", "TITANIC", ". ", "Titanic", "?"]);
  expect(matches("a [.*] b", "[.*]")).toEqual(["a ", "[.*]", " b"]);
});
