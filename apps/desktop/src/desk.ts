// SPDX-License-Identifier: GPL-3.0-or-later
import type { Desk, DeskRow } from "./types";

export const emptyDesk: Desk = { group: false, balanced: false, updates: false, minutes: 0, following: [] };

export function follow(desk: Desk, raw: string): Desk {
  const phrase = raw.trim().replace(/\s+/g, " ");
  if (!phrase || desk.following.some(x => x.toLowerCase() === phrase.toLowerCase())) return desk;
  return { ...desk, following: [...desk.following, phrase] };
}

export function mix(rows: DeskRow[]) {
  const sections = new Map<string, number>();
  let words = 0, duplicates = 0, related = 0, changes = 0;
  for (const row of rows) {
    words += row.words;
    sections.set(row.section, (sections.get(row.section) ?? 0) + 1);
    if (row.coverage?.change) changes++;
    for (const r of row.coverage?.reports ?? []) {
      if (r.duplicate) duplicates++;
      else related++;
    }
  }
  return { sections, minutes: Math.ceil(words / 220), duplicates, related, changes };
}
