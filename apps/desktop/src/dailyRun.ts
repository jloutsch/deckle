// SPDX-License-Identifier: GPL-3.0-or-later
// The Daily's Preview and Send now run, kept above the Daily tab (#25): the tab unmounts when
// another is chosen, and a run it started, with its result, must still be there when it comes
// back. App listens for `daily-finished` once; the tab reads this store.
import type { RunResult } from "./types";

export type RunKind = "preview" | "send";

/** The run in progress, or the last one's result. `paper` is the slug it was for. */
export interface DailyRun {
  running: RunKind | null;
  paper: string | null;
  result: { r: RunResult; send: boolean; paper: string | null } | null;
}

export const IDLE: DailyRun = { running: null, paper: null, result: null };

export interface DailyRuns {
  get: () => DailyRun;
  subscribe: (f: () => void) => () => void;
  /** Marks a run started and clears the last result; false when one is running already. */
  start: (kind: RunKind, paper: string) => boolean;
  /** `daily-finished`: the result, as a send or a preview by what was started. A result with no
   * run started here (another window's, say) is shown as a preview on every paper. */
  finish: (r: RunResult) => void;
  /** The run never started (the backend refused it). */
  fail: () => void;
}

export function createDailyRuns(): DailyRuns {
  let state = IDLE;
  const subs = new Set<() => void>();
  const set = (s: DailyRun) => {
    state = s;
    for (const f of subs) f();
  };
  return {
    get: () => state,
    subscribe: (f) => {
      subs.add(f);
      return () => {
        subs.delete(f);
      };
    },
    start: (kind, paper) => {
      if (state.running) return false;
      set({ running: kind, paper, result: null });
      return true;
    },
    finish: (r) => set({ running: null, paper: null, result: { r, send: state.running === "send", paper: state.paper } }),
    fail: () => set({ ...state, running: null, paper: null }),
  };
}

/** Whether `run`'s result belongs on paper `paper`'s tab. */
export const resultFor = (run: DailyRun, paper: string) => (run.result && (run.result.paper === null || run.result.paper === paper) ? run.result : null);

export const dailyRuns = createDailyRuns();
