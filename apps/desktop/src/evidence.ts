// SPDX-License-Identifier: GPL-3.0-or-later
export const categories = ["passage", "object", "character", "event"] as const;
export type Category = (typeof categories)[number];
export type Hit = { part: number; paragraph: number; date: string; source: string; quote: string };
export type Pin = { id: number; added: string; category: Category; term: string; hit: Hit; note: string };
export type Board = { revision: number; pins: Pin[]; threads: [number, number][]; hits: Hit[]; more: boolean };
export type Action =
  | { kind: "read"; query: string }
  | { kind: "pin"; term: string; category: Category; part: number; paragraph: number }
  | { kind: "note"; id: number; text: string }
  | { kind: "thread"; a: number; b: number; linked: boolean }
  | { kind: "remove"; id: number };

export function neighbours(board: Board, id: number) {
  return board.pins.filter((p) => p.id !== id && board.threads.some((pair) => pair.includes(id) && pair.includes(p.id)));
}

export function pinned(pins: Pin[], term: string, h: Hit) {
  return pins.find(
    (p) => p.hit.part === h.part && p.hit.paragraph === h.paragraph && p.term.toLowerCase() === term.toLowerCase(),
  );
}

// Thread ends are at the inner corners. Route long links through the centre gutter.
export function threads(board: Board) {
  const anchors = new Map(board.pins.map((p, i) => [p.id, { x: i % 2 ? 56 : 44, y: 40 + Math.floor(i / 2) * 198 }]));
  return board.threads.map(([a, b]) => {
    const from = anchors.get(a)!,
      to = anchors.get(b)!;
    const bend = from.x === to.x ? (from.x === 44 ? 52 : 48) : 50;
    return { a, b, d: `M${from.x} ${from.y} C${bend} ${from.y - 25},${bend} ${to.y - 25},${to.x} ${to.y}` };
  });
}
