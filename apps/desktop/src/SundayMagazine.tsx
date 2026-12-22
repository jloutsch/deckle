// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { styleFor } from "./design";
import { Writer, type PenProps } from "./EditorsPen";
import { DATE_LOCALE, useI18n } from "./i18n";
import { recurring, sunday } from "./magazine";
import { NEW_ID } from "./pen";
import { Picture } from "./PhotoDesk";
import { platform } from "./platform";
import type { MagazineAction, MagazineCover, MagazineStory, PenBook, Piece } from "./types";
import "./sundayMagazine.css";

export function SundayMagazine({ photoPiece, paper, next, config, disabled, onSaved }: PenProps) {
  const { t, locale } = useI18n();
  const [date, setDate] = useState(() => sunday(next.date));
  const [book, setBook] = useState<PenBook>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [cover, setCover] = useState<MagazineCover>();
  const [writing, setWriting] = useState<MagazineStory>();
  const [column, setColumn] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    let active = true;
    api.dailyPen(paper).then(b => {
      if (!active) return;
      setBook(b);
      const requested = b.magazines?.find(m => m.date === date)?.stories.find(s => s.piece.id === photoPiece?.id);
      if (requested && !next.locked) edit(requested);
    }, e => { if (active) setError(String(e)); });
    return () => { active = false; };
  }, [paper]);

  if (!book) return error ? <p role="alert">{error}</p> : <p role="status">{t("proof.loading")}</p>;
  const issue = book.magazines?.find(m => m.date === date);
  const stories = issue?.stories ?? [];
  const original = issue?.cover ?? { name: "Sunday Magazine", headline: "", lines: "" };
  const design = styleFor(config, true);
  const hidden = design.pictures === "none" || !config.photos;
  const lead = stories[0]?.piece;
  const photo = hidden ? undefined : lead?.photos?.[0];
  const frozen = next.locked && next.date === date;
  const readOnly = disabled || frozen || busy;
  const display = new Date(date + "T12:00:00").toLocaleDateString(DATE_LOCALE[locale], { dateStyle: "long" });
  const columns = recurring(book, date);
  const labels = { feature: t("mag.feature"), essay: t("mag.essay"), column: t("mag.column") };

  async function apply(action: MagazineAction) {
    if (!book || readOnly) return;
    setBusy(true);
    setError("");
    try {
      setBook(await api.dailyMagazine(paper, { revision: book.revision, date, ...action }));
      onSaved();
    } finally {
      setBusy(false);
    }
  }
  function update(action: MagazineAction) {
    apply(action).catch(e => setError(String(e)));
  }
  function edit(entry: MagazineStory) {
    setWriting(entry);
    setColumn(entry.column);
  }
  function start(layout: MagazineStory["layout"], name = "") {
    edit({ layout, column: name, piece: { id: NEW_ID, letter: false, date: null, title: "", body: "", byline: columns.get(name) ?? "" } });
  }
  async function save(piece: Piece, remove: boolean) {
    if (!writing) return;
    await apply(remove ? { kind: "remove", id: piece.id } : { kind: "write", entry: { ...writing, piece, column } });
    setWriting(undefined);
  }
  async function closeCover() {
    if (busy || (cover !== original && (cover?.name !== original.name || cover?.lines !== original.lines || cover?.headline !== original.headline) && !(await platform.confirm(t("pen.discard"))))) return;
    dialog.current?.close();
    setCover(undefined);
    setError("");
  }
  function preview(value: MagazineCover) {
    return <article className="mag-cover">
      <small>{display}</small>
      <h3>{value.name}</h3>
      {photo ? <Picture photo={photo} mono={design.pictures === "mono"} /> : <div className="mag-type" aria-hidden="true">S</div>}
      <strong>{value.headline || lead?.title || t("pen.headline")}</strong>
      {value.lines && <p>{value.lines}</p>}
    </article>;
  }
  return <section className="pen">
    <header className="pen-row">
      <div><small>{frozen ? t("layout.locked") : issue?.included ? t("mag.included") : t("pen.draft")}</small>
        <h2>{t("mag.title")}</h2></div>
      <button aria-label={t("mag.previous")} disabled={busy} onClick={() => { setDate(sunday(date, -1)); setError(""); }}>←</button>
      <b>{display}</b>
      <button aria-label={t("mag.next")} disabled={busy} onClick={() => { setDate(sunday(date, 1)); setError(""); }}>→</button>
      <button className={issue?.included ? undefined : "primary"} disabled={readOnly || !stories.length}
        onClick={() => update({ kind: "include", included: !issue?.included })}>
        {issue?.included ? t("pen.move") : t("pen.include")}
      </button>
    </header>
    {error && !cover && <p role="alert">{error}</p>}
    <div className="mag-grid">
      <div>
        {preview(original)}
        <div className="mag-edit"><button disabled={readOnly} onClick={() => { setError(""); setCover(original); dialog.current?.showModal(); }}>{t("mag.edit")}</button></div>
      </div>
      <div>
        <h3>{t("mag.contents")}</h3>
        <p>{t("mag.hint")}</p>
        {hidden && <p>{t("photo.hidden")}</p>}
        {stories.map(({ piece, layout, column }, i) => <div className="mag-story" key={piece.id}>
          <button disabled={readOnly} onClick={() => edit(stories[i])}>
            <small>{String(i + 1).padStart(2, "0")} · {column || labels[layout]}</small>
            <strong>{piece.title || t("pen.headline")}</strong>
            {piece.byline}
          </button>
          {[true, false].map(up => <button key={String(up)} disabled={readOnly || (up ? !i : i === stories.length - 1)}
            aria-label={t(up ? "layout.up" : "layout.down", { title: piece.title })}
            onClick={() => update({ kind: "move", id: piece.id, up })}>{up ? "↑" : "↓"}</button>)}
        </div>)}
        <div className="pen-row mag-add">
          {(["feature", "essay", "column"] as const).map(layout =>
            <button key={layout} disabled={readOnly} onClick={() => start(layout)}>+ {labels[layout]}</button>)}
        </div>
        {columns.size > 0 && <label>{t("mag.repeat")} <select disabled={readOnly} value="" onChange={e => start("column", e.target.value)}>
          <option value="" disabled>{t("mag.column")}</option>
          {Array.from(columns.keys(), name => <option key={name}>{name}</option>)}
        </select></label>}
      </div>
    </div>
    <dialog className="pen-dialog mag-dialog" ref={dialog} aria-label={t("mag.edit")} onCancel={e => { e.preventDefault(); void closeCover(); }}>
      {cover && <div className="mag-grid">
        {preview(cover)}
        <fieldset disabled={busy}>
          <h3>{t("mag.edit")}</h3>
          <label>{t("mag.name")}<input maxLength={80} value={cover.name} onChange={e => setCover({ ...cover, name: e.target.value })} /></label>
          <label>{t("pen.headline")}<input maxLength={240} value={cover.headline} placeholder={lead?.title} onChange={e => setCover({ ...cover, headline: e.target.value })} /></label>
          <label>{t("mag.lines")}<textarea maxLength={400} rows={4} value={cover.lines} onChange={e => setCover({ ...cover, lines: e.target.value })} /></label>
          <p>{t("mag.hint")}</p>
          {error && <p role="alert">{error}</p>}
          <button onClick={closeCover}>{t("pressRoom.close")}</button>{" "}
          <button className="primary" disabled={readOnly || !cover.name.trim()} onClick={() =>
            apply({ kind: "cover", cover }).then(() => { dialog.current?.close(); setCover(undefined); }, e => setError(String(e)))
          }>{t("layout.save")}</button>
        </fieldset>
      </div>}
    </dialog>
    {writing && <Writer openPhotos={writing.piece.id === photoPiece?.id ? photoPiece.index : undefined} initial={writing.piece} next={{ ...next, date }} config={config} disabled={readOnly}
      save={save} close={() => setWriting(undefined)} magazine={{
        dirty: column !== writing.column, invalid: writing.layout === "column" && !column.trim(),
        controls: writing.layout === "column" ? <input maxLength={80} aria-label={t("mag.columnName")} placeholder={t("mag.columnName")} value={column} onChange={e => setColumn(e.target.value)} /> : <strong>{labels[writing.layout]}</strong>
      }} />}
  </section>;
}
