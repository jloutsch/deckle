// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { useI18n } from "./i18n";
import type { Run } from "./serialPlan";
import { categories, neighbours, pinned, threads, type Action, type Board, type Hit, type Category } from "./evidence";
import "./evidence.css";

type Props = {
  paper: string | null;
  run: Run;
  format: (date: string) => string;
  close: () => void;
  saved: (revision: number) => void;
};
export default function EvidenceBoard(props: Props) {
  const { run, format, close } = props;
  const { t } = useI18n();
  const dates = Array.from(
    new Set(run.parts.filter((p) => run.read_through && p.date <= run.read_through && p.date <= run.today).map((p) => p.date)),
  );
  const [index, move] = useState(dates.length - 1);
  const [writing, setWriting] = useState(false);
  const through = dates[index];
  return (
    <section className="pen serial evidence">
      <header className="pen-row">
        <div>
          <small>
            {t("serial.title")} · {run.title}
          </small>
          <h2>{t("board.title")}</h2>
        </div>
        <button disabled={writing} onClick={close}>
          {t("cast.back")}
        </button>
      </header>
      {!through ? (
        <p>{t("board.locked")}</p>
      ) : (
        <>
          <fieldset className="cast-dates" disabled={writing}>
            <label>
              {t("cast.through")}
              <select value={through} onChange={(e) => move(dates.indexOf(e.target.value))}>
                {dates.map((d) => (
                  <option key={d} value={d}>
                    {format(d)}
                  </option>
                ))}
              </select>
            </label>
            <button aria-label={t("cast.earlier")} disabled={!index} onClick={() => move(index - 1)}>
              ←
            </button>
            <input
              type="range"
              aria-label={t("cast.through")}
              aria-valuetext={format(through)}
              min={0}
              max={dates.length - 1}
              value={index}
              disabled={dates.length === 1}
              onChange={(e) => move(+e.target.value)}
            />
            <button aria-label={t("cast.later")} disabled={index === dates.length - 1} onClick={() => move(index + 1)}>
              →
            </button>
            <button disabled={through === run.read_through} onClick={() => move(dates.length - 1)}>
              {t("cast.limit", { date: format(dates[dates.length - 1]) })}
            </button>
          </fieldset>
          <Desk key={through} {...props} through={through} writing={writing} setWriting={setWriting} />
        </>
      )}
    </section>
  );
}

function Desk({
  paper,
  run,
  through,
  format,
  saved,
  writing,
  setWriting,
}: Props & { through: string; writing: boolean; setWriting: (b: boolean) => void }) {
  const { t } = useI18n();
  const [board, setBoard] = useState<Board>();
  const [id, select] = useState(0);
  const [term, setTerm] = useState("");
  const [query, search] = useState("");
  const [category, setCategory] = useState<Category>("passage");
  const [error, setError] = useState("");
  const [loading, load] = useState(false);
  const [remove, setConfirmRemove] = useState(false);
  const [target, link] = useState(0);
  const surface = useRef<HTMLDivElement>(null);
  const [notes, setNotes] = useState<Record<number, string>>({});
  const editable = through === run.read_through;
  const pin = board?.pins.find((p) => p.id === id) ?? board?.pins[0];
  useEffect(() => {
    const area = surface.current;
    const card = area?.querySelector(".clue[aria-pressed=true]");
    if (!area || !card) return;
    const box = card.getBoundingClientRect(),
      bounds = area.getBoundingClientRect();
    if (box.bottom > bounds.bottom) area.scrollTop += box.bottom - bounds.bottom + 14;
    else if (box.top < bounds.top) area.scrollTop += box.top - bounds.top - 14;
  }, [pin?.id, query]);
  const focus = (value: number) => {
    select(value);
    link(0);
    setConfirmRemove(false);
    search("");
    setTerm("");
    setError("");
  };
  useEffect(() => {
    let live = true;
    load(true);
    const timer = setTimeout(
      () =>
        api.serialEvidence(paper, run.revision, through, { kind: "read", query }).then(
          (data) => {
            if (live) {
              setBoard(data);
              setError("");
              load(false);
            }
          },
          (e) => {
            if (live) {
              setError(String(e));
              load(false);
            }
          },
        ),
      60,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [paper, run.revision, through, query]);
  async function change(action: Action) {
    setWriting(true);
    try {
      const data = await api.serialEvidence(paper, run.revision, through, action);
      setBoard(data);
      if (action.kind === "note") setNotes((old) => ({ ...old, [action.id]: action.text }));
      focus(action.kind === "pin" ? data.pins.at(-1)!.id : (pin?.id ?? 0));
      saved(data.revision);
    } catch (e) {
      setError(String(e));
    } finally {
      setWriting(false);
    }
  }
  function find(value: string) {
    setTerm(value);
    if (query !== value.trim()) load(true);
    search(value.trim());
    setConfirmRemove(false);
    setError("");
  }
  function cite(h: Hit, phrase: string) {
    const i = h.quote.toLowerCase().indexOf(phrase.toLowerCase());
    return (
      <>
        <strong>
          {format(h.date)} · {t("serial.part", { number: h.part })}
        </strong>
        <small>{h.source}</small>
        <blockquote>
          {i < 0 ? (
            h.quote
          ) : (
            <>
              {h.quote.slice(0, i)}
              <mark>{h.quote.slice(i, i + phrase.length)}</mark>
              {h.quote.slice(i + phrase.length)}
            </>
          )}
        </blockquote>
      </>
    );
  }
  if (!board) return <p role="status">{error || t("cast.loading")}</p>;
  const connected = pin ? neighbours(board, pin.id) : [];
  const others = board.pins.filter((p) => p !== pin && !connected.includes(p));
  return (
    <>
      {!editable && <p className="board-rewind">{t("board.rewind")}</p>}
      {error && <p role="alert">{error}</p>}
      <fieldset disabled={writing} className="board-grid">
        <div>
          <div className="board-stats">
            <strong>
              {t("board.pins")} · {board.pins.length}
            </strong>
            <span>
              {t("board.threads")} · {board.threads.length}
            </span>
          </div>
          <div className="board-surface" ref={surface}>
            {!board.pins.length ? (
              <div className="board-empty">
                <b>✧</b>
                <h3>{t("board.empty")}</h3>
                <p>{t("board.hint")}</p>
              </div>
            ) : (
              <div className="board-cards">
                <svg
                  width="100%"
                  height="100%"
                  preserveAspectRatio="none"
                  viewBox={`0 0 100 ${Math.ceil(board.pins.length / 2) * 198 + 24}`}
                  aria-hidden="true"
                >
                  {threads(board).map(({ a, b, d }) => (
                    <path
                      key={a + "-" + b}
                      d={d}
                      className={pin?.id === a || pin?.id === b ? "active" : ""}
                      vectorEffect="non-scaling-stroke"
                    />
                  ))}
                </svg>
                {board.pins.map((p) => (
                  <button
                    key={p.id}
                    className={"clue " + p.category}
                    aria-pressed={p === pin && !query}
                    onClick={() => focus(p.id)}
                  >
                    <i aria-hidden="true" />
                    <small>
                      {t(`board.${p.category}`)} · {t("serial.part", { number: p.hit.part })}
                    </small>
                    <strong>{p.term}</strong>
                    <span>{p.hit.quote}</span>
                    <time>
                      {format(p.hit.date)} {p.note && " · ✎"}
                    </time>
                  </button>
                ))}
              </div>
            )}
          </div>
          <p className="board-foot">{t("board.lifetime")}</p>
        </div>
        <div className="board-side">
          <form
            className="board-search"
            onSubmit={(e) => {
              e.preventDefault();
              find(term);
            }}
          >
            <input
              aria-label={t("board.search")}
              placeholder={t("board.search")}
              type="search"
              value={term}
              maxLength={80}
              onChange={(e) => {
                setTerm(e.target.value);
                if (!e.target.value) search("");
              }}
            />
            <button className="primary" disabled={term.trim().length < 2 || loading}>
              {t("board.find")}
            </button>
          </form>
          {query ? (
            <div className="board-results">
              <div className="board-row">
                <strong>
                  {query} {loading ? "…" : "· " + board.hits.length + (board.more ? "+" : "")}
                </strong>
                <button onClick={() => focus(pin?.id ?? 0)}>{t("board.done")}</button>
              </div>
              {editable && (
                <label>
                  {t("board.type")}{" "}
                  <select value={category} onChange={(e) => setCategory(e.target.value as Category)}>
                    {categories.map((c) => (
                      <option key={c} value={c}>
                        {t(`board.${c}`)}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {loading ? (
                <p role="status">{t("cast.loading")}</p>
              ) : (
                !error && (
                  <div key={query} className="board-hits">
                    {!board.hits.length && <p>{t("board.none")}</p>}
                    {board.hits.map((h) => {
                      const existing = pinned(board.pins, query, h);
                      return (
                        <div key={h.part + "-" + h.paragraph}>
                          {cite(h, query)}
                          {existing ? (
                            <button onClick={() => focus(existing.id)}>{t("board.show")}</button>
                          ) : (
                            editable && (
                              <button
                                onClick={() =>
                                  change({ kind: "pin", term: query, category, part: h.part, paragraph: h.paragraph })
                                }
                              >
                                {t("board.pin")}
                              </button>
                            )
                          )}
                        </div>
                      );
                    })}
                  </div>
                )
              )}
            </div>
          ) : pin ? (
            <div className="board-detail" key={pin.id}>
              <div className="board-row">
                <h3>{pin.term}</h3>
                <button onClick={() => find(pin.term)}>{t("board.trace")}</button>
              </div>
              {cite(pin.hit, pin.term)}
              <small>
                {t("board.added")} · {format(pin.added)}
              </small>
              <h4>{t("board.theory")}</h4>
              {editable ? (
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    change({ kind: "note", id: pin.id, text: String(new FormData(e.currentTarget).get("note")).trim() });
                  }}
                >
                  <textarea
                    name="note"
                    maxLength={2000}
                    aria-label={t("board.theory")}
                    value={notes[pin.id] ?? pin.note}
                    onChange={(e) => setNotes({ ...notes, [pin.id]: e.target.value })}
                    rows={3}
                  />
                  <button disabled={(notes[pin.id] ?? pin.note) === pin.note}>
                    {t((notes[pin.id] ?? pin.note) === pin.note && pin.note ? "board.saved" : "board.save")}
                  </button>
                </form>
              ) : (
                <p>{pin.note || "—"}</p>
              )}
              <h4>{t("board.threads")}</h4>
              {connected.map((p) => (
                <div key={p.id} className="board-row">
                  <button onClick={() => focus(p.id)}>
                    {p.term} · {t("serial.part", { number: p.hit.part })}
                  </button>
                  {editable && (
                    <button onClick={() => change({ kind: "thread", a: pin.id, b: p.id, linked: false })}>
                      {t("board.cut")}
                    </button>
                  )}
                </div>
              ))}
              {!connected.length && !others.length && <p>{t("board.pair")}</p>}
              {editable && !!others.length && (
                <div className="board-row">
                  <select aria-label={t("board.choose")} value={target} onChange={(e) => link(+e.target.value)}>
                    <option value={0}>{t("board.choose")}</option>
                    {others.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.term} · {t("serial.part", { number: p.hit.part })}
                      </option>
                    ))}
                  </select>
                  <button disabled={!target} onClick={() => change({ kind: "thread", a: pin.id, b: target, linked: true })}>
                    {t("board.link")}
                  </button>
                </div>
              )}
              {editable && (
                <div className="board-row board-remove">
                  <button onClick={() => (remove ? change({ kind: "remove", id: pin.id }) : setConfirmRemove(true))}>
                    {t(remove ? "board.confirm" : "board.remove")}
                  </button>
                  {remove && <button onClick={() => setConfirmRemove(false)}>{t("board.cancel")}</button>}
                </div>
              )}
            </div>
          ) : (
            <p>{t("board.hint")}</p>
          )}
        </div>
      </fieldset>
    </>
  );
}
