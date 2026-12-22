// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { pressPages } from "./pressPages";
import { api } from "./api";
import { DATE_LOCALE, useI18n } from "./i18n";
import { SCREEN_LABEL, type NextPaper, type PressIssue, type PressScreen } from "./types";
import "./pressRoom.css";

interface Props {
  paper: string | null;
  next: NextPaper;
  initialScreen: PressScreen;
  disabled: boolean;
  openPhotos: (id: string, index: number) => void;
  edit: () => void;
}

type ReadPage = (index: number, large: boolean) => Promise<string | null>;

function Sheet({ index, large = false, read }: { index: number; large?: boolean; read: ReadPage }) {
  const { t } = useI18n();
  const box = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState("");
  const [preview, setPreview] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    const load = () => {
      read(index, large).then(result => {
        if (!active) return;
        if (result) setUrl(result);
        else setError(t("proof.stale"));
      }).catch(() => { if (active) setError(t("proof.invalid")); });
    };
    if (large) {
      read(index, false).then(thumb => { if (thumb && active) setPreview(thumb); }, () => {});
      load();
      return () => { active = false; };
    }
    const observer = new IntersectionObserver(entries => {
      if (active && entries.some(e => e.isIntersecting)) {
        observer.disconnect();
        load();
      }
    }, { rootMargin: "350px" });
    observer.observe(box.current!);
    return () => { active = false; observer.disconnect(); };
  }, [index, large, read, t]);
  return <span className="press-sheet" ref={box} aria-busy={!url && !error}>
    {error ? <span role="alert">{error}</span> : url || preview ? <img src={url || preview} alt="" /> : <span>{t("proof.updating")}</span>}
  </span>;
}

function Reader({ issue, start, read, close }: {
  issue: PressIssue; start: number; read: ReadPage; close: () => void;
}) {
  const { t } = useI18n();
  const dialog = useRef<HTMLDialogElement>(null);
  const [index, setIndex] = useState(start);
  const [zoom, setZoom] = useState(false);
  const page = issue.pages[index];
  useEffect(() => {
    const node = dialog.current!;
    node.showModal();
    return () => node.close();
  }, []);
  const move = (delta: number) => setIndex(i => Math.min(issue.pages.length - 1, Math.max(0, i + delta)));
  return <dialog ref={dialog} className="press-reader" aria-label={t("pressRoom.preview")} onCancel={close}
    onKeyDown={e => {
      if (!zoom && ["ArrowLeft", "ArrowRight"].includes(e.key)) {
        e.preventDefault();
        move(e.key === "ArrowLeft" ? -1 : 1);
      }
    }}>
    <header>
      <strong aria-live="polite">{page.label} · {page.section ?? t("proof.front")}</strong>
      <button className="ghost" disabled={!index} onClick={() => move(-1)} aria-label={t("proof.prev")}>←</button>
      <span>{index + 1} / {issue.pages.length}</span>
      <button className="ghost" disabled={index === issue.pages.length - 1} onClick={() => move(1)} aria-label={t("proof.next")}>→</button>
      <button className="ghost" onClick={() => setZoom(!zoom)}>{t(zoom ? "pressRoom.fit" : "pressRoom.zoom")}</button>
      <button className="primary" onClick={close}>{t("pressRoom.close")}</button>
    </header>
    <div key={index} className={zoom ? "press-scroll enlarged" : "press-scroll"} tabIndex={0}>
      <Sheet index={index} large read={read} />
    </div>
  </dialog>;
}

export default function PressRoom({ paper, next, initialScreen, disabled, edit, openPhotos }: Props) {
  const { t, locale } = useI18n();
  const [screen, setScreen] = useState(initialScreen);
  const [proof, setProof] = useState<{ issue: PressIssue; read: ReadPage } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const issue = proof?.issue;
  const date = new Date(next.date + "T00:00:00Z").toLocaleDateString(DATE_LOCALE[locale], { dateStyle: "full", timeZone: "UTC" });
  async function review(size: PressScreen, snapshot: number | null) {
    setBusy(true);
    setError("");
    setProof(null);
    try {
      const result = await api.dailyPress(paper, next.date, snapshot, size);
      if (!result) setError(t("proof.stale"));
      else setProof({ issue: result, read: pressPages((index, large) => api.dailyPressPage(paper, next.date, result.snapshot, result.id, index, large)) });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return <section className="press-room">
    <header>
      <div><h1>{t("pressRoom.title")}</h1><span className="small muted">{next.paper} · {date}</span></div>
      <label>{t("pressRoom.format")}
        <select value={screen} disabled={busy || disabled} onChange={e => {
          const size = e.target.value as PressScreen;
          setScreen(size);
          if (issue) void review(size, issue.snapshot);
        }}>
          {Object.entries({ ...SCREEN_LABEL, "kindle-scribe": "Kindle Scribe" }).map(([value, name]) =>
            <option key={value} value={value}>{value === "a5" ? "A5" : name}</option>)}
        </select>
      </label>
      <button className="primary" disabled={busy || disabled} onClick={() => review(screen, null)}>
        {t(busy ? "proof.updating" : next.locked ? "pressRoom.locked" : issue ? "proof.refresh" : "pressRoom.review")}
      </button>
    </header>
    <p className="small muted">{t(next.locked ? "pressRoom.frozen" : "pressRoom.hint")}</p>
    {error && <p className="warn" role="alert">{error}</p>}
    {busy && <p role="status">{t("proof.updating")}</p>}
    {!issue && !error && !busy && <div className="press-start">
      <h2>{t("pressRoom.preview")}</h2>
      <p>{t("pressRoom.intro")}</p>
      {!next.locked && next.lead && <blockquote>{next.lead.title}</blockquote>}
    </div>}
    {issue && proof && <div className="press-board">
      <div>
        <h2>{t("pressRoom.pages", { count: issue.pages.length })}</h2>
        <div className="press-grid">
          {issue.pages.map((p, i) => <button key={i} onClick={() => setSelected(i)} aria-haspopup="dialog">
            <Sheet index={i} read={proof.read} />
            <span className="press-caption"><b>{p.label}</b>{p.section ?? t("proof.front")}</span>
          </button>)}
        </div>
      </div>
      <aside>
        <h2>{t("pressRoom.checks")} · {issue.checks.length}</h2>
        {!issue.checks.length && <p role="status">✓ {t("pressRoom.clear")}</p>}
        {issue.checks.map((c, i) => <div key={i}><button className="press-check" onClick={() => setSelected(c.page)} aria-haspopup="dialog">
          <b>{issue.pages[c.page].label} · {t(`pressRoom.${c.kind}`)}</b>{c.detail && <span>{c.detail}</span>}
        </button>
          {c.piece && !next.locked && <button className="link" onClick={() => openPhotos(c.piece!, c.photo ?? 0)}>{t("photo.title")} →</button>}
        </div>)}
        {!!issue.notes.length && <details><summary>{t("pressRoom.notes")} · {issue.notes.length}</summary>
          {issue.notes.map((note, i) => <p key={i}>{note}</p>)}
        </details>}
        <button className="link" onClick={edit}>{t("edition.next")} →</button>
      </aside>
      {selected !== null && <Reader issue={issue} start={selected} read={proof.read} close={() => setSelected(null)} />}
    </div>}
  </section>;
}
