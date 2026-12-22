// SPDX-License-Identifier: GPL-3.0-or-later
import type { NewspaperProof } from "./types";

// Copy text and typesetting only. Never mount feed markup, live links or remote images.
const tags = new Set("a b blockquote br code dd div dl dt em figcaption figure h1 h2 h3 h4 h5 h6 hr i img li ol p pre s small span strong sub sup table tbody td th thead tr u ul".split(" "));

export function proofPage(proof: NewspaperProof): HTMLElement {
  const xml = new DOMParser().parseFromString(proof.xhtml, "application/xml");
  const body = xml.querySelector("body");
  if (!body || xml.querySelector("parsererror")) throw new Error("Invalid EPUB page");
  function copy(node: Node, parent: HTMLElement) {
    if (node.nodeType === Node.TEXT_NODE) {
      parent.append(node.textContent ?? "");
      return;
    }
    if (!(node instanceof Element) || !tags.has(node.localName)) return;
    const el = document.createElement(node.localName);
    for (const attr of ["id", "class", "colspan", "rowspan", "alt"]) {
      const value = node.getAttribute(attr);
      if (value) el.setAttribute(attr, value);
    }
    if (el instanceof HTMLImageElement) {
      const src = proof.images[node.getAttribute("src") ?? ""];
      if (!src || !/^data:image\/(png|jpeg);base64,/.test(src)) return;
      el.src = src;
    }
    const href = node.getAttribute("href");
    if (el instanceof HTMLAnchorElement && href && /^(?:(?:front|s\d+)\.xhtml)?(?:#[\w-]+)?$/.test(href)) {
      el.href = "#";
      el.dataset.target = href;
    }
    if (el.matches("h2.headline, p.jumphead") && proof.stories[proof.file + "#" + el.id]) {
      el.dataset.story = proof.file + "#" + el.id;
      if (!el.querySelector("a") && el.matches("h2")) {
        el.tabIndex = 0;
        el.setAttribute("role", "button");
      }
    }
    parent.append(el);
    for (const child of node.childNodes) copy(child, el);
  }
  const page = document.createElement("article");
  for (const child of body.childNodes) copy(child, page);
  return page;
}
