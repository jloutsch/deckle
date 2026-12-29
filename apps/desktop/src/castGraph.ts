// SPDX-License-Identifier: GPL-3.0-or-later
import type { Profile } from "./SerialProfiles";

export type Citation = { date: string; part: number; source: string; quote: string };
export type Edge = { a: string; b: string; history: Citation[] };

export function connections(cast: Profile[]): Edge[] {
  return cast.flatMap((p) => Object.entries(p.connections).map(([b, history]) => ({ a: p.name, b, history })));
}

export function neighbourhood(edges: Edge[], center: string, through: string, page: number) {
  const direct = edges.filter((e) => e.a === center || e.b === center);
  const other = (e: Edge) => (e.a === center ? e.b : e.a);
  const fresh = (e: Edge) => e.history[0].date === through;
  direct.sort(
    (a, b) => Number(fresh(b)) - Number(fresh(a)) || b.history.length - a.history.length || other(a).localeCompare(other(b)),
  );
  const pages = Math.ceil(direct.length / 6);
  const visible = direct.slice(page * 6, page * 6 + 6);
  const names = visible.map(other);
  const shared = edges.filter((e) => names.includes(e.a) && names.includes(e.b));
  return { names, visible, shared, pages, total: direct.length };
}
