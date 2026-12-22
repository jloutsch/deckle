// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { emptyDesk, follow, mix } from "./desk";
import { DATE_LOCALE, useI18n } from "./i18n";
import type { Change } from "./SectionsTab";
import type { Desk, DeskRow, NewspaperProof, NextPaper } from "./types";
import "./desk.css";

interface Props {
  next: NextPaper;
  paper: string | null;
  desk?: Desk;
  change: Change;
  disabled: boolean;
  saving: boolean;
}

export default function EditorialDesk({ next, paper, desk = emptyDesk, change, disabled, saving }: Props) {
  const { t, locale } = useI18n();
  const [refresh, setRefresh] = useState(0);
  const [review, setReview] = useState<DeskRow[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [filter, setFilter] = useState<"all" | "reports" | "changes" | "following">("all");
  const [phrase, setPhrase] = useState("");
  const loaded = useRef<{ refresh: number; base: Promise<NewspaperProof | null> } | null>(null);
  const revision = JSON.stringify([desk, next.edits]);
  const save = (settings: Desk) => change(c => ({ ...c, desk: settings }));
  const unwatch = (value: string) => save({ ...desk, following: desk.following.filter(x => x !== value) });

  useEffect(() => {
    if (!refresh) return;
    let active = true;
    setBusy(true);
    setError("");
    async function update() {
      const initial = loaded.current?.refresh !== refresh;
      if (initial) loaded.current = { refresh, base: api.dailyProof(paper, next.date, null, null, null, desk) };
      const base = await loaded.current!.base;
      if (!active) return;
      const proof = base && !initial ? await api.dailyProof(paper, next.date, base.snapshot, null, null, desk) : base;
      if (!active) return;
      if (!proof) setError(t("proof.stale"));
      setReview(proof?.desk ?? null);
    }
    const timer = window.setTimeout(() => {
      update().catch(e => { if (active) setError(String(e)); }).finally(() => { if (active) setBusy(false); });
    }, 0);
    return () => { active = false; clearTimeout(timer); };
  }, [refresh, revision, paper, next.date]);

  const rows = review ?? [];
  const stats = mix(rows);
  const visible = rows.filter(({ coverage: c }) => {
    if (filter === "changes") return c?.change;
    if (filter === "reports") return c?.reports.length;
    if (filter === "following") return c?.following;
    return !c?.secondary;
  });
  const date = new Date(next.date + "T00:00:00Z").toLocaleDateString(DATE_LOCALE[locale], { dateStyle: "full", timeZone: "UTC" });
  const cached = [next.lead, ...next.tiles, ...next.inside].filter(tile => tile?.story && tile.story.section !== "reading");

  return <section className="desk">
    <header>
      <div><h1>{t("desk.title")}</h1><span className="small muted">{next.paper} · {date}</span></div>
      <button className="primary" disabled={busy || disabled} onClick={() => setRefresh(n => n+1)}>
        {t(busy ? "proof.updating" : next.locked ? "desk.lockedReview" : refresh ? "proof.refresh" : "desk.review")}
      </button>
    </header>
    <div className="desk-body">
      <div className="desk-ledger" aria-busy={busy}>
        {error ? <p role="alert" className="warn">{error}</p> : !review ? <>
          <h2>{t(next.locked ? "layout.locked" : "proof.headlines")}</h2>
          <p className="small muted" role="status">{t(busy ? "proof.loading" : next.locked ? "desk.frozen" : "desk.loadHint")}</p>
          {!next.locked && cached.slice(0,8).map((tile,i) => <div className="desk-row" key={i}>
            <span className="small muted">{tile!.kicker}</span><h3>{tile!.title}</h3>
          </div>)}
        </> : <>
          <div className="desk-total" aria-live="polite">
            <h2>{t("desk.estimate", { count: rows.length, minutes: stats.minutes })}</h2>
            <span>{t("desk.tally", { copies: stats.duplicates, related: stats.related, changes: stats.changes })}</span>
          </div>
          {desk.minutes > 0 && !next.locked && stats.minutes > desk.minutes && <p className="small">{t("desk.over")}</p>}
          <div className="desk-mix">
            {[...stats.sections].map(([name, n]) => <div key={name}>
              <span>{name}</span><meter value={n} max={rows.length} aria-label={name}/><b>{n}</b>
            </div>)}
          </div>
          <div className="seg">
            {(["all", "reports", "changes", "following"] as const).map(k => <button key={k} className={filter === k ? "on" : ""}
              aria-pressed={filter === k} onClick={() => setFilter(k)}>{t(`desk.${k}`)}</button>)}
          </div>
          {!visible.length && <p className="small muted">{t(rows.length ? "desk.emptyFilter" : "desk.empty")}</p>}
          {visible.map(({ title, source, section, coverage: c, words }, i) => <article className="desk-row" key={i}>
            <div className="desk-line">
              <span>{section}{source !== section && " · "+source} · {t("desk.words", { count: words })}</span>
              <button className="link" disabled={disabled} onClick={() => c?.following && desk.following.includes(c.following)
                ? unwatch(c.following) : save(follow(desk, title))}>
                {t(c?.following && desk.following.includes(c.following) ? "desk.unfollow" : "desk.follow")}
              </button>
            </div>
            <h3>{title}</h3>
            {c?.following && <p className="desk-match">{t("desk.match", { phrase: c.following })}</p>}
            {c?.change && <dl>
              <dt>{t("desk.yesterday")}</dt><dd>{c.change.previous}</dd>
              <dt>{t("desk.today")}</dt><dd>{c.change.current}</dd>
            </dl>}
            {c?.reports.map((r,j) => <div className="desk-report" key={j}>
              <strong>{t(r.duplicate ? "desk.copy" : "desk.related")} · {r.source}</strong>
              <div>{r.title}</div>
            </div>)}
          </article>)}
        </>}
      </div>
      <fieldset className="desk-controls" disabled={disabled}>
        <div className="desk-line"><h2>{t("desk.settings")}</h2>
          <button className="link" onClick={() => save({ ...emptyDesk, following: desk.following })}>{t("desk.reset")}</button>
        </div>
        <p className="small muted" role="status">{t(saving ? "studio.saving" : next.locked ? "desk.frozen" : "studio.autosave")}</p>
        <h3>{t("desk.time")}</h3>
        <div className="seg" role="group" aria-label={t("desk.time")}>
          {[0,10,20,30,60].map(minutes => <button key={minutes} aria-pressed={desk.minutes===minutes}
            className={desk.minutes===minutes ? "on" : ""} onClick={() => save({ ...desk, minutes })}>
            {minutes || t("desk.unlimited")}
          </button>)}
        </div>
        <p className="small muted">{t("desk.timeHint")}</p>
        {(["balanced","group","updates"] as const).map(k => <label key={k}>
          <input type="checkbox" checked={desk[k]} onChange={e=>save({ ...desk,[k]:e.target.checked })} />
          <span>{t(`desk.${k}`)}<small>{t(`desk.${k}Hint`)}</small></span>
        </label>)}
        <h3>{t("desk.following")}</h3>
        <p className="small muted">{t("desk.followHint")}</p>
        <form onSubmit={e=>{e.preventDefault();save(follow(desk,phrase));setPhrase("");}}>
          <input value={phrase} onChange={e=>setPhrase(e.target.value)} maxLength={180} aria-label={t("desk.phrase")} placeholder={t("desk.phrase")}/>
          <button className="ghost" disabled={!phrase.trim()}>{t("desk.follow")}</button>
        </form>
        {desk.following.map(s => <div key={s} className="desk-line desk-topic">{s}
          <button className="link" onClick={()=>unwatch(s)}>{t("desk.unfollow")}</button>
        </div>)}
      </fieldset>
    </div>
  </section>;
}
