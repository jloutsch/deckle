// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { matches, papers, stepDay, titanic, type ArchivePage, type Reference } from "./archivePage";
import { useI18n } from "./i18n";
import { platform } from "./platform";
import "./timeMachine.css";

// Retain the reading desk across Daily room changes, only for this window.
let last = titanic;
let collection: Reference[] = [];

export default function TimeMachine() {
  const { t, locale } = useI18n();
  const [request, setRequest] = useState(last);
  const [date, setDate] = useState(last.date);
  const [current, show] = useState<ArchivePage>();
  const [error, fail] = useState("");
  const [notice, report] = useState("");
  const [saving, lock] = useState(false);
  const [items, setItems] = useState(collection);
  const [zoom, scale] = useState(100);
  const [ocr, transcript] = useState(false);
  const [query, search] = useState("");
  const viewer = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      api.archivePage(request.paper, request.date, request.page).then(p => {
        if (!active) return;
        show(p);
        // Reopening a page renews its reference after cache eviction.
        collection = collection.map(r => r.paper === p.paper && r.date === p.date && r.page === p.page ? { ...r, id: p.id } : r);
        setItems(collection);
      }).catch(e => { if (active) fail(String(e)); });
    }, 80);
    return () => { active = false; clearTimeout(timer); };
  }, [request]);

  function open({ paper, date, page }: typeof titanic) {
    last = { paper, date, page };
    setDate(date);
    setRequest(last);
    show(undefined);
    fail("");
    report("");
    scale(100);
    transcript(false);
    search("");
  }
  function change(next: Reference[]) {
    collection = next;
    setItems(next);
    report("");
  }
  async function save() {
    lock(true);
    report("");
    try {
      const suffix = platform.kind === "web" ? " " + Date.now() : "";
      const to = await platform.saveFile({ defaultName: "The Time Machine - " + items[0].date + suffix + ".epub", filterName: "EPUB", extensions: ["epub"] });
      if (!to) return;
      await api.archiveExport(items.map(i => i.id), to);
      await platform.afterSave(to);
      report(t("tm.saved"));
    } catch (e) { report(String(e)); }
    finally { lock(false); }
  }

  const active = items.some(i => i.id === current?.id);
  const parts = ocr && current ? matches(current.text, query) : [];
  const dateLine = new Date(request.date + "T00:00:00Z").toLocaleDateString(locale, { dateStyle: "full", timeZone: "UTC" });
  return <section className="tm">
    <aside>
      <div className="tm-name"><small>Chronicling America</small><h2>{t("tm.title")}</h2></div>
      <form onSubmit={e => { e.preventDefault(); open({ ...request, date, page: 1 }); }}>
        <label>{t("tm.paper")}<select value={request.paper} onChange={e => open({ paper: e.target.value, date: request.date, page: 1 })}>
          {papers.map(([id, title]) => <option key={id} value={id}>{title}</option>)}
        </select></label>
        <label>{t("tm.date")}<input type="date" required min="1756-01-01" max="1930-12-31" value={date} onChange={e => setDate(e.target.value)} /></label>
        <div className="tm-step">
          <button type="button" aria-label={t("tm.prev")} disabled={!stepDay(request.date, -1)} onClick={() => open({ ...request, date: stepDay(request.date, -1), page: 1 })}>←</button>
          <button type="submit">{t("tm.open")}</button>
          <button type="button" aria-label={t("tm.next")} disabled={!stepDay(request.date, 1)} onClick={() => open({ ...request, date: stepDay(request.date, 1), page: 1 })}>→</button>
        </div>
      </form>
      <button className="tm-trip" onClick={() => open(titanic)}>Titanic · 16 Apr 1912</button>
      <div className="tm-list">
        <small>{t("tm.book")} · {items.length}/20</small>
        {items.map(i => <div key={i.id}><button onClick={() => open(i)}>{i.title}<br/><span>{i.date} · {t("tm.page")} {i.page}</span></button>
          <button disabled={saving} aria-label={t("tm.remove") + " " + i.title + " " + i.page} onClick={() => change(items.filter(x => x.id !== i.id))}>×</button></div>)}
      </div>
      <button disabled={!current || active || saving || items.length >= 20} onClick={() => {
        if (current) change([...items, { id: current.id, paper: current.paper, date: current.date, page: current.page, title: current.title }]);
      }}>{active ? "✓ " + t("tm.added") : "+ " + t("tm.add")}</button>
      {items.length > 0 && <button className="primary" disabled={saving} onClick={save}>{t("tm.save")}</button>}
      {notice && <div role="status">{notice}</div>}
      <p>{t("tm.caution")}</p>
    </aside>
    <div className="tm-reader">
      <header><div><small>{dateLine}</small><h2>{papers.find(([id]) => id === request.paper)?.[1]}</h2></div>
        {current && <button onClick={() => platform.openUrl(current.source)}>Library of Congress ↗</button>}
      </header>
      {error ? <div role="alert">{error} <button onClick={() => open(request)}>{t("tm.retry")}</button></div> :
      !current ? <div role="status">{t("tm.loading")}</div> : <>
        <div className="tm-tools">
          <button aria-label={t("tm.prevPage")} disabled={current.page === 1} onClick={() => open({ ...request, page: current.page - 1 })}>‹</button>
          <select aria-label={t("tm.page")} value={current.page} onChange={e => open({ ...request, page: Number(e.target.value) })}>
            {Array.from({ length: current.total }, (_, i) => <option key={i} value={i+1}>{t("tm.page")} {i+1} / {current.total}</option>)}
          </select>
          <button aria-label={t("tm.nextPage")} disabled={current.page === current.total} onClick={() => open({ ...request, page: current.page + 1 })}>›</button>
          <span />
          <button aria-pressed={!ocr} onClick={() => transcript(false)}>{t("tm.scan")}</button>
          <button aria-pressed={ocr} disabled={!current.text} onClick={() => transcript(true)}>{t("tm.text")}</button>
          {!ocr && <><button aria-label={t("tm.out")} disabled={zoom === 50} onClick={() => scale(zoom-50)}>−</button>
            <button onClick={() => scale(100)}>{zoom}%</button>
            <button aria-label={t("tm.in")} disabled={zoom === 400} onClick={() => scale(zoom+50)}>+</button></>}
        </div>
        {ocr ? <div className="tm-ocr">
          <div>{t("tm.warn")}<input type="search" maxLength={100} aria-label={t("tm.find")} placeholder={t("tm.find")} value={query} onChange={e => search(e.target.value)} />
            {query.trim() && <output>{t("tm.matches", { count: Math.floor(parts.length/2) })}</output>}</div>
          <article key={query}>{parts.map((s,i) => i%2 ? <mark key={i}>{s}</mark> : s)}</article>
        </div> :
        <div className="tm-scan" tabIndex={0} ref={viewer} onPointerDown={e => {
          if (e.pointerType !== "mouse" || e.button !== 0) return;
          const v = e.currentTarget;
          v.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX + v.scrollLeft, y: e.clientY + v.scrollTop };
        }} onLostPointerCapture={() => { drag.current = null; }} onPointerMove={e => {
          if (drag.current) viewer.current?.scrollTo(drag.current.x - e.clientX, drag.current.y - e.clientY);
        }}><img draggable={false} style={{ width: zoom + "%" }} src={current.image} alt={current.title + " · " + dateLine + " · " + current.page} /></div>}
      </>}
    </div>
  </section>;
}
