// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { formatSelection } from "./pen";

test("emphasis selects the words inside the markers", () => {
  expect(formatSelection("The river", 4, 9, "**")).toEqual({ body: "The **river**", start: 6, end: 11 });
  expect(formatSelection("", 0, 0, "*")).toEqual({ body: "**", start: 1, end: 1 });
});

test("block formatting starts at the beginning of each selected line", () => {
  expect(formatSelection("A\nOne\nTwo", 3, 9, "> ").body).toBe("A\n> One\n> Two");
  expect(formatSelection("\nA", 0, 0, "## ").body).toBe("## \nA");
});
