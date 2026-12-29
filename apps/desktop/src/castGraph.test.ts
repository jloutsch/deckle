// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { connections, neighbourhood } from "./castGraph";

const entry = { date: "2001-05-03", part: 1, source: "Journal", quote: "A met B." };
const next = { ...entry, date: "2001-05-04", part: 2 };

test("relationships can be followed in either direction and include neighbour links", () => {
  const edges = connections([
    { name: "A", history: [], aliases: [], connections: { B: [entry, next], C: [next] } },
    { name: "B", history: [], aliases: [], connections: { C: [entry] } },
    { name: "C", history: [], aliases: [], connections: {} },
  ]);
  expect(neighbourhood(edges, "A", next.date, 0).names).toEqual(["C", "B"]);
  expect(neighbourhood(edges, "B", next.date, 0).names).toEqual(["A", "C"]);
  expect(neighbourhood(edges, "C", next.date, 0).shared).toEqual([edges[0]]);
  expect(neighbourhood([], "C", entry.date, 0).total).toBe(0);
});

test("paging keeps every direct link reachable without bringing unrelated pairs into view", () => {
  const edges = Array.from("BCDEFGHI", (b) => ({ a: "A", b, history: [entry] }));
  edges.push({ a: "B", b: "H", history: [entry] });
  const first = neighbourhood(edges, "A", entry.date, 0);
  const last = neighbourhood(edges, "A", entry.date, 1);
  expect(first.pages).toBe(2);
  expect(first.shared).toEqual([]);
  expect(last.shared).toEqual([]);
  expect([...first.names, ...last.names].join("")).toBe("BCDEFGHI");
});
