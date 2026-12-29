// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { neighbours, pinned, threads, type Board } from "./evidence";

const hit = { part: 1, date: "2001-05-03", paragraph: 2, source: "Journal", quote: "The watch was missing." };
const board: Board = {
  revision: 7,
  pins: [1, 3, 5].map((id) => ({
    id,
    added: hit.date,
    term: "watch",
    category: "object",
    hit: { ...hit, part: id },
    note: "",
  })),
  threads: [
    [1, 5],
    [3, 5],
  ],
  hits: [],
  more: false,
};

test("the same phrase in another paragraph can be pinned separately", () => {
  expect(pinned(board.pins, "WATCH", hit)?.id).toBe(1);
  expect(pinned(board.pins, "watch", { ...hit, paragraph: 3 })).toBeUndefined();
  expect(pinned(board.pins, "missing", hit)).toBeUndefined();
});

test("manual threads follow both endpoints and redraw after a removal", () => {
  expect(neighbours(board, 5).map((p) => p.id)).toEqual([1, 3]);
  expect(neighbours(board, 1).map((p) => p.id)).toEqual([5]);
  const after: Board = { ...board, pins: board.pins.slice(1), threads: [[3, 5]] };
  expect(threads(after)).toHaveLength(1);
  expect(threads(after)[0].d).not.toEqual(threads(board)[1].d);
});
