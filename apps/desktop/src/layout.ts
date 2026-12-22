// SPDX-License-Identifier: GPL-3.0-or-later
import type { Design, EditionStory, IssueEdits, Layout, NewspaperProof, TileSize } from "./types";

export const sameStory = (a: EditionStory, b: EditionStory) => a.section === b.section && a.id === b.id;
export const emptyLayout: Layout = { order: [], sections: [], designs: [] };
export const sizes: TileSize[] = ["auto", "headline", "brief", "standard", "feature"];

export function design(layout: Layout, story: EditionStory): Design {
  return layout.designs.find(d => sameStory(d.story, story)) ??
    { story, headline: null, section: null, size: "auto", photo: null, crop: "original" };
}

export function customize(edits: IssueEdits, story: EditionStory, patch: Partial<Design>): IssueEdits {
  const layout = edits.layout ?? emptyLayout;
  const designs = layout.designs.filter(d => !sameStory(d.story, story));
  return { ...edits, layout: { ...layout, designs: [...designs, { ...design(layout, story), ...patch }] } };
}

export function move<T>(items: T[], from: number, to: number) {
  const result = [...items];
  result.splice(to, 0, ...result.splice(from, 1));
  return result;
}

export function arrange(edits: IssueEdits, proof: NewspaperProof, keys: string[]): IssueEdits {
  const order = keys.map(k => proof.stories[k]);
  return { ...edits, lead: order[0] ?? null, layout: { ...(edits.layout ?? emptyLayout), order } };
}

export function sectionOrder(proof: NewspaperProof) {
  return proof.chapters.map(c => c.key).filter(k => !k.startsWith("nudge:") && !k.startsWith("nudge-ok:"));
}

export interface Template { name: string; sections: string[]; sizes: TileSize[] }
export function template(name: string, proof: NewspaperProof, layout: Layout): Template {
  return { name, sections: sectionOrder(proof), sizes: proof.front.slice(1).map(k => design(layout, proof.stories[k]).size) };
}
export function applyTemplate(edits: IssueEdits, proof: NewspaperProof, preset: Template) {
  let result = arrange(edits, proof, proof.front);
  for (const [i, key] of proof.front.slice(1).entries()) {
    result = customize(result, proof.stories[key], { size: preset.sizes[i] ?? "auto" });
  }
  return { ...result, layout: { ...result.layout!, sections: preset.sections } };
}
