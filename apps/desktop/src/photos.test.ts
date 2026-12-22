// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { placePhotos } from "./photos";

test("the lead opens the story and subsequent photos follow complete paragraphs", () => {
  expect(placePhotos(0, 8)).toEqual([]);
  expect(placePhotos(1, 4)).toEqual([0]);
  expect(placePhotos(2, 3)).toEqual([0, 2]);
  expect(placePhotos(3, 6)).toEqual([0, 2, 4]);
  expect(placePhotos(3, 1)).toEqual([0, 1, 1]);
});
