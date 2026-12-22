// SPDX-License-Identifier: GPL-3.0-or-later
import { useLayoutEffect, useRef, useState } from "react";
import { api } from "./api";
import { useI18n } from "./i18n";
import { proofPage } from "./proofPage";
import { arrange, customize, move } from "./layout";
import { family } from "./design";
import type { PaperDesign, IssueEdits, EditionStory, NewspaperProof, NextPaper } from "./types";

interface Props {
  paper: string | null;
  next: NextPaper;
  face: string;
  disabled: boolean;
  studio?: PaperDesign;
  onProof: (proof: NewspaperProof | null) => void;
  onEdit: (edits: IssueEdits) => void;
  onSelect: (item: EditionStory) => void;
}

const front = { section: null as string | null, anchor: "" };
const readers = ["Paperwhite", "Scribe", "iPad"] as const;

export default function LivePreview({ paper, next, face, onSelect, onProof, onEdit, disabled, studio }: Props) {
  const { t } = useI18n();
  const [editing, setEditing] = useState(false);
  const change = useRef(onEdit);
  change.current = onEdit;
  const [reader, setReader] = useState<typeof readers[number]>("Paperwhite");
  const [proof, setProof] = useState<NewspaperProof | null>(null);
  const [position, go] = useState(front);
  const [refresh, setRefresh] = useState(0);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [pages, setPages] = useState({ index: 0, count: 1 });
  const host = useRef<HTMLDivElement>(null);
  const turn = useRef<(index: number) => void>(() => {});
  const select = useRef(onSelect);
  select.current = onSelect;
  const edits = JSON.stringify(next.edits);
  const design = JSON.stringify(studio);
  const previousEdits = useRef(edits);
  const loaded = useRef<{ refresh: number; request: Promise<NewspaperProof | null> } | null>(null);

  // One initial gather, even when edits land while sources are still loading.
  useLayoutEffect(() => {
    if (previousEdits.current !== edits) {
      previousEdits.current = edits;
      go(front);
      if (position.section !== null) return;
    }
    let active = true;
    setBusy(true);
    setError("");
    async function show() {
      const initial = loaded.current?.refresh !== refresh;
      if (initial) loaded.current = { refresh, request: api.dailyProof(paper, next.date, null, null, studio) };
      const base = await loaded.current!.request;
      if (!active) return;
      const result = base && !initial ? await api.dailyProof(paper, next.date, base.snapshot, position.section, studio) : base;
      if (!active) return;
      if (!result) setError(t("proof.stale"));
      setProof(result);
    }
    const timer = window.setTimeout(() => {
      show().catch((e) => { if (active) setError(String(e)); })
        .finally(() => { if (active) setBusy(false); });
    }, 0);
    return () => { active = false; clearTimeout(timer); };
  }, [edits, design, paper, next.date, position.section, refresh]);

  useLayoutEffect(() => {
    onProof(busy || error ? null : proof);
  }, [busy, error, proof, onProof]);

  const sections = [{ key: null, title: t("proof.front"), file: "front.xhtml" }, ...(proof?.chapters ?? [])];
  const missing = proof && [next.lead, ...next.tiles, ...next.inside].some((tile) => {
    const item = tile?.story;
    return item && !Object.values(proof.stories).some((s) => s.section === item.section && s.id === item.id);
  });
  const current = sections.findIndex((item) => item.file === proof?.file);
  const chapter = (index: number, anchor = "") => {
    if (sections[index]) go({ section: sections[index].key, anchor });
  };

  useLayoutEffect(() => {
    if (!proof || !host.current || error) return;
    const root = host.current.shadowRoot ?? host.current.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    // The EPUB body becomes an article inside a shadow root. Its title font is
    // already loaded by the app, and the outer sheet supplies the page margins.
    style.textContent = proof.css.replace(/@font-face\s*\{[^}]*\}/g, "").replace(/\bbody\b/g, "article") + `
      :host { display:block; color:#1a1b18; font: 1em/1.35 Georgia, serif; }
      article { height:100%; margin:0; column-width:var(--sheet); column-gap:24px; column-fill:auto; overflow-wrap:anywhere; }
      .paper { font-family:${proof.face ? family(proof.face) : face}; font-weight:normal; line-height:1.12; }
      a, [data-story] { color:inherit; cursor:pointer; }
      a:hover, [data-story]:hover, :focus-visible { background:#d8ecdf; color:#154c3c; }
      img { max-width:100%; max-height:var(--height); object-fit:contain; }
      table { max-width:100%; table-layout:fixed; }
      tr, figure, .masthead { break-inside:avoid; }
      h1, h2, h3 { break-after:avoid; }
      input { box-sizing:border-box; width:100%; font:inherit; color:#154c3c; background:#fffef9; border:1px solid currentColor; }
      [draggable=true] { text-decoration: underline dotted; text-underline-offset: .16em; }
      [data-over] { outline:2px solid #154c3c; }
      p { orphans:2; widows:2; }
    `;
    let article: HTMLElement;
    try { article = proofPage(proof); }
    catch { setError(t("proof.invalid")); return; }
    root.replaceChildren(style, article);
    const frame = host.current;
    let index = 0;
    let count = 1;
    const display = (n: number) => {
      index = Math.max(0, Math.min(count - 1, n));
      frame.scrollLeft = index * (frame.clientWidth + 24);
      setPages({ index, count });
    };
    let followAnchor = true;
    turn.current = (n) => { followAnchor = false; display(n); };
    const measure = () => {
      if (!frame.clientWidth) return;
      article.style.setProperty("--sheet", frame.clientWidth + "px");
      article.style.setProperty("--height", frame.clientHeight * 0.78 + "px");
      count = Math.max(1, Math.round((frame.scrollWidth + 24) / (frame.clientWidth + 24)));
      const target = root.getElementById(position.anchor);
      if (followAnchor && target) {
        const x = target.getClientRects()[0]?.left ?? 0;
        index = Math.floor((x - frame.getBoundingClientRect().left + frame.scrollLeft + 1) / (frame.clientWidth + 24));
      } else if (followAnchor && position.anchor === "last") index = count - 1;
      display(index);
    };
    const open = (target: HTMLElement) => {
      const link = target.closest<HTMLElement>("[data-target]");
      const href = link?.dataset.target;
      const [file, anchor = ""] = href?.split("#") ?? [];
      const key = href ? (file || proof.file) + "#" + anchor : target.closest<HTMLElement>("[data-story]")?.dataset.story;
      const item = key && proof.stories[key];
      if (item) select.current(item);
      if (href) {
        const section = sections.find((s) => s.file === (file || proof.file));
        if (section) go({ section: section.key, anchor });
      }
    };
    if (editing && !next.locked && proof.file === "front.xhtml") {
      let dragged = -1;
      for (const link of article.querySelectorAll<HTMLAnchorElement>("a[data-target]")) {
        const key = link.dataset.target!;
        const index = proof.front.indexOf(key);
        if (index < 0 || link.closest(".jump")) continue;
        const story = proof.stories[key];
        link.draggable = true;
        link.ondragstart = e => {
          dragged = index;
          e.dataTransfer?.setData("text/plain", link.textContent ?? "");
        };
        link.ondragend = () => { dragged = -1; };
        link.ondragover = e => {
          if (dragged < 0) return;
          e.preventDefault();
          link.dataset.over = "";
        };
        link.ondragleave = () => { delete link.dataset.over; };
        link.ondrop = e => {
          delete link.dataset.over;
          if (dragged < 0 || dragged === index) return;
          e.preventDefault();
          change.current(arrange(next.edits, proof, move(proof.front, dragged, index)));
        };
        link.onclick = e => {
          e.preventDefault();
          e.stopPropagation();
          select.current(story);
          const input = document.createElement("input");
          input.setAttribute("aria-label", t("layout.headline"));
          input.maxLength = 240;
          input.value = link.textContent ?? "";
          link.replaceWith(input);
          input.onkeydown = event => {
            event.stopPropagation();
            if (event.key === "Escape") input.value = link.textContent ?? "";
            if (event.key === "Enter" || event.key === "Escape") input.blur();
          };
          input.onblur = () => {
            input.replaceWith(link);
            const headline = input.value.trim();
            if (headline && headline !== link.textContent) change.current(customize(next.edits, story, { headline }));
          };
          input.focus();
          input.select();
        };
      }
    }
    article.onclick = (e) => { if (e.target instanceof HTMLInputElement) return; e.preventDefault(); if (e.target instanceof HTMLElement) open(e.target); };
    article.addEventListener("focusin", (event) => {
      if (event.target instanceof HTMLElement) {
        const x = event.target.getBoundingClientRect().left - frame.getBoundingClientRect().left + frame.scrollLeft;
        display(Math.floor((x + 1) / (frame.clientWidth + 24)));
      }
    });
    article.onkeydown = (e) => {
      if ((e.key === "Enter" || e.key === " ") && e.target instanceof HTMLElement && e.target.matches("[role=button]")) {
        e.preventDefault();
        open(e.target);
      }
    };
    const observer = new ResizeObserver(measure);
    observer.observe(frame);
    for (const img of article.querySelectorAll("img")) img.onload = measure;
    measure();
    return () => {
      observer.disconnect();
      for (const img of article.querySelectorAll("img")) img.onload = null;
      root.replaceChildren();
    };
  }, [proof, reader, face, position, error, editing, next.locked]);

  function step(delta: number) {
    const n = pages.index + delta;
    if (n < 0 || n >= pages.count) chapter(current + delta, delta < 0 ? "last" : "");
    else turn.current(n);
  }

  return (
    <div className="proof" data-reader={reader} aria-busy={busy}>
      <div className="proof-tools">
        <select aria-label={t("proof.section")} disabled={!proof || busy || !!error} value={current} onChange={(e) => chapter(Number(e.target.value))}>
          {sections.map((s, i) => <option value={i} key={s.file}>{s.title}</option>)}
        </select>
        <select aria-label={t("proof.reader")} value={reader} onChange={(e) => setReader(e.target.value as typeof reader)}>
          {readers.map((r) => <option key={r}>{r}</option>)}
        </select>
        {!studio && !next.locked && <button className="link" disabled={busy || disabled} aria-pressed={editing} onClick={() => { go(front); setEditing(!editing); }}>{t(editing ? "layout.read" : "layout.edit")}</button>}
        {!next.locked && <button className="link" disabled={busy || disabled} onClick={() => { go(front); setRefresh(refresh + 1); }}>{t("proof.refresh")}</button>}
      </div>
      {editing && !next.locked && <p className="small">{t("layout.hint")}</p>}
      {error ? <p className="warn" role="alert">{error}</p> : (
        <div className="proof-mat">
          <div className="proof-sheet">
            {busy && !proof && <div className="proof-loading" role="status">{t("proof.loading")}</div>}
            <div className="proof-frame" ref={host} inert={busy || disabled} onKeyDown={(event) => {
              if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
                event.preventDefault();
                step(event.key === "ArrowLeft" ? -1 : 1);
              }
            }} />
          </div>
          <div className="proof-nav">
            <button className="ghost" aria-label={t("proof.prev")} disabled={busy || (current <= 0 && !pages.index)} onClick={() => step(-1)}>←</button>
            <span aria-live="polite">{busy ? t("proof.updating") : `${sections[current]?.title} · ${pages.index + 1} / ${pages.count}`}</span>
            <button className="ghost" aria-label={t("proof.next")} disabled={busy || (current === sections.length - 1 && pages.index === pages.count - 1)} onClick={() => step(1)}>→</button>
          </div>
        </div>
      )}
      {!busy && !error && !next.locked && missing && <p className="small" role="status">{t("proof.partial")}</p>}
      {!next.locked && <p className="small muted">{t("proof.note")}</p>}
    </div>
  );
}
