// SPDX-License-Identifier: GPL-3.0-or-later
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { Capabilities, PreviewerStatus, Settings } from "../types";

const caps: Capabilities = { web: false, previewer: false, usb: true, keychain: true, updater: true, reveal: true, schedule: "install" };
vi.mock("../capabilities", () => ({ useCapabilities: () => caps }));

const { default: Sending } = await import("./Sending");

const settings = { cde: "auto", kindle_converter: "native", previewer_path: null } as Settings;
const missing: PreviewerStatus = { found: false, path: null, version: null, download_url: "https://example.invalid/previewer" };
const found: PreviewerStatus = { found: true, path: "/p", version: "3.88", download_url: "" };

/** The card's HTML, with the apostrophes React escapes put back. */
const render = (previewer: PreviewerStatus) =>
  renderToStaticMarkup(<Sending settings={settings} set={() => {}} previewer={previewer} onPickPreviewer={() => {}} devices={[]} onKindles={() => {}} />).replaceAll("&#x27;", "'");

describe("Sending", () => {
  it("shows the three converters, the saved one chosen", () => {
    const html = render(missing);
    expect(html).toContain("<legend>What makes the Kindle book</legend>");
    for (const label of ["Kindle Previewer when installed", "Built-in converter (beta)", "Built-in converter, then Kindle Previewer for books it can't do"]) {
      expect(html).toContain(`<strong>${label}</strong>`);
    }
    expect(html.match(/name="kindle-converter"/g)).toHaveLength(3);
    expect(html).toMatch(/name="kindle-converter" checked=""[^>]*\/><strong>Built-in converter \(beta\)<\/strong>/);
  });

  it("says books still convert when Previewer is missing", () => {
    const html = render(missing);
    expect(html).toContain("Kindle Previewer wasn't found");
    expect(html).toContain("Books are converted by the built-in converter (beta). Kindle Previewer is only needed for comics and other fixed-layout books.");
    const ready = render(found);
    expect(ready).toContain("Kindle Previewer is ready");
    expect(ready).not.toContain("Books are converted by the built-in converter");
  });
});
