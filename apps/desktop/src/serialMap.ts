// SPDX-License-Identifier: GPL-3.0-or-later
export type Place = { name: string; lat: number; lon: number; quote: string };
export type Event = { date: string; part: number; source: string; heading: string; quote: string; places: Place[] };
export function mentions(events: Event[]) {
  const unique = new Map<string, Place>();
  for (const e of events) for (const p of e.places) if (!unique.has(p.name)) unique.set(p.name, p);
  return Array.from(unique.values()).sort((a, b) => a.name.localeCompare(b.name));
}

export function entries(events: Event[], name: string, query: string) {
  const needle = query.trim().toLowerCase();
  return events
    .filter(
      (e) =>
        (!name || e.places.some((p) => p.name === name)) &&
        [
          e.source,
          e.heading,
          e.date,
          e.places.find((p) => p.name === name)?.quote ?? e.quote,
          ...e.places.map((p) => p.name),
        ].some((s) => s.toLowerCase().includes(needle)),
    )
    .reverse();
}

// Same Mercator coordinates as tools/serial-atlas.py, in degrees.
export function project(p: Place) {
  return { x: p.lon, y: (-180 / Math.PI) * Math.asinh(Math.tan((Math.max(-85, Math.min(85, p.lat)) * Math.PI) / 180)) };
}

export function frame(places: Place[], width: number, height: number) {
  const pins = places.map(project);
  const xs = pins.map((p) => p.x),
    ys = pins.map((p) => p.y);
  const l = Math.min(...xs),
    r = Math.max(...xs),
    t = Math.min(...ys),
    b = Math.max(...ys);
  return {
    x: (l + r) / 2,
    y: (t + b) / 2,
    scale: Math.min((width - 94) / Math.max(5, r - l), (height - 120) / Math.max(5, b - t)),
  };
}

// Reserve space for every marker before fitting labels in the remaining gaps.
export function labels(points: { x: number; y: number; name: string }[], width: number, height: number) {
  const boxes = points.map(({ x, y }) => ({ x: x - 10, y: y - 10, w: 20, h: 20 }));
  boxes.push({ x: 0, y: 0, w: 53, h: 138 }, { x: width - 63, y: 0, w: 63, h: 84 });
  return points.map((point) => {
    const w = point.name.length * 7 + 14;
    for (const [dx, dy] of [
      [-w / 2, -36],
      [-w / 2, 13],
      [13, -11],
      [-w - 13, -11],
      [-w - 9, 10],
      [9, -31],
      [-w - 9, -31],
      [9, 10],
    ]) {
      const x = point.x + dx,
        y = point.y + dy;
      if (x < 3 || x + w > width - 3 || y < 3 || y + 22 > height - 4) continue;
      if (boxes.some((b) => x < b.x + b.w && x + w > b.x && y < b.y + b.h && y + 22 > b.y)) continue;
      boxes.push({ x, y, w, h: 22 });
      return { left: dx, top: dy, width: w };
    }
  });
}
