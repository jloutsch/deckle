// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { CONVERTERS, PREVIEWER_MISSING, previewerPill, sendNeedsPreviewer } from "./converter";
import { STAGE_LABEL } from "./types";
import type { PreviewerStatus, RunTarget } from "./types";

const missing: PreviewerStatus = { found: false, path: null, version: null, download_url: "" };
const found: PreviewerStatus = { found: true, path: "/p", version: "3.88", download_url: "" };
const kindle: RunTarget = { kind: "device", root: "/V" };
const epub = { mode: "cover" as const, fixed_layout: false };
const comic = { mode: "cover" as const, fixed_layout: true };

describe("The Kindle converter", () => {
  it("offers three choices on the Sending card", () => {
    expect(CONVERTERS.map((c) => [c.value, c.label])).toEqual([
      ["previewer", "Kindle Previewer when installed"],
      ["native", "Built-in converter (beta)"],
      ["auto", "Built-in converter, then Kindle Previewer for books it can't do"],
    ]);
    expect(PREVIEWER_MISSING).toBe("Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books.");
  });

  it("without Previewer, holds back only a fixed-layout book", () => {
    expect(sendNeedsPreviewer(missing, kindle, [epub])).toBe(false);
    expect(sendNeedsPreviewer(missing, kindle, [epub, comic])).toBe(true);
    expect(sendNeedsPreviewer(missing, { kind: "folder", path: "/out" }, [comic])).toBe(true);
    // A reMarkable gets a PDF or an EPUB, and a finished KFX is copied as is.
    expect(sendNeedsPreviewer(missing, { kind: "remarkable" }, [comic])).toBe(false);
    expect(sendNeedsPreviewer(missing, kindle, [{ mode: "ready", fixed_layout: true }])).toBe(false);
    expect(sendNeedsPreviewer(found, kindle, [comic])).toBe(false);
  });

  it("the header pill shows only when a fixed-layout book needs Previewer", () => {
    expect(previewerPill(missing, [epub], false)).toBe(false);
    expect(previewerPill(missing, [epub, comic], false)).toBe(true);
    expect(previewerPill(found, [comic], false)).toBe(false);
    expect(previewerPill(null, [comic], false)).toBe(false);
    // The web app says why in the send bar instead.
    expect(previewerPill(missing, [comic], true)).toBe(false);
  });

  it("names the convert stage for either converter", () => {
    expect(STAGE_LABEL.convert).toBe("Converting");
  });
});
