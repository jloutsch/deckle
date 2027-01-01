// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { newest } from "./newest";

test("an answer that comes back after a newer request started is dropped (#27)", () => {
  const begin = newest();
  const slowA = begin();
  const fastB = begin();
  expect(fastB()).toBe(true);
  expect(slowA()).toBe(false);
  const c = begin();
  expect(fastB()).toBe(false);
  expect(c()).toBe(true);
});
