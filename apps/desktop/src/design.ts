// SPDX-License-Identifier: GPL-3.0-or-later
import { faceFamily, mastheadChoice } from "./mastheadView";
import type { DailyConfig, PaperDesign } from "./types";

export const original: PaperDesign = {
  typography: "serif", density: "regular", columns: "two", rules: "double", pictures: "original", photo_width: "full",
  opening: "plain", quotes: "ruled", separator: "line",
};
export const presets = {
  broadsheet: { ...original, face: "consent", density: "compact", columns: "three" },
  morning: { ...original, face: "sans", opening: "strong", quotes: "off", separator: "space", typography: "sans", columns: "one", rules: "fine", pictures: "none" },
  review: { ...original, face: "bodoni", opening: "dropcap", quotes: "display", separator: "ornament", density: "airy", columns: "one", rules: "none" },
  financial: { ...original, face: "caslon", typography: "mixed", density: "compact", columns: "three", rules: "fine", pictures: "mono" },
  local: { ...original, face: "grenze", typography: "mixed", rules: "bold" },
} satisfies Record<string, PaperDesign>;
export const names = Object.keys(presets) as (keyof typeof presets)[];
export const options = {
  typography: ["serif", "mixed", "sans"], density: ["compact", "regular", "airy"],
  columns: ["one", "two", "three"], rules: ["fine", "double", "bold", "none"],
  pictures: ["original", "mono", "none"],
  opening: ["plain", "strong", "dropcap"], quotes: ["ruled", "display", "off"],
  separator: ["line", "ornament", "space"],
} as const;
export const fields = Object.keys(options) as (keyof typeof options)[];
export function matches(a: PaperDesign, b: PaperDesign) {
  return (a.photo_width ?? "full") === (b.photo_width ?? "full") && a.face === b.face && fields.every(k => a[k] === b[k]);
}
export function isSunday(date: string) {
  return new Date(date + "T00:00:00Z").getUTCDay() === 0;
}
export function styleFor(c: DailyConfig, sunday: boolean) {
  return (sunday && c.sunday_design) || c.design || original;
}
export function family(face?: string) {
  const choice = mastheadChoice(face);
  return faceFamily(choice === "file" ? "consent" : choice) + ", Georgia, serif";
}
