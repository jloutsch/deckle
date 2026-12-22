// SPDX-License-Identifier: GPL-3.0-or-later
import type { PenBook } from "./types";

export function sunday(date: string, weeks = 0) {
  const day = new Date(date + "T00:00:00Z");
  day.setUTCDate(day.getUTCDate() + (7 - day.getUTCDay()) % 7 + weeks * 7);
  return day.toISOString().slice(0, 10);
}

export function recurring(book: PenBook, date: string) {
  const columns = new Map<string, string>();
  for (const issue of [...(book.magazines ?? [])].sort((a, b) => a.date.localeCompare(b.date))) {
    if (issue.date >= date) continue;
    for (const story of issue.stories) {
      if (story.layout === "column") columns.set(story.column, story.piece.byline);
    }
  }
  return columns;
}
