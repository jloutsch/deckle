// SPDX-License-Identifier: GPL-3.0-or-later
export type Design = {
  imprint: string;
  plate: number;
  illustrated: boolean;
  green: boolean;
  initials: boolean;
  introduction: string | null;
};
export type Proof = {
  fingerprint: string;
  chapters: number;
  jacket: string;
  source_cover: string;
  title_leaf: string;
  opening: string;
  original: string;
  css: string;
  introduction: string;
};

export const gothic: Design = {
  imprint: "Deckle  ·  Private Press", plate: 0, illustrated: true, green: false, initials: true, introduction: null,
};

// A note belongs to the source book, never the reusable press settings.
export function preset(design: Design) {
  return JSON.stringify({ ...design, introduction: null });
}

export function restore(raw: string | null): Design {
  try {
    const d = JSON.parse(raw || "null");
    if (typeof d?.imprint === "string" && d.imprint.length <= 60 && [0, 1, 2].includes(d.plate)
      && [d.illustrated, d.green, d.initials].every(v => typeof v === "boolean")) {
      return { imprint: d.imprint, plate: d.plate, green: d.green, illustrated: d.illustrated, initials: d.initials, introduction: null };
    }
  } catch { /* Discard damaged settings. */ }
  return gothic;
}
