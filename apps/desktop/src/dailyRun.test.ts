// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { createDailyRuns, resultFor } from "./dailyRun";
import type { DailyFinished } from "./types";

const finished = (send: boolean, paper = "main"): DailyFinished => ({ ok: true, report: { title: "The Morning Deckle" }, log: "", send, paper });

describe("the Daily's run (#25)", () => {
  it("refuses a second run while one is going", () => {
    const runs = createDailyRuns();
    expect(runs.start("send", "main")).toBe(true);
    expect(runs.start("preview", "main")).toBe(false);
    expect(runs.start("send", "weekend")).toBe(false);
    expect(runs.get().running).toBe("send");
  });

  it("keeps a send's result with no tab listening, and still as a send", () => {
    const runs = createDailyRuns();
    const unsubscribe = runs.subscribe(() => {});
    runs.start("send", "main");
    // The tab closes mid-run: its subscription goes, the run does not.
    unsubscribe();
    runs.left();
    expect(runs.get().running).toBe("send");
    const r = finished(true);
    runs.finish(r);
    // The tab opens again and finds the result.
    expect(runs.get().running).toBeNull();
    expect(runs.get().result).toEqual({ r, send: true, paper: "main" });
    expect(runs.start("preview", "main")).toBe(true);
  });

  it("clears a result once the tab it showed on is left", () => {
    const runs = createDailyRuns();
    runs.start("preview", "main");
    runs.finish(finished(false));
    runs.left();
    expect(runs.get().result).toBeNull();
  });

  it("tells its subscribers, and starting again clears the last result", () => {
    const runs = createDailyRuns();
    let told = 0;
    runs.subscribe(() => told++);
    runs.start("preview", "main");
    runs.finish(finished(false));
    expect(told).toBe(2);
    runs.start("preview", "main");
    expect(runs.get().result).toBeNull();
  });

  it("frees the run when the backend refuses it", () => {
    const runs = createDailyRuns();
    runs.start("send", "main");
    runs.fail();
    expect(runs.get().running).toBeNull();
    expect(runs.start("send", "main")).toBe(true);
  });

  it("shows a result on the paper it was for", () => {
    const runs = createDailyRuns();
    runs.start("preview", "weekend");
    const r = finished(false, "weekend");
    runs.finish(r);
    expect(resultFor(runs.get(), "weekend")?.r).toBe(r);
    expect(resultFor(runs.get(), "main")).toBeNull();
  });

  it("shows a run another window started as what the backend says it was", () => {
    const runs = createDailyRuns();
    const r = finished(true, "weekend");
    runs.finish(r);
    expect(resultFor(runs.get(), "weekend")).toEqual({ r, send: true, paper: "weekend" });
    expect(resultFor(runs.get(), "main")).toBeNull();
  });
});
