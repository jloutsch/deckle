// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { CONVERTERS, PREVIEWER_MISSING, offerConverter, previewerMissingFor, previewerPill } from "./converter";
import { STAGE_LABEL } from "./types";
import type { PreviewerStatus, Settings } from "./types";

const missing: PreviewerStatus = { found: false, path: null, version: null, download_url: "" };
const found: PreviewerStatus = { found: true, path: "/p", version: "3.88", download_url: "" };
const epub = { title: "Novel", path: "/b/Novel.epub", mode: "cover" as const, fixed_layout: false };
const comic = { title: "Night Train", path: "/c/Night Train.cbz", mode: "cover" as const, fixed_layout: true };
// A fixed-layout AZW3 (or a MOBI with a KF8 part) is already a Kindle book: no Previewer.
const azw3 = { title: "Atlas", path: "/k/Atlas.AZW3", mode: "cover" as const, fixed_layout: true };
const app = import.meta.glob<string>("./App.tsx", { query: "?raw", import: "default", eager: true })["./App.tsx"];

describe("The Kindle converter", () => {
  it("offers three choices on the Sending card", () => {
    expect(CONVERTERS.map((c) => [c.value, c.label])).toEqual([
      ["auto", "Built-in converter, then Kindle Previewer for books it can't do"],
      ["previewer", "Kindle Previewer when installed"],
      ["native", "Built-in converter (beta)"],
    ]);
    expect(PREVIEWER_MISSING).toBe("Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books.");
  });

  it("a book needs Previewer only when it is fixed layout and not already a Kindle book", () => {
    expect(previewerMissingFor(missing, [epub])).toBe(false);
    expect(previewerMissingFor(missing, [epub, comic])).toBe(true);
    expect(previewerMissingFor(missing, [{ ...comic, mode: "ready" }])).toBe(false);
    expect(previewerMissingFor(missing, [azw3, { ...azw3, path: "/k/Atlas.mobi" }, { ...azw3, path: "/k/a.prc" }, { ...azw3, path: "/k/a.azw" }])).toBe(false);
    expect(previewerMissingFor(found, [comic])).toBe(false);
  });

  it("the header pill shows only when a fixed-layout book needs Previewer", () => {
    expect(previewerPill(missing, [epub], false)).toBe(false);
    expect(previewerPill(missing, [epub, comic], false)).toBe(true);
    expect(previewerPill(found, [comic], false)).toBe(false);
    expect(previewerPill(null, [comic], false)).toBe(false);
    // The web app says why in the send bar instead.
    expect(previewerPill(missing, [comic], true)).toBe(false);
    expect(previewerPill(missing, [azw3], false)).toBe(false);
  });

  it("Send never waits for Previewer: each fixed-layout book fails on its own row", () => {
    const start = app
      .slice(app.indexOf("const start = async"), app.indexOf("const sendToKindle"))
      .replace(/\/\/.*$/gm, "");
    expect(start).toContain("await api.runBooks(");
    expect(start).not.toMatch(/previewer/i);
    expect(app).not.toMatch(/sendNeedsPreviewer|previewerNotice/);
  });

  it("names the convert stage for either converter", () => {
    expect(STAGE_LABEL.convert).toBe("Converting");
  });
});

describe("The one-time converter offer", () => {
  const upgrader = { kindle_converter: "previewer", converter_offer_seen: false, welcome_seen: true, damaged: null } as Settings;

  it("is made to an upgrader with Previewer who has seen the welcome", () => {
    expect(offerConverter(upgrader, found)).toBe(true);
  });

  it("is not made when any one condition fails", () => {
    expect(offerConverter({ ...upgrader, kindle_converter: "auto" }, found)).toBe(false);
    expect(offerConverter({ ...upgrader, kindle_converter: "native" }, found)).toBe(false);
    expect(offerConverter({ ...upgrader, converter_offer_seen: true }, found)).toBe(false);
    expect(offerConverter({ ...upgrader, welcome_seen: false }, found)).toBe(false);
    expect(offerConverter({ ...upgrader, damaged: "settings.json is damaged" }, found)).toBe(false);
    expect(offerConverter(upgrader, missing)).toBe(false);
  });

  it("is made to an owner whose settings file is from a release before the setting", () => {
    // What the app reads from such a file, `{"welcome_seen":true}` say: no release saved
    // `kindle_converter`, so it reads `previewer` (commands.rs, `converter_before_the_setting`).
    const fromAnOldFile = { kindle_converter: "previewer", converter_offer_seen: false, welcome_seen: true, damaged: null } as Settings;
    expect(offerConverter(fromAnOldFile, found)).toBe(true);
    // A new install has no file: `auto`, and nothing to answer.
    expect(offerConverter({ ...fromAnOldFile, kindle_converter: "auto", converter_offer_seen: true }, found)).toBe(false);
  });

  it("is shown by the app once the welcome is closed", () => {
    expect(app).toContain('import ConverterOffer from "./ConverterOffer"');
    expect(app).toMatch(/\{!welcomeOpen && offerConverter\(settings, previewer\) && <ConverterOffer settings=\{settings\} onSave=\{saveSettings\} \/>\}/);
  });

  it("waits while Previewer has not been looked for", () => {
    expect(offerConverter(upgrader, null)).toBe(false);
  });
});
