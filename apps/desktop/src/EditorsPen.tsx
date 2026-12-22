// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { platform } from "./platform";
import { DATE_LOCALE, useI18n } from "./i18n";
import { NEW_ID, formatSelection } from "./pen";
import { importPhoto } from "./photos";
import { PhotoDesk, Illustrated } from "./PhotoDesk";
import { isSunday, styleFor } from "./design";
import type { DailyConfig, PaperDesign, NextPaper, PenBook, Piece } from "./types";
import "./editorsPen.css";

export interface PenProps {
  paper: string | null;
  config: DailyConfig;
  photoPiece?: { id: string; index: number };
  next: NextPaper;
  disabled: boolean;
  onSaved: () => void;
}

function Manuscript({ piece, design, mono, hidden }: { piece: Piece; design: PaperDesign; mono: boolean; hidden: boolean }) {
  const { t } = useI18n();
  const [html, setHtml] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      api.dailyPenPreview(piece.body).then(value => {
        if (active) { setHtml(value); setError(""); }
      }, e => { if (active) setError(String(e)); });
    }, 150);
    return () => { active = false; clearTimeout(timer); };
  }, [piece.body]);
  return <article className="pen-page">
    <small>{piece.letter ? t("pen.letter") : t("pen.article")}</small>
    <h2>{piece.title || t("pen.headline")}</h2>
    {piece.byline && <em>{piece.byline}</em>}
    {error ? <p role="alert">{error}</p> :
      /* The same text-only Markdown renderer used in print escapes raw tags and removes links and media. */
      <Illustrated html={html} photos={hidden ? [] : piece.photos ?? []} design={design} mono={mono} />}
  </article>;
}

export function Writer({ magazine, initial, next, disabled, save, close, config, openPhotos }: {
  magazine?: { controls: React.ReactNode; dirty: boolean; invalid: boolean };
  config: DailyConfig; openPhotos?: number;
  initial: Piece; next: NextPaper; disabled: boolean;
  save: (piece: Piece, remove: boolean, copy: boolean) => Promise<void>; close: () => void;
}) {
  const { t } = useI18n();
  const dialog = useRef<HTMLDialogElement>(null);
  const text = useRef<HTMLTextAreaElement>(null);
  const [piece, setPiece] = useState(initial);
  const [date, setDate] = useState(initial.date ?? next.date);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState(false);
  const [error, setError] = useState("");
  const [desk, setDesk] = useState(openPhotos !== undefined);
  const [index, select] = useState(Math.min(openPhotos ?? 0, Math.max(0, (initial.photos?.length ?? 0) - 1)));
  const [gray, setGray] = useState<boolean>();
  const [photoError, setPhotoError] = useState("");
  const design = styleFor(config, isSunday(date));
  const hidden = design.pictures === "none" || !config.photos;
  const mono = gray ?? design.pictures === "mono";
  const photos = piece.photos ?? [];
  async function add(files: (File | string)[]) {
    if (busy || !files.length) return;
    setDesk(true);
    setPreview(false);
    setPhotoError("");
    if (photos.length + files.length > 3) { setPhotoError(t("photo.limit")); return; }
    setBusy(true);
    try {
      const added = [];
      for (const file of files) added.push(await importPhoto(file));
      setPiece({ ...piece, photos: [...photos, ...added] });
      select(photos.length);
    } catch {
      setPhotoError(t("photo.invalid"));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    const drop = (e: Event) => void add((e as CustomEvent<string[]>).detail);
    window.addEventListener("pen-drop", drop);
    return () => window.removeEventListener("pen-drop", drop);
  });
  const dirty = magazine?.dirty || piece !== initial || date !== (initial.date ?? next.date);
  const locked = next.locked && date === next.date;
  const words = piece.body.match(/\S+/g)?.length ?? 0;
  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    element.querySelector("input")?.focus();
    return () => element.close();
  }, []);
  useEffect(() => {
    if (!dirty) return;
    const guard = (e: BeforeUnloadEvent) => { e.preventDefault(); e.returnValue = true; };
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  }, [dirty]);

  async function dismiss() {
    if (!busy && (!dirty || await platform.confirm(t("pen.discard")))) close();
  }
  async function persist(target: string | null, remove = false, copy = false) {
    if (disabled || busy) return;
    setBusy(true);
    try {
      if (remove && !(await platform.confirm(t("pen.remove")))) return;
      if (!copy && !remove && initial.date && !target && !(await platform.confirm(t("pen.withdraw")))) return;
      await save(remove ? initial : { ...piece, date: target }, remove, copy);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function format(mark: string) {
    const el = text.current!;
    const result = formatSelection(piece.body, el.selectionStart, el.selectionEnd, mark);
    setPiece({ ...piece, body: result.body });
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(result.start, result.end);
    });
  }

  return <dialog onDragOver={e => e.preventDefault()} onDrop={e => {
    e.preventDefault();
    e.stopPropagation();
    void add(Array.from(e.dataTransfer.files));
  }} className="pen-dialog" aria-labelledby="pen-name" ref={dialog}
    onCancel={e => { e.preventDefault(); void dismiss(); }}>
    <header className="pen-row">
      <strong id="pen-name">{piece.letter ? t("pen.letter") : t("pen.article")}</strong>
      <span>{t("desk.words", { count: words })}</span>
      <button className="pen-toggle" onClick={() => setPreview(!preview)}>{preview ? t("pen.edit") : t("pen.preview")}</button>
      <button disabled={busy} onClick={dismiss}>{t("pressRoom.close")}</button>
    </header>
    <div className={preview ? "pen-columns showing" : "pen-columns"}>
      <fieldset disabled={busy} aria-busy={busy}>
        <div className="photo-tabs">
          <button aria-pressed={!desk} onClick={() => setDesk(false)}>{t("pen.edit")}</button>
          <button aria-pressed={desk} onClick={() => setDesk(true)}>{t("photo.title")} · {photos.length}</button>
        </div>
        {desk ? <>
          {photoError && <p role="alert">{photoError}</p>}
          <PhotoDesk photos={photos} index={index} select={select} add={add} hidden={hidden}
            change={photos => setPiece({ ...piece, photos })} mono={mono} toggle={() => setGray(!mono)} />
        </> : <>

        {magazine?.controls}
        <input aria-label={t("pen.headline")} placeholder={t("pen.headline")} maxLength={240}
          value={piece.title} onChange={e => setPiece({ ...piece, title: e.target.value })} />
        <input aria-label={t("pen.byline")} placeholder={t("pen.byline")} maxLength={160}
          value={piece.byline} onChange={e => setPiece({ ...piece, byline: e.target.value })} />
        <div className="pen-tools">
          {([["**", "pen.bold"], ["*", "pen.italic"], ["## ", "pen.heading"], ["> ", "pen.quote"]] as const).map(([mark, label]) =>
            <button key={mark} onMouseDown={e => e.preventDefault()} onClick={() => format(mark)}>{t(label)}</button>)}
        </div>
        <textarea ref={text} aria-label={t("pen.body")} placeholder={t("pen.body")} value={piece.body}
          onChange={e => setPiece({ ...piece, body: e.target.value })} />
        </>}
      </fieldset>
      <Manuscript piece={piece} design={design} mono={mono} hidden={hidden} />
    </div>
    {error && <p role="alert">{error}{" "}
      {!magazine && <button disabled={busy || disabled} onClick={() => persist(null, false, true)}>{t("pen.copy")}</button>}
    </p>}
    <footer className="pen-row">
      {initial.id !== NEW_ID && <button disabled={busy || disabled} onClick={() => persist(null, true)}>{t("pen.delete")}</button>}
      {magazine ? <button className="primary" disabled={busy || disabled || magazine.invalid} onClick={() => persist(null)}>{t("layout.save")}</button> : <>
      <label>{t("pen.date")} <input type="date" value={date} disabled={busy} onChange={e => setDate(e.target.value)} /></label>
      {locked && <span>{t("layout.locked")}</span>}
      <button disabled={busy || disabled} onClick={() => persist(null)}>{initial.date ? t("pen.move") : t("pen.save")}</button>
      <button className="primary" disabled={busy || disabled || !date || locked || !piece.title.trim() || !piece.body.trim()}
        onClick={() => persist(date)}>{initial.date ? t("pen.update") : t("pen.include")}</button>
      </>}
    </footer>
  </dialog>;
}

export function EditorsPen({ paper, next, disabled, onSaved, config, photoPiece }: PenProps) {
  const { t, locale } = useI18n();
  const [book, setBook] = useState<PenBook>();
  const [error, setError] = useState("");
  const [writing, setWriting] = useState<Piece>();
  const [selected, select] = useState(photoPiece?.id ?? "");
  useEffect(() => {
    let active = true;
    api.dailyPen(paper).then(value => {
      if (!active) return;
      setBook(value);
      const requested = value.pieces.find(p => p.id === photoPiece?.id);
      if (requested && !(next.locked && requested.date === next.date)) setWriting(requested);
    }, e => { if (active) setError(String(e)); });
    return () => { active = false; };
  }, [paper]);
  if (error) return <p role="alert">{error}</p>;
  if (!book) return <p role="status">{t("proof.loading")}</p>;

  const rank = (p: Piece) => p.date === next.date ? 0 : !p.date ? 1 : 2;
  const pieces = [...book.pieces].sort((a,b) => rank(a) - rank(b) || Number(b.letter) - Number(a.letter));
  const current = pieces.find(p => p.id === selected) ?? pieces[0];
  const design = styleFor(config, isSunday(current?.date ?? next.date));
  const frozen = next.locked && current?.date === next.date;
  const display = (date: string) => new Date(date + "T00:00:00").toLocaleDateString(DATE_LOCALE[locale], { dateStyle: "medium" });
  function start(isLetter: boolean) {
    setWriting({ id: NEW_ID, letter: isLetter, date: null, title: isLetter ? t("pen.letter") : "", byline: "", body: "" });
  }
  async function save(piece: Piece, remove: boolean, copy: boolean) {
    if (!book) return;
    // A conflicting save can be recovered without overwriting the other writer.
    const revision = copy ? (await api.dailyPen(paper)).revision : book.revision;
    if (copy) piece = { ...piece, id: NEW_ID, date: null };
    const result = await api.dailyPen(paper, { revision, piece, delete: remove });
    setBook(result);
    select(piece.id === NEW_ID ? result.pieces[result.pieces.length - 1].id : piece.id);
    setWriting(undefined);
    onSaved();
  }

  return <section className="pen">
    <header className="pen-row">
      <div><small>{t("edition.next")} · {display(next.date)}</small><h2>{t("pen.title")}</h2></div>
      <button onClick={() => start(true)}>{t("pen.newLetter")}</button>
      <button className="primary" onClick={() => start(false)}>{t("pen.newArticle")}</button>
    </header>
    {current ? <div className="pen-library">
      <div className="pen-index">
        {pieces.map(p => <button key={p.id} aria-pressed={current.id === p.id} onClick={() => select(p.id)}>
          <small>{p.letter ? t("pen.letter") : t("pen.article")} · {p.date ? display(p.date) : t("pen.draft")}</small>
          <strong>{p.title || t("pen.headline")}</strong>
        </button>)}
      </div>
      <div>
        <div className="pen-row">
          <span>{frozen ? t("layout.locked") : current.date ? display(current.date) : t("pen.draft")}</span>
          <button onClick={() => setWriting(frozen ? { ...current, date: null, id: NEW_ID } : current)}>
            {frozen ? t("pen.copy") : t("pen.edit")}
          </button>
        </div>
        <Manuscript key={current.id} piece={current} design={design} mono={design.pictures === "mono"}
          hidden={design.pictures === "none" || !config.photos} />
      </div>
    </div> : <div className="pen-empty">
      <span aria-hidden="true">❦</span>
      <h3>{t("pen.empty")}</h3>
      <p>{t("pen.hint")}</p>
    </div>}
    {writing && <Writer config={config} openPhotos={writing.id === photoPiece?.id ? photoPiece.index : undefined} initial={writing} next={next} disabled={disabled} save={save} close={() => setWriting(undefined)} />}
  </section>;
}
