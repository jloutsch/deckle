// SPDX-License-Identifier: GPL-3.0-or-later
import { lazy, Suspense, useEffect, useState } from "react";
import { platform } from "./platform";
import { SerialCatchUp } from "./SerialCatchUp";
import { SerialProfiles } from "./SerialProfiles";
import { SerialCalendar } from "./SerialCalendar";
import { api } from "./api";
import type { PenProps } from "./EditorsPen";
import { DATE_LOCALE, useI18n } from "./i18n";
import { serialOpening, validDates, type CatchRange, type Run, type SerialAction } from "./serialPlan";
import type { CatalogEntry } from "./types";
import "./serial.css";

const EvidenceBoard = lazy(() => import("./EvidenceBoard"));
const SerialAtlas = lazy(() => import("./SerialAtlas"));

export function Serial({ paper, next, disabled, onSaved }: Omit<PenProps, "config">) {
  const { t, locale } = useI18n();
  const [books, setBooks] = useState<CatalogEntry[]>([]);
  const [board, setBoard] = useState(false);
  const [atlas, setAtlas] = useState(false);
  const [profiles, setProfiles] = useState(false);
  const [active, setActive] = useState<Run>();
  const [draft, setDraft] = useState<Run>();
  const [path, setPath] = useState("");
  const [start, setStart] = useState(next.date);
  const [bookOrder, setBookOrder] = useState(false);
  const [minutes, setMinutes] = useState(0);
  const [first, setFirst] = useState(0);
  const [last, setLast] = useState(0);
  const [dates, setDates] = useState<string[]>([]);
  const [reminder, setReminder] = useState("recap");
  const [cards, setCards] = useState(true);
  const [exported, setExported] = useState(false);
  const [selected, select] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false);
  useEffect(() => {
    setBoard(false);
    setAtlas(false);
    setProfiles(false);
    setActive(undefined);
    let live = true;
    Promise.all([api.dailySerial(paper, { kind: "read" }), api.libraryCatalog(null)]).then(
      ([run, catalog]) => {
        if (!live) return;
        const list = catalog.entries.filter((b) => /\.epub$/i.test(b.path));
        setBooks(list);
        setPath(list[0]?.path ?? "");
        show(run);
      },
      (e) => {
        if (live) setError(String(e));
      },
    );
    return () => {
      live = false;
    };
  }, [paper]);

  useEffect(() => {
    if (draft || !active?.read_through) return;
    const row = document.getElementById("serial-row-" + selected);
    const list = row?.parentElement;
    if (row && list) {
      const box = row.getBoundingClientRect(),
        bounds = list.getBoundingClientRect();
      if (box.top < bounds.top || box.bottom > bounds.bottom) list.scrollTop += box.top - bounds.top;
    }
  }, [active, draft, selected]);

  function show(run: Run) {
    setActive(run);
    setExported(false);
    setReminder(!run.parts.length || run.recap ? "recap" : run.previous ? "lines" : "off");
    setCards(!run.parts.length || run.cards);
    setDraft(undefined);
    select(
      serialOpening(
        run.parts.map((p) => p.date),
        run.read_through,
        run.today,
        next.date,
      ),
    );
    setConfirm(false);
  }

  async function request(change: SerialAction) {
    setBusy(true);
    setError("");
    try {
      const run = await api.dailySerial(paper, change);
      if (change.kind === "prepare" && !change.selection) {
        setDraft(run);
        setDates(run.parts.map((p) => p.date));
        setFirst(0);
        setLast(run.parts.length - 1);
        select(0);
        setConfirm(false);
      } else {
        show(run);
        if (change.kind === "summary") select(change.index);
        onSaved();
      }
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function collect(run: Run, range?: CatchRange) {
    setBusy(true);
    setError("");
    setExported(false);
    try {
      const title =
        run.title
          .replace(/[^\p{L}\p{N} -]/gu, "")
          .trim()
          .slice(0, 72) || "The Serial";
      const suffix = platform.kind === "web" ? " " + Date.now() : "";
      const to = await platform.saveFile({
        defaultName:
          title +
          " - " +
          (range ? t("serial.catch") + " " + range.first + " - " + range.last : t("serial.collected")) +
          suffix +
          ".epub",
        filterName: "EPUB",
        extensions: ["epub"],
      });
      if (!to) return false;
      await api.serialCollect(paper, run.revision, to, range);
      await platform.afterSave(to);
      setExported(!range);
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(false);
    }
  }

  if (!active) return error ? <p role="alert">{error}</p> : <p role="status">{t("proof.loading")}</p>;
  const diary = minutes === -1;
  const prepare = { kind: "prepare", path, start, diary, book_order: diary && bookOrder, minutes: Math.max(0, minutes) } as const;
  const aids = { previous: reminder === "lines", recap: reminder === "recap", cards };
  const changed = aids.previous !== active.previous || aids.recap !== active.recap || cards !== active.cards;
  const run = draft ?? active;
  const rows = draft ? draft.parts.slice(first, last + 1) : active.parts;
  const offset = diary && !bookOrder && draft ? first : 0;
  const chosen = dates.slice(offset, offset + rows.length);
  const valid = validDates(chosen, start);
  const part = rows[selected];
  const format = (date: string) =>
    date &&
    new Date(date + "T12:00:00").toLocaleDateString(DATE_LOCALE[locale], { month: "short", day: "numeric", year: "numeric" });
  const hasRun = active.parts.length > 0;
  const status = draft ? t("serial.preview") : active.complete ? t("serial.finished") : t("serial.scheduled");
  if (board && hasRun)
    return (
      <Suspense fallback={<p>{t("cast.loading")}</p>}>
        <EvidenceBoard
          key={paper}
          paper={paper}
          run={active}
          format={format}
          close={() => setBoard(false)}
          saved={(revision) => {
            setActive({ ...active, revision });
            onSaved();
          }}
        />
      </Suspense>
    );
  if (atlas && hasRun)
    return (
      <Suspense fallback={<p>{t("cast.loading")}</p>}>
        <SerialAtlas
          key={JSON.stringify([paper, active.revision])}
          paper={paper}
          run={active}
          format={format}
          close={() => setAtlas(false)}
        />
      </Suspense>
    );
  if (profiles && hasRun)
    return (
      <SerialProfiles
        key={paper + String(active.revision)}
        paper={paper}
        run={active}
        format={format}
        close={() => setProfiles(false)}
      />
    );
  const controls = (
    <>
      <label>
        {t("serial.reminder")}
        <select value={reminder} onChange={(e) => setReminder(e.target.value)}>
          <option value="recap">{t("serial.recap")}</option>
          <option value="lines">{t("serial.previous")}</option>
          <option value="off">{t("serial.none")}</option>
        </select>
      </label>
      <label>
        <input type="checkbox" checked={cards} onChange={(e) => setCards(e.target.checked)} /> {t("serial.cards")}
      </label>
    </>
  );
  const bookForm = (
    <>
      {books.length ? (
        <div className="serial-form">
          <label>
            {t("serial.book")}
            <select value={path} onChange={(e) => setPath(e.target.value)}>
              {books.map((b) => (
                <option key={b.path} value={b.path}>
                  {b.title} · {b.authors.join(", ")}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t("serial.start")}
            <input type="date" min={next.date} value={start} onChange={(e) => setStart(e.target.value)} />
          </label>
          <label>
            {t("serial.pace")}
            <select value={minutes} onChange={(e) => setMinutes(+e.target.value)}>
              <option value={-1}>{t("serial.diary")}</option>
              {[0, 5, 10, 15, 20, 30].map((n) => (
                <option key={n} value={n}>
                  {n ? n + " min" : t("serial.chapter")}
                </option>
              ))}
            </select>
          </label>
          {diary && (
            <label>
              {t("serial.order")}
              <select value={bookOrder ? "book" : "calendar"} onChange={(e) => setBookOrder(e.target.value === "book")}>
                <option value="calendar">{t("serial.calendarOrder")}</option>
                <option value="book">{t("serial.bookOrder")}</option>
              </select>
            </label>
          )}
          <button className="primary" disabled={start < next.date} onClick={() => request(prepare)}>
            {t("serial.preview")}
          </button>
        </div>
      ) : (
        <p>{t("serial.empty")}</p>
      )}
      {diary && hasRun && <p>{t(bookOrder ? "serial.sequence" : "serial.detect")}</p>}
    </>
  );
  return (
    <section className="pen serial">
      <header className="pen-row">
        <div>
          <small>{next.date}</small>
          <h2>{t("serial.title")}</h2>
        </div>
        {hasRun && !draft && (
          <button disabled={busy || disabled} onClick={() => setBoard(true)}>
            {t("board.title")}
          </button>
        )}
        {hasRun && !draft && (
          <button disabled={busy || disabled} onClick={() => setAtlas(true)}>
            {t("atlas.title")}
          </button>
        )}
        {hasRun && !draft && (
          <button disabled={busy || disabled} onClick={() => setProfiles(true)}>
            {t("cast.title")}
          </button>
        )}
        {active.complete && !draft && (
          <button className="primary" disabled={busy || disabled} onClick={() => collect(active)}>
            {t("serial.export")}
          </button>
        )}
        {hasRun && !draft && (
          <button
            disabled={busy || disabled}
            onClick={() => (confirm ? request({ kind: "stop", revision: active.revision }) : setConfirm(true))}
          >
            {t(confirm ? "serial.confirm" : "serial.stop")}
          </button>
        )}
        {(draft || confirm) && (
          <button
            disabled={busy}
            onClick={() => {
              show(active);
              setError("");
            }}
          >
            {t("serial.cancel")}
          </button>
        )}
      </header>
      {hasRun && (confirm || draft) && <p>{t("board.lifetime")}</p>}
      {exported && !draft && <p role="status">{t("serial.exported")}</p>}
      {error && <p role="alert">{error}</p>}
      <fieldset disabled={busy || disabled}>
        {!draft &&
          (hasRun ? (
            <details className="serial-new">
              <summary>{t("serial.replace")}</summary>
              {bookForm}
            </details>
          ) : (
            bookForm
          ))}
        {hasRun && !draft && (
          <div className="serial-form serial-aids">
            {controls}
            <button disabled={!changed} onClick={() => request({ kind: "aids", revision: active.revision, ...aids })}>
              {t("serial.apply")}
            </button>
            {!active.complete && <span>{t("serial.unlock", { date: format(rows[rows.length - 1].date) })}</span>}
          </div>
        )}
        {draft && (
          <div className="serial-form">
            <label>
              {t("serial.first")}
              <select
                value={first}
                onChange={(e) => {
                  setFirst(+e.target.value);
                  select(0);
                }}
              >
                {draft.parts.map((p, i) => (
                  <option key={i} value={i} disabled={i > last}>
                    {i + 1} · {p.heading}
                  </option>
                ))}
              </select>
            </label>
            <label>
              {t("serial.last")}
              <select
                value={last}
                onChange={(e) => {
                  setLast(+e.target.value);
                  select(0);
                }}
              >
                {draft.parts.map((p, i) => (
                  <option key={i} value={i} disabled={i < first}>
                    {i + 1} · {p.heading}
                  </option>
                ))}
              </select>
            </label>
            {controls}
            <button
              className="primary"
              disabled={!valid}
              onClick={() =>
                request({
                  ...prepare,
                  selection: { first, dates: chosen, ...aids, revision: draft.revision, fingerprint: draft.fingerprint },
                })
              }
            >
              {t(hasRun ? "serial.replace" : "serial.save")}
            </button>
          </div>
        )}
        {draft && (
          <p role="status">
            {valid && diary && !bookOrder
              ? t("serial.matches", { count: rows.filter((p) => p.detected).length })
              : t(valid ? (diary && bookOrder ? "serial.sequence" : "serial.hint") : "serial.invalid")}
          </p>
        )}
        {hasRun && !draft && (
          <SerialCatchUp
            preview={select}
            key={active.title + active.parts[0].date}
            run={active}
            format={format}
            save={(range) => collect(active, range)}
            bookmark={(date) => request({ kind: "bookmark", revision: active.revision, date })}
          />
        )}
        {part && (!draft || valid) && (
          <SerialCalendar
            dates={draft ? chosen : rows.map((r) => r.date)}
            selected={selected}
            onPick={(i) => {
              select(i);
              document.getElementById("serial-row-" + i)?.scrollIntoView({ block: "nearest" });
            }}
          />
        )}
        {part ? (
          <div className="serial-grid">
            <div className="serial-index">
              <small>
                {status} · {rows.length}
              </small>
              {rows.map((p, i) => (
                <div id={"serial-row-" + i} key={i} className={i === selected ? "current" : ""}>
                  <button aria-pressed={i === selected} onClick={() => select(i)}>
                    <strong>
                      {i + 1}. {p.heading}
                    </strong>
                    <span>
                      {p.source && (
                        <>
                          {p.source}
                          <br />
                        </>
                      )}
                      {draft ? (p.detected ? t("serial.matched") + " · " : "") : format(p.date) + " · "}
                      {p.minutes} min
                    </span>
                  </button>
                  {draft && (
                    <input
                      aria-label={p.heading + " · " + (i + 1)}
                      type="date"
                      min={start}
                      value={chosen[i]}
                      onFocus={() => select(i)}
                      onChange={(e) => setDates(dates.map((d, j) => (i + offset === j ? e.target.value : d)))}
                    />
                  )}
                </div>
              ))}
            </div>
            <div>
              <article>
                <small>
                  {format(draft ? chosen[selected] : part.date)} · {selected + 1} / {rows.length}
                </small>
                <h3>{run.title}</h3>
                <em>{run.author}</em>
                <div>❦</div>
                {part.source && <small>{part.source}</small>}
                <h4>{part.heading}</h4>
                <p>{part.opening}</p>
              </article>
              {!draft &&
                (part.guide.recap ||
                  part.guide.cards.length > 0 ||
                  (active.recap && selected > 0 && rows[selected - 1].date !== part.date)) && (
                  <aside className="serial-guide">
                    {part.guide.recap && (
                      <>
                        <small>
                          {t("serial.recap")}
                          {selected > 0 && " · " + format(rows[selected - 1].date)}
                          {part.guide.ai && " · " + t("serial.ai")}
                        </small>
                        <p>{part.guide.recap}</p>
                      </>
                    )}
                    {active.recap && selected > 0 && rows[selected - 1].date !== part.date && (
                      <div className="serial-rewrite">
                        <button
                          disabled={changed}
                          onClick={() =>
                            request({ kind: "summary", revision: active.revision, index: selected, restore: part.guide.ai })
                          }
                        >
                          {t(busy ? "proof.loading" : part.guide.ai ? "serial.restore" : "serial.generate")}
                        </button>
                        {!part.guide.ai && (
                          <span role="status">{t(part.guide.fallback ? "serial.fallback" : "serial.privacy")}</span>
                        )}
                      </div>
                    )}
                    {part.guide.cards.length > 0 && <small>{t("serial.cards")}</small>}
                    {part.guide.cards.map((card) => (
                      <blockquote key={card.name}>
                        <strong>{card.name}</strong> · {t("serial.part", { number: card.part })}
                        <br />
                        {card.quote}
                      </blockquote>
                    ))}
                  </aside>
                )}
            </div>
          </div>
        ) : (
          <div className="pen-empty">
            <span>❦</span>
            <h3>{diary ? t("serial.diary") : minutes ? minutes + " min" : t("serial.chapter")}</h3>
            <p>{t(diary ? (bookOrder ? "serial.sequence" : "serial.detect") : "serial.intro")}</p>
          </div>
        )}
      </fieldset>
    </section>
  );
}
