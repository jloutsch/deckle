// SPDX-License-Identifier: GPL-3.0-or-later
import { DEFAULT_REMARKABLE } from "./exportsView";
import { DEFAULT_READER_SERVER, DEFAULT_WIRELESS, SCREEN_LABEL } from "./types";
import { DAYS } from "./papersView";
import type { DailyConfig, Day, ReadershipView } from "./types";

/** How the paper reaches the reMarkable: its USB link, or an address on the Wi-Fi (`address`). */
export function rmHow(rm: { address?: string }): string {
  return rm.address?.trim() ? `A PDF over Wi-Fi at ${rm.address.trim()}` : "A PDF over its USB web interface";
}

/** The Daily tab's tabs (Daily tab redesign §2): tomorrow's paper first, then what's in it. */
export type Room = "today" | "desk" | "pen" | "magazine" | "press" | "design" | "sections" | "reading" | "editions" | "delivery";

export const ROOMS: { key: Room; title: string }[] = [
  { key: "today", title: "Today" },
  { key: "desk", title: "Editorial desk" },
  { key: "pen", title: "Editor’s Pen" },
  { key: "magazine", title: "Sunday Magazine" },
  { key: "design", title: "Design studio" },
  { key: "press", title: "Press Room" },
  { key: "sections", title: "Sections" },
  { key: "reading", title: "Reading" },
  { key: "editions", title: "Editions" },
  { key: "delivery", title: "Delivery" },
];

/** Somewhere the paper goes, as one row of the Delivery room. `open` rows have settings. */
export interface Place {
  key: "kindle" | "email" | "remarkable" | "exports" | "readers";
  name: string;
  how: string;
  status: string;
  on: boolean;
  open: boolean;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** What an export folder is for, under "Add a folder": on the web the folders are the server's. */
export const exportFolderHint = (web: boolean) =>
  web ? "A folder under /data your reader syncs from" : "iCloud Drive for an iPad, Dropbox for a Kobo or a Boox";

/** Where the paper goes, from the config: the Kindle always, the rest when they're set up. */
export function destinations(cfg: DailyConfig, web = false): Place[] {
  const email = cfg.email;
  const rm = cfg.remarkable ?? DEFAULT_REMARKABLE;
  const exports = cfg.export ?? [];
  return [
    { key: "kindle", name: "Kindle", how: "Over USB when it's plugged in", status: `Keeps ${plural(cfg.keep, "edition")}`, on: true, open: false },
    { key: "email", name: "Email to Kindle", how: "Over Wi-Fi, from your own mail account", status: email?.enabled ? email.to || "On" : "Off", on: !!email?.enabled, open: true },
    { key: "remarkable", name: "reMarkable", how: rmHow(rm), status: rm.enabled ? SCREEN_LABEL[rm.screen] : "Off", on: rm.enabled, open: true },
    {
      key: "exports",
      name: "Export folders",
      how: exportFolderHint(web),
      status: exports.length === 0 ? "None" : exports.length === 1 ? exports[0].name : plural(exports.length, "folder"),
      on: exports.length > 0,
      open: true,
    },
    { key: "readers", name: "Kobo and PocketBook", how: "Found when one is plugged in, nothing to set up", status: "Automatic", on: true, open: false },
  ];
}

/** One row of Delivery (Daily tab redesign §8). `on` is null where there's no switch. */
export interface DeliveryRow {
  key: string;
  name: string;
  how: string;
  status: string;
  on: boolean | null;
  /** It opens to its settings. */
  opens: boolean;
}

const FORMAT_LABEL = { epub: "EPUB", kepub: "KEPUB", pdf: "PDF", bundle: "Bundle" } as const;

/** Rows whose settings every paper shares (many papers §3): a second paper's save leaves them out. */
const HOUSEHOLD = new Set(["reader_server", "wireless", "reading", "subscribed"]);

/**
 * What a second paper shows in place of a household row's settings, which only the main paper
 * (`mainTitle`) can change; null on the main paper (`mainTitle` null) and for the paper's own rows.
 */
export function householdNote(key: string, mainTitle: string | null): string | null {
  return mainTitle !== null && HOUSEHOLD.has(key) ? `Set on ${mainTitle}: every paper shares it.` : null;
}

/** Delivery's two groups: the Kindle (over USB, by email), then other readers. */
export function deliveryGroups(cfg: DailyConfig): { kindle: DeliveryRow[]; others: DeliveryRow[] } {
  const email = cfg.email;
  const rm = cfg.remarkable ?? DEFAULT_REMARKABLE;
  const rs = cfg.reader_server ?? DEFAULT_READER_SERVER;
  const wl = cfg.wireless ?? DEFAULT_WIRELESS;
  return {
    kindle: [
      { key: "usb", name: "Over USB", how: "When it's plugged in. Older papers are removed.", status: `Keeps ${plural(cfg.keep, "paper")}`, on: null, opens: true },
      {
        key: "email",
        name: "By email",
        how: "Over Wi-Fi, from your own mail account",
        status: email?.enabled ? email.to || "No address yet" : "Off",
        on: !!email?.enabled,
        opens: true,
      },
    ],
    others: [
      { key: "remarkable", name: "reMarkable", how: rmHow(rm), status: rm.enabled ? SCREEN_LABEL[rm.screen] : "Off", on: rm.enabled, opens: true },
      ...(cfg.export ?? []).map((e, i) => ({
        key: `folder:${i}`,
        name: e.name,
        how: e.dir,
        status: `${FORMAT_LABEL[e.format]} · ${e.photos === "color" ? "color" : "gray"}`,
        on: null,
        opens: true,
      })),
      { key: "readers", name: "Kobo and PocketBook", how: "Found when one is plugged in, nothing to set up", status: "Automatic", on: null, opens: false },
      { key: "reader_server", name: "KOReader over Wi-Fi", how: "A catalog to download from, and reading progress back", status: rs.enabled ? `Port ${rs.port}` : "Off", on: rs.enabled, opens: true },
      {
        key: "wireless",
        name: "KOReader's calibre connection",
        how: "The paper and your books, sent as soon as it connects",
        status: wl.enabled ? `Port ${wl.port}` : "Off",
        on: wl.enabled,
        opens: true,
      },
    ],
  };
}

/** The press days with `d` switched, in week order; none on means every day. */
export function toggleDay(days: Day[], d: Day): Day[] {
  const on = days.includes(d) ? days.filter((x) => x !== d) : [...days, d];
  return DAYS.filter((x) => on.includes(x));
}

/** "Every day", "Weekdays", or "Mon, Wed and Fri", under the day toggles. */
export function daysLine(days: Day[]): string {
  const ds = DAYS.filter((d) => days.includes(d));
  if (ds.length === 0 || ds.length === 7) return "Every day";
  if (ds.join() === "mon,tue,wed,thu,fri") return "Weekdays";
  if (ds.join() === "sat,sun") return "Weekends";
  const names = ds.map((d) => d[0].toUpperCase() + d.slice(1));
  return names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** Where the paper goes, in one line under the press card (§3): "To your Kindle by email and over USB". */
export function goesLine(cfg: DailyConfig): string {
  const email = cfg.email?.enabled ? cfg.email : null;
  const kindle = !email ? "over USB" : email.usb_too ? "by email and over USB" : "by email";
  const others = destinations(cfg)
    .filter((p) => p.on && (p.key === "remarkable" || p.key === "exports"))
    .map((p) => (p.key === "remarkable" ? "your reMarkable" : p.status));
  return others.length ? `To your Kindle ${kindle}, and to ${join(others)}` : `To your Kindle ${kindle}`;
}

const join = (xs: string[]) => (xs.length < 2 ? (xs[0] ?? "") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);

/** "You usually stop in Sports", once Readership knows; else null. */
export function stopLine(view: ReadershipView | null): string | null {
  const r = view?.enabled ? view.report : null;
  return r && r.opened >= 3 && r.stopSection ? `You usually stop in ${r.stopSection}` : null;
}
