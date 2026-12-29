// SPDX-License-Identifier: GPL-3.0-or-later
export const papers = [
  ["sn83030214", "New-York Tribune"],
  ["sn83030272", "The Sun"],
  ["sn83045462", "Evening Star"],
  ["sn85066387", "The San Francisco Call"],
];
export type Reference = { paper: string; date: string; page: number; title: string; id: string };
export type ArchivePage = Reference & { source: string; image: string; total: number; text: string };
export const titanic = { paper: papers[0][0], date: "1912-04-16", page: 1 };

export function stepDay(date: string, shift: number) {
  const day = new Date(date + "T00:00:00Z");
  if (!Number.isFinite(day.valueOf())) return "";
  day.setUTCDate(day.getUTCDate() + shift);
  const next = day.toISOString().slice(0, 10);
  return next >= "1756-01-01" && next <= "1930-12-31" ? next : "";
}

export function matches(text: string, value: string) {
  const q = value.trim();
  if (!q) return [text];
  return text.split(new RegExp("(" + q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + ")", "gi"));
}
