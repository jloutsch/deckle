// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { applyTemplate, arrange, customize, design, move, template } from "./layout";
import type { IssueEdits, NewspaperProof } from "./types";

const stories = Object.fromEntries(["Rail", "River", "Woods"].map(title => [title, { section: "local", id: title, title }]));
const proof: NewspaperProof = {
  snapshot: 1, file: "front.xhtml", chapters: ["local", "world"].map(key => ({key, title: key, file: key})), photos: {}, xhtml: "", css: "", images: {},
  front: Object.keys(stories), stories, news: ["local", "world"],
};
const edits: IssueEdits = { lead: null, limit: 4, omitted: [] };

test("moving a tile to the top selects the new lead without mutating the undo state", () => {
  const next = arrange(edits, proof, move(proof.front, 2, 0));
  expect(next.lead).toBe(stories.Woods);
  expect(next.layout?.order.map(s => s.id)).toEqual(["Woods", "Rail", "River"]);
  expect(next.limit).toBe(4);
  expect(edits.lead).toBeNull();
  expect(proof.front[0]).toBe("Rail");
});

test("templates keep section order and sizes but never copy article details", () => {
  const styled = customize(edits, stories.River, { headline: "New bridge", size: "feature", section: "world", photo: 2 });
  const preset = template("Weekend", proof, styled.layout!);
  expect(preset).toEqual({ name: "Weekend", sections: proof.news, sizes: ["feature", "auto"] });
  const applied = applyTemplate(edits, { ...proof, front: ["Rail", "Woods"] }, preset);
  expect(design(applied.layout, stories.Woods)).toMatchObject({ size: "feature", headline: null, photo: null, section: null });
});
