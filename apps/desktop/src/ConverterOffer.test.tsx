// SPDX-License-Identifier: GPL-3.0-or-later
import { isValidElement } from "react";
import type { ReactElement, ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import en from "./locales/en.json";
import type { Settings } from "./types";

// The component is called as a plain function: no DOM here, so its hooks are stubbed and the
// returned element tree is searched for the buttons and the Escape handler.
vi.mock("react", async (orig) => ({ ...(await orig<typeof import("react")>()), useRef: () => ({ current: null }), useEffect: () => {} }));
vi.mock("./i18n", () => ({ useI18n: () => ({ t: (k: string) => (en as Record<string, string>)[k] ?? k }) }));

const { default: ConverterOffer } = await import("./ConverterOffer");

const settings = { kindle_converter: "previewer", converter_offer_seen: false, welcome_seen: true } as Settings;

function find(node: ReactNode, test: (e: ReactElement<Record<string, unknown>>) => boolean): ReactElement<Record<string, unknown>> | null {
  if (!isValidElement<Record<string, unknown>>(node)) return null;
  if (test(node)) return node;
  const kids = node.props.children as ReactNode;
  for (const k of Array.isArray(kids) ? kids : [kids]) {
    const hit = find(k, test);
    if (hit) return hit;
  }
  return null;
}
const text = (n: ReactNode): string => (typeof n === "string" ? n : Array.isArray(n) ? n.map(text).join("") : isValidElement<{ children?: ReactNode }>(n) ? text(n.props.children) : "");

function offer() {
  const saved: Settings[] = [];
  const tree = ConverterOffer({ settings, onSave: (s: Settings) => saved.push(s) }) as ReactElement;
  const button = (label: string) => find(tree, (e) => e.type === "button" && text(e.props.children as ReactNode) === label)!;
  return { saved, tree, button };
}

describe("The converter offer", () => {
  it("says what the English words say", () => {
    const { tree } = offer();
    const all = text(tree);
    expect(all).toContain("Make Kindle books without Kindle Previewer?");
    expect(all).toContain("The built-in converter is in beta.");
    expect(all).toContain("You can change this later in Settings → Sending.");
  });

  it("Use the built-in converter saves auto and that the offer is seen", () => {
    const { saved, button } = offer();
    (button("Use the built-in converter").props.onClick as () => void)();
    expect(saved).toEqual([{ ...settings, kindle_converter: "auto", converter_offer_seen: true }]);
  });

  it("Keep Kindle Previewer saves only that the offer is seen", () => {
    const { saved, button } = offer();
    (button("Keep Kindle Previewer").props.onClick as () => void)();
    expect(saved).toEqual([{ ...settings, converter_offer_seen: true }]);
  });

  it("closing with Escape is the same as Keep", () => {
    const { saved, tree } = offer();
    const card = find(tree, (e) => typeof e.props.onKeyDown === "function")!;
    (card.props.onKeyDown as (e: { key: string }) => void)({ key: "a" });
    expect(saved).toEqual([]);
    (card.props.onKeyDown as (e: { key: string }) => void)({ key: "Escape" });
    expect(saved).toEqual([{ ...settings, converter_offer_seen: true }]);
  });
});
