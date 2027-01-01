// SPDX-License-Identifier: GPL-3.0-or-later
import type { BookState, PlanRow, Settings } from "./types";

/** One small status label on a book row. */
export type Chip = { text: string; tone: "plain" | "ok" | "warn" | "fail"; title?: string };

/** What sending will do, in plain words: the cover rule's plan plus the features that are on. */
export function beforeChip(book: Pick<BookState, "mode" | "reason">, plan: PlanRow | undefined, settings: Pick<Settings, "xray" | "word_wise">): Chip {
  if (book.mode === "error") return { text: "Can't convert", tone: "fail", title: book.reason };
  if (book.mode === "ready") return { text: "Sent as is", tone: "plain", title: book.reason };
  const title = plan?.reason ?? book.reason;
  if (!plan || plan.cde === "pdoc") return { text: "Keeps cover", tone: "plain", title };
  const features = [settings.xray && "X-Ray", settings.word_wise && "Word Wise"].filter(Boolean).join(" + ") || "Kindle book";
  return { text: plan.write_thumbnail ? `${features} + cover` : features, tone: "plain", title };
}

/** A finished book's line: where it went, the features built, and any warnings. */
export function doneChips(book: BookState): Chip[] {
  const verb = book.exported ? "Exported" : "Sent";
  const first = book.mode === "ready" ? `${verb} as is` : book.pages ? `${verb} · ${book.pages} pages` : verb;
  const chips: Chip[] = [{ text: first, tone: "ok" }];
  if (book.xray) chips.push({ text: "X-Ray", tone: "plain" });
  if (book.wordWise) chips.push({ text: "Word Wise", tone: "plain" });
  const n = book.runWarnings.length;
  if (n > 0) chips.push({ text: `${n} warning${n > 1 ? "s" : ""}`, tone: "warn" });
  return chips;
}

const RANK: Record<Chip["tone"], number> = { plain: 0, ok: 1, warn: 2, fail: 3 };

/** A row's status as one sentence (Books tab redesign §3): the chips' words, in the tone of the worst. */
export function statusLine(chips: Chip[]): Chip | null {
  if (chips.length === 0) return null;
  const tone = chips.reduce<Chip["tone"]>((worst, c) => (RANK[c.tone] > RANK[worst] ? c.tone : worst), "plain");
  const title = chips.map((c) => c.title).filter(Boolean).join("\n");
  return { text: chips.map((c) => c.text).join(" · "), tone, ...(title ? { title } : {}) };
}

/** One line for the notice bar when a run ends out of sight (Settings open): what went where. */
/** How a run went. `ran`: the ids of the books that run took; the others' statuses are older. */
export function runSummary(all: BookState[], ran?: Set<string>): string | null {
  const books = ran ? all.filter((b) => ran.has(b.id)) : all;
  const done = books.filter((b) => b.status === "done");
  const failed = books.filter((b) => b.status === "failed").length;
  if (done.length === 0 && failed === 0) return null;
  const exported = done.filter((b) => b.exported).length;
  const parts = [exported > 0 && `${exported} exported`, done.length - exported > 0 && `${done.length - exported} sent`, failed > 0 && `${failed} failed`];
  return `Done: ${parts.filter(Boolean).join(", ")}`;
}

/** What a run to a target takes. `as(book)` is what the book would be sent as now (the target
 * and its send options), `null` for an export to a folder, which takes every book. A book done
 * and sent as that already is left out, so a send after a partial failure no longer sends the
 * finished books again (#27); one sent elsewhere, or changed since, goes. Once every book was
 * sent as it is, they all go again. */
export function toSend<T extends Pick<BookState, "mode" | "status" | "sentAs">>(books: T[], as: (book: T) => string | null): T[] {
  const sendable = books.filter((b) => b.mode !== "error");
  const pending = sendable.filter((b) => {
    const now = as(b);
    return now === null || b.status !== "done" || b.sentAs !== now;
  });
  return pending.length ? pending : sendable;
}

/** Whether a row's "…" menu opens: during a run, once its book has finished, for its report
 * (#108). What changes a book stays off in the menu until the run ends. */
export function menuOpens(book: Pick<BookState, "status">, busy: boolean): boolean {
  return !busy || book.status === "done" || book.status === "failed";
}
