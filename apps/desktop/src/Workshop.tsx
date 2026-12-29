// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useRef } from "react";
import type { BookState } from "./types";
import { api } from "./api";
import { platform } from "./platform";
import { move } from "./bindList";
import "./workshop.css";

const labels = {
  rabbit: "The Rabbit Hole",
  surgeon: "The Book Surgeon",
  omnibus: "The Omnibus Builder",
};
export type Tool = keyof typeof labels;
export type Design =
  | { tool: "rabbit"; topic: string; depth: number; minutes: number }
  | { tool: "surgeon" }
  | { tool: "omnibus"; title: string; sans: boolean };
export type Proof = {
  id: string;
  title: string;
  words: number;
  samples: [string, string][];
  score: [number, number] | null;
  chapters: [string, string][];
  notes: string[];
  changes: [string, string][];
};
const hints = {
  rabbit:
    "Follow the links from one Wikipedia article into a book of your own.",
  surgeon: "Reflow text, mend broken lines and rebuild chapter navigation.",
  omnibus:
    "Bring a series together with a shared typeface, title leaves and a character index.",
};
const name = (path: string) => path.split(/[\\/]/).pop() || path;
export default function Workshop({
  books,
  initial,
  close,
  add,
}: {
  books: BookState[];
  initial: {tool:Tool; paths?:string[]};
  close: () => void;
  add: (paths: string[]) => Promise<void>;
}) {
  const modal = useRef<HTMLDialogElement>(null);
  const [tool, choose] = useState<Tool>(initial.tool);
  const [topic, subject] = useState("");
  const [depth, levels] = useState(2);
  const [minutes, time] = useState(15);
  const [title, rename] = useState("");
  const [sans, typeface] = useState(false);
  const [paths, select] = useState(
    initial.paths ?? books.filter((b) => /\.(pdf|epub)$/i.test(b.path)).map((b) => b.path),
  );
  const [file, pick] = useState(paths[0] || "");
  const [proof, show] = useState<Proof | null>(null);
  const [busy, lock] = useState(false);
  const [error, warn] = useState("");
  const [saved, finish] = useState("");
  const [page, turn] = useState(0);
  const series = paths.filter((p) => /\.epub$/i.test(p));
  const can =
    tool === "rabbit"
      ? !!topic.trim()
      : tool === "surgeon"
        ? !!file
        : series.length >= 2 && !!title.trim();
  useEffect(() => {
    const dialog = modal.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  function reset() {
    show(null);
    warn("");
    finish("");
    turn(0);
  }
  async function open() {
    const dialog = modal.current!;
    dialog.close();
    try {
      const list = await platform.pickFiles({
        title: labels[tool],
        multiple: tool === "omnibus",
        extensions: tool === "omnibus" ? ["epub"] : ["epub", "pdf"],
      });
      if (list?.length) {
        select([...new Set([...paths, ...list])]);
        if (tool === "surgeon") pick(list[0]);
      }
    } catch (e) {
      warn(String(e));
    } finally {
      if (dialog.isConnected) dialog.showModal();
    }
  }
  async function build() {
    reset();
    lock(true);
    try {
      const design: Design =
        tool === "rabbit"
          ? { tool, topic, minutes, depth }
          : tool === "omnibus"
            ? { tool, title: title.trim(), sans }
            : { tool };
      show(
        await api.workshopPreview(
          design,
          tool === "rabbit" ? [] : tool === "surgeon" ? [file] : series,
        ),
      );
    } catch (e) {
      warn(String(e));
    } finally {
      lock(false);
    }
  }
  async function save() {
    if (!proof) return;
    lock(true);
    warn("");
    try {
      const suffix = platform.kind === "web" ? "-" + Date.now() : "";
      const to = await platform.saveFile({
        defaultName:
          proof.title.replace(/[\\/:*?"<>|]/g, "-").slice(0, 110) +
          suffix +
          ".epub",
        filterName: "EPUB",
        extensions: ["epub"],
      });
      if (to) {
        await api.workshopSave(proof.id, to);
        finish(to);
        await platform.afterSave(to);
      }
    } catch (e) {
      warn(String(e));
    } finally {
      lock(false);
    }
  }
  const changes = proof?.changes || [];
  return (
    <dialog
      className="workshop"
      ref={modal}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
      aria-label="Book tools"
    >
      <header>
        <strong>Book tools</strong>
        <button className="ghost" disabled={busy} onClick={close}>
          Close
        </button>
      </header>
      <nav>
        {(Object.keys(labels) as Tool[]).map((k) => (
          <button
            key={k}
            className="ghost"
            aria-pressed={tool === k}
            disabled={busy}
            onClick={() => {
              if (tool !== k) {
                choose(k);
                reset();
              }
            }}
          >
            {labels[k]}
          </button>
        ))}
      </nav>
      <div className="ws-body">
        <section>
          <h2>{labels[tool]}</h2>
          <p>{hints[tool]}</p>
          <fieldset disabled={busy || !!proof}>
            {tool === "rabbit" ? (
              <>
                <label>
                  Starting topic
                  <input
                    value={topic}
                    placeholder="Titanic"
                    onChange={(e) => subject(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && can) build();
                    }}
                  />
                </label>
                <div className="ws-pair">
                  <label>
                    Depth
                    <select
                      value={depth}
                      onChange={(e) => levels(+e.target.value)}
                    >
                      {[1, 2, 3].map((i) => (
                        <option value={i} key={i}>
                          {i} {i === 1 ? "level" : "levels"}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Reading budget
                    <select
                      value={minutes}
                      onChange={(e) => time(+e.target.value)}
                    >
                      {[5, 15, 30, 60].map((i) => (
                        <option value={i} key={i}>
                          {i} min
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                <small>
                  Building sends the topic and linked titles to English
                  Wikipedia and checks Wikimedia Commons for public-domain
                  photos. Up to nine articles.
                </small>
              </>
            ) : (
              <>
                {tool === "surgeon" ? (
                  <>
                    <label>
                      Source book
                      <select
                        value={file}
                        onChange={(e) => pick(e.target.value)}
                      >
                        {!file && <option value="">Select a book</option>}
                        {paths.map((p) => (
                          <option key={p} value={p}>
                            {name(p)}
                          </option>
                        ))}
                      </select>
                    </label>
                    <button className="ghost" onClick={open}>
                      Choose EPUB or PDF…
                    </button>
                    <small>
                      Creates a text-only copy. Original layout, artwork and
                      note links are omitted. Scans need OCR first.
                    </small>
                  </>
                ) : (
                  <>
                    <label>
                      Collection title
                      <input
                        placeholder="The complete adventures"
                        value={title}
                        onChange={(e) => rename(e.target.value)}
                      />
                    </label>
                    <label>
                      Typography
                      <select
                        value={sans ? "sans" : "serif"}
                        onChange={(e) => typeface(e.target.value === "sans")}
                      >
                        <option value="serif">Classic serif</option>
                        <option value="sans">Modern sans serif</option>
                      </select>
                    </label>
                    <button className="ghost" onClick={open}>
                      Add EPUBs…
                    </button>
                    <small>
                      Choose 2–20 volumes. Each sequel opens with a passage from
                      the preceding volume.
                    </small>
                  </>
                )}
              </>
            )}
          </fieldset>
          {!proof ? (
            <button className="primary" disabled={busy || !can} onClick={build}>
              {busy
                ? "Building…"
                : tool === "surgeon"
                  ? "Review repairs"
                  : "Build preview"}
            </button>
          ) : (
            <div className="ws-actions">
              <button className="ghost" disabled={busy} onClick={reset}>
                Edit
              </button>
              {saved ? (
                <button
                  className="primary"
                  disabled={busy}
                  onClick={async () => {
                    lock(true);
                    try {
                      await add([saved]);
                      close();
                    } catch (e) {
                      warn(String(e));
                    } finally {
                      lock(false);
                    }
                  }}
                >
                  Add to Books
                </button>
              ) : (
                <button className="primary" disabled={busy} onClick={save}>
                  Save EPUB
                </button>
              )}
            </div>
          )}
          {saved && <p role="status">Saved {name(saved)}</p>}
          {error && <p role="alert">{error}</p>}
        </section>
        <article aria-live="polite">
          {proof ? (
            <>
              <small>
                {proof.words.toLocaleString()} words · About{" "}
                {Math.ceil(proof.words / 220)} min
              </small>
              <h2>{proof.title}</h2>
              {proof.score ? (
                <>
                  <div className="ws-score">
                    Quality estimate{" "}
                    <b>
                      {proof.score[0]} → {proof.score[1]}
                    </b>{" "}
                    / 100
                  </div>
                  <small>
                    Based on detected breaks, running lines, missing contents
                    and OCR flags.
                  </small>
                  {changes.length > 0 && (
                    <>
                      <div className="ws-pair">
                        {["Before", "After"].map((label, i) => (
                          <div key={label}>
                            <small>{label}</small>
                            <p>{changes[page][i]}</p>
                          </div>
                        ))}
                      </div>
                      <div className="ws-actions">
                        <button
                          className="ghost"
                          disabled={!page}
                          onClick={() => turn(page - 1)}
                        >
                          Previous
                        </button>
                        Sample {page + 1} of {changes.length}
                        <button
                          className="ghost"
                          disabled={page + 1 === changes.length}
                          onClick={() => turn(page + 1)}
                        >
                          Next
                        </button>
                      </div>
                    </>
                  )}
                </>
              ) : (
                <ol>
                  {proof.chapters.map(([chapter, detail], i) => (
                    <li key={i}>
                      <div className="ws-volume">
                        {proof.samples[i]?.[0] && (
                          <img alt="" src={proof.samples[i][0]} />
                        )}
                        <div>
                          {chapter}
                          <small>{detail}</small>
                          {proof.samples[i]?.[1] && (
                            <details open={tool === "rabbit" && i === 0}>
                              <summary>
                                {tool === "rabbit"
                                  ? "Read opening"
                                  : "Where we left off"}
                              </summary>
                              <p>{proof.samples[i][1]}</p>
                            </details>
                          )}
                        </div>
                      </div>
                    </li>
                  ))}
                </ol>
              )}
              {proof.notes.map((s, i) => (
                <p key={i}>{s}</p>
              ))}
            </>
          ) : busy ? (
            <p>Preparing your reading copy…</p>
          ) : tool === "omnibus" ? (
            <>
              <small>Reading order</small>
              <h2>{title || "Collected works"}</h2>
              {!series.length && <p>Add EPUBs to arrange the volumes.</p>}
              {series.map((s, i) => (
                <div className="ws-order" key={s}>
                  <span>
                    {i + 1}. {name(s)}
                  </span>
                  {[-1, 1].map((n) => (
                    <button
                      className="ghost"
                      key={n}
                      aria-label={"Move " + name(s) + (n < 0 ? " up" : " down")}
                      disabled={!series[i + n]}
                      onClick={() =>
                        select([
                          ...move(series, i, n),
                          ...paths.filter((p) => !series.includes(p)),
                        ])
                      }
                    >
                      {n === 1 ? "↓" : "↑"}
                    </button>
                  ))}
                  <button
                    className="ghost"
                    aria-label={"Remove " + name(s)}
                    onClick={() => {
                      select(paths.filter((p) => p !== s));
                      if (file === s) pick("");
                    }}
                  >
                    ×
                  </button>
                </div>
              ))}
            </>
          ) : (
            <div className="ws-empty">
              <svg
                viewBox="0 0 200 112"
                aria-hidden="true"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
              >
                {tool === "rabbit" ? (
                  <>
                    {[16, 28, 41, 54].map((r) => (
                      <circle key={r} cx="100" cy="56" r={r} />
                    ))}
                    <path d="M12 77L91 52L165 19M91 52L150 93" />
                    {[
                      [12, 77],
                      [91, 52],
                      [165, 19],
                      [150, 93],
                    ].map(([x, y]) => (
                      <circle key={x} cx={x} cy={y} r="5" fill="currentColor" />
                    ))}
                  </>
                ) : (
                  <>
                    <path d="M35 16Q70 11 100 26Q135 11 165 16V96Q135 91 100 106Q70 91 35 96ZM100 26V106" />
                    {[32, 44, 56, 68, 80].map((y) => (
                      <path
                        key={y}
                        d={"M48 " + y + "l39 6M113 " + (y + 6) + "l39 -6"}
                      />
                    ))}
                  </>
                )}
              </svg>
              <h2>
                {tool === "rabbit"
                  ? topic || "One question, many paths"
                  : "Before & after"}
              </h2>
              <p>
                {tool === "rabbit"
                  ? "Your reading map, chapters and sources will appear here."
                  : "Compare suggested edits before saving a new edition."}
              </p>
            </div>
          )}
        </article>
      </div>
    </dialog>
  );
}
