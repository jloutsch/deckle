// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { createDailyRuns, resultFor } from "./dailyRun";
import type { RunResult } from "./types";

const done: RunResult = { ok: true, report: { title: "The Morning Deckle" }, log: "" } as RunResult;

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
    expect(runs.get().running).toBe("send");
    runs.finish(done);
    // The tab opens again and finds the result.
    expect(runs.get().running).toBeNull();
    expect(runs.get().result).toEqual({ r: done, send: true, paper: "main" });
    expect(runs.start("preview", "main")).toBe(true);
  });

  it("tells its subscribers, and starting again clears the last result", () => {
    const runs = createDailyRuns();
    let told = 0;
    runs.subscribe(() => told++);
    runs.start("preview", "main");
    runs.finish(done);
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
    runs.finish(done);
    expect(resultFor(runs.get(), "weekend")?.r).toBe(done);
    expect(resultFor(runs.get(), "main")).toBeNull();
  });

  it("shows a result it didn't start as a preview, on any paper", () => {
    const runs = createDailyRuns();
    runs.finish(done);
    expect(resultFor(runs.get(), "main")).toEqual({ r: done, send: false, paper: null });
  });
});
