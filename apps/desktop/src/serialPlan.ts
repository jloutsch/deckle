// SPDX-License-Identifier: GPL-3.0-or-later
export interface Run {
  today: string;
  read_through: string | null;
  revision: number;
  fingerprint: string;
  title: string;
  author: string;
  previous: boolean;
  recap: boolean;
  cards: boolean;
  complete: boolean;
  parts: {
    detected: boolean;
    source: string;
    guide: { ai: boolean; fallback: boolean; recap: string; cards: { name: string; part: number; quote: string }[] };
    date: string;
    heading: string;
    opening: string;
    minutes: number;
  }[];
}

export type SerialAction =
  | { kind: "read" }
  | { kind: "bookmark"; revision: number; date: string | null }
  | { kind: "summary"; revision: number; index: number; restore: boolean }
  | { kind: "stop"; revision: number }
  | { kind: "aids"; revision: number; previous: boolean; recap: boolean; cards: boolean }
  | {
      kind: "prepare";
      diary: boolean;
      book_order: boolean;
      path: string;
      start: string;
      minutes: number;
      selection?: {
        revision: number;
        fingerprint: string;
        first: number;
        dates: string[];
        previous: boolean;
        recap: boolean;
        cards: boolean;
      };
    };

export function validDates(dates: string[], start: string) {
  return dates.length > 0 && dates.every((d, i) => d >= (dates[i - 1] ?? start) && d.length === 10);
}

export function calendarMonths(dates: string[]) {
  const months = new Map<string, Map<number, number[]>>();
  dates.forEach((date, index) => {
    const key = date.slice(0, 7);
    if (!months.has(key)) months.set(key, new Map());
    const days = months.get(key)!;
    const day = Number(date.slice(8));
    if (!days.has(day)) days.set(day, []);
    days.get(day)!.push(index);
  });
  return months;
}

export type CatchRange = { first: string; last: string };

export function releasedIssues(parts: Pick<Run["parts"][number], "date" | "minutes">[], today: string) {
  const issues: { date: string; first: number; last: number; minutes: number }[] = [];
  for (const [idx, part] of parts.entries()) {
    if (part.date > today) break;
    const last = issues.at(-1);
    if (last?.date === part.date) {
      last.last = idx + 1;
      last.minutes += part.minutes;
    } else issues.push({ date: part.date, first: idx + 1, last: idx + 1, minutes: part.minutes });
  }
  return issues;
}

export function previousWeek(issues: { date: string }[]) {
  const last = issues.at(-1);
  if (!last) return "";
  const cutoff = Date.parse(last.date) - 6 * 86400000;
  return issues.filter((day) => Date.parse(day.date) < cutoff).at(-1)?.date ?? "";
}

// With a bookmark, preview the first unread release, or stay on the last
// read issue until another one is released.
export function serialOpening(dates: string[], readThrough: string | null, today: string, next: string) {
  if (readThrough) {
    const unread = dates.findIndex((date) => date > readThrough && date <= today);
    return unread >= 0 ? unread : Math.max(0, dates.lastIndexOf(readThrough));
  }
  const upcoming = dates.findIndex((date) => date >= next);
  return upcoming < 0 ? Math.max(0, dates.length - 1) : upcoming;
}
