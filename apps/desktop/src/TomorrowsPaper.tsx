// SPDX-License-Identifier: GPL-3.0-or-later
import LayoutEditor from "./LayoutEditor";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import LivePreview from "./LivePreview";
import { DATE_LOCALE, useI18n } from "./i18n";
import { loadMastheadFonts } from "./mastheadFonts";
import { faceFamily, mastheadChoice } from "./mastheadView";
import type { NewspaperProof, IssueEdits, EditionChange, EditionStory, NextPaper, Tile } from "./types";

const same = (a: EditionStory | null, b: EditionStory | null) =>
  !!a && !!b && a.section === b.section && a.id === b.id;

interface Props {
  next: NextPaper | null;
  paper?: string | null;
  masthead?: string;
  locked: boolean;
  onChange: (change: EditionChange) => void | Promise<boolean>;
  onSections: () => void;
  children: ReactNode;
}

export default function TomorrowsPaper({ next, paper = null, masthead, locked, onChange, onSections, children }: Props) {
  const { t, locale } = useI18n();
  const [live, setLive] = useState(false);
  const [proof, setProof] = useState<NewspaperProof | null>(null);
  const [ready, setReady] = useState(false);
  const [past, setPast] = useState<IssueEdits[]>([]);
  const [future, setFuture] = useState<IssueEdits[]>([]);
  const onProof = useCallback((page: NewspaperProof | null) => {
    setReady(!!page);
    if (page) setProof(page);
  }, []);

  const [selection, select] = useState<EditionStory | null>(null);
  const editor = useRef<HTMLDivElement>(null);
  useEffect(loadMastheadFonts, []);
  const face = mastheadChoice(masthead);
  const stories = next?.tiles.filter((tile) => tile.story) ?? [];
  const late = next?.tiles.filter((tile) => tile.dashed) ?? [];
  const lead = next?.lead;
  const inside = next?.inside ?? [];
  const editable = [lead, ...stories, ...inside].filter((tile): tile is Tile => !!tile?.story);
  const selected = editable.find((tile) => same(tile.story, selection)) ?? lead;
  const story = selected?.story;
  const edits = next?.edits;
  const changed = edits && (edits.lead || edits.omitted.length > 0 || edits.limit !== null || edits.layout?.order.length || edits.layout?.designs.length || edits.layout?.sections.length);
  const pinned = same(edits?.lead ?? null, lead?.story ?? null);
  const language = DATE_LOCALE[locale];
  const family = `${faceFamily(face === "file" ? "consent" : face)}, ui-serif, Georgia, serif`;

  async function edit(change: EditionChange, direction?: "undo" | "redo") {
    if (!edits || locked || next?.locked) return;
    if (await onChange(change) === false) return;
    setPast(direction === "undo" ? past.slice(0,-1) : [...past.slice(-49), edits]);
    setFuture(direction === "undo" ? [...future, edits] : direction === "redo" ? future.slice(0,-1) : []);
  }
  const save = (replace: IssueEdits) => { void edit({ replace }); };
  const showProof = live || !!next?.locked;
  function headline(tile: Tile) {
    const item = tile.story;
    if (!item) return null;
    return (
      <button
        className={tile === lead ? "headline lead" : "headline"}
        key={JSON.stringify([item.section, item.id])}
        aria-pressed={tile === selected}
        onClick={() => {
          select(item);
          requestAnimationFrame(() => editor.current?.scrollIntoView({ block: "nearest" }));
        }}
      >
        <span>{tile.kicker}</span>
        {tile.title}
      </button>
    );
  }

  return (
    <div className="edition-desk">
      <section className="tomorrow" id="tomorrows-paper" aria-label={t("edition.next")}>
        {next && (
          <>
            {!next.locked && <div className="proof-mode seg">
              <button className={live ? "" : "on"} aria-pressed={!live} onClick={() => { setLive(false); setProof(null); setReady(false); }}>{t("proof.headlines")}</button>
              <button className={live ? "on" : ""} aria-pressed={live} disabled={locked && !live} onClick={() => setLive(true)}>{t("proof.live")}</button>
            </div>}
            {showProof ? (
              <LivePreview key={String(next.locked)} paper={paper} next={next} face={family}
                onSelect={select} onProof={onProof} disabled={locked} onEdit={save} />
            ) : <>
              <article className="front">
                <div className="ears"><span>№ {next.number}</span><span>{next.place}</span></div>
                <div className="masthead-name" style={{ fontFamily: family }}>
                  {next.paper}
                </div>
                <div className="dateband">
                  {new Date(next.date + "T00:00:00Z").toLocaleDateString(language, { dateStyle: "full", timeZone: "UTC" })}
                </div>
                {lead && headline(lead)}
                <div className="tiles">{stories.map(headline)}</div>
                {(next.weather || late.length > 0) && (
                  <div className="late-slots">
                    {next.weather && <span>{t("edition.weather")}</span>}
                    {late.map((tile, i) => <span key={i}>{tile.kicker}</span>)}
                  </div>
                )}
              </article>
              {inside.length > 0 && (
                <details className="edition-inside">
                  <summary>{t("edition.more", { count: inside.length })}</summary>
                  {inside.map(headline)}
                </details>
              )}
            </>}
            <div className="edition-foot small muted">
              {next.checked ? t("edition.checked", { time: new Date(next.checked).toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" }) }) : t("edition.unchecked")}
              <button className="link" onClick={onSections}>{t("edition.sections")}</button>
            </div>
          </>
        )}
      </section>
      <div className="daily-side">
        {next && edits && (
          <div className="edition-editor" ref={editor}>
            {next.locked ? <div className="approval">
              <h2 className="daily-h2">{t("layout.locked")}</h2>
              <p>{t("layout.frozen", { date: next.date })}</p>
              <button className="ghost" disabled={locked} onClick={() => { setReady(false); setProof(null); setLive(true); onChange("unlock"); }}>{t("layout.unlock")}</button>
            </div> : <>
            {live && !next.editError && <>
              <div className="layout-actions">
                <button className="link" disabled={locked || !ready || !past.length} onClick={() => edit({ replace: past[past.length-1] }, "undo")}>{t("layout.undo")}</button>
                <button className="link" disabled={locked || !ready || !future.length} onClick={() => edit({ replace: future[future.length-1] }, "redo")}>{t("layout.redo")}</button>
                <button className="primary" disabled={locked || !ready || !proof?.chapters.length}
                  onClick={() => proof && onChange({ lock: { snapshot: proof.snapshot, edits } })}>{t("layout.lock")}</button>
              </div>
              <p className="small muted">{t("layout.lockHint", { date: next.date })}</p>
              {proof && <fieldset disabled={locked || !ready}><LayoutEditor proof={proof} edits={edits} selection={selection} select={select} save={save} /></fieldset>}
            </>}
            <div className="edition-foot">
              <h2 className="daily-h2" aria-live="polite">{t("edition.pages", { count: next.pages })}</h2>
              {!!changed && <button className="link" disabled={locked} onClick={() => { select(null); edit("reset"); }}>{t("edition.reset")}</button>}
            </div>
            {next.editError ? <p role="alert">{next.editError}</p> : (
              <fieldset disabled={locked || (live && !ready)}>
                <form
                  key={edits.limit ?? "auto"}
                  onSubmit={(event) => {
                    event.preventDefault();
                    const value = new FormData(event.currentTarget).get("limit");
                    edit({ limit: value ? Number(value) : null });
                  }}
                >
                  <label>{t("edition.limit")}
                    <input name="limit" type="number" min="1" max="999" defaultValue={edits.limit ?? ""} placeholder="∞" />
                  </label>
                  <button className="ghost">{t("edition.apply")}</button>
                </form>
                {!live && <p className="small muted">{t("edition.hint")}</p>}
                {!live && edits.lead && !pinned && <p className="small" role="status">{t("edition.fallback")}</p>}
                {!live && story && (
                  <div className="edition-selection">
                    <span className="small muted">{selected === lead ? t("edition.lead") : selected?.kicker}</span>
                    <h3>{selected?.title ?? story.title}</h3>
                    {(selected !== lead || !pinned) && (
                      <button className="primary" onClick={() => edit({ lead: story })}>
                        {t(selected === lead ? "edition.keep" : "edition.promote")}
                      </button>
                    )}
                    <button className="ghost" onClick={() => edit({ omit: story })}>{t("edition.omit")}</button>
                  </div>
                )}
                {edits.lead && <button className="link" onClick={() => edit("automatic")}>{t("edition.auto")}</button>}
                {edits.omitted.map((item, i) => (
                  <div className="edition-foot omitted small" key={i}>
                    <span>{item.title}</span>
                    <button className="link" onClick={() => edit({ restore: item })}>{t("edition.restore")}</button>
                  </div>
                ))}
              </fieldset>
            )}
            </>}
          </div>
        )}
        {children}
      </div>
    </div>
  );
}
