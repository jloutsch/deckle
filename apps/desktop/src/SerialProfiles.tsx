// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect } from "react";
import { SerialConnections } from "./SerialConnections";
import type { Citation } from "./castGraph";
import { api } from "./api";
import { useI18n } from "./i18n";
import type { Run } from "./serialPlan";

export type Profile = {
  name: string;
  aliases: string[];
  connections: Record<string, Citation[]>;
  history: { date: string; part: number; source: string; quote: string; fragment: boolean; together: string[] }[];
};

type Props = { paper: string | null; run: Run; format: (d: string) => string; close: () => void };
export function SerialProfiles({ paper, run, format, close }: Props) {
  const { t } = useI18n();
  const dates = Array.from(
    new Set(run.parts.filter((p) => run.read_through && p.date <= run.read_through && p.date <= run.today).map((p) => p.date)),
  );
  const [through, setThrough] = useState(dates.at(-1) ?? "");
  const [cast, setCast] = useState<Profile[]>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [choice, setChoice] = useState<string[]>([]);
  const [map, setMap] = useState(false);
  const [oldest, setOldest] = useState(false);
  useEffect(() => {
    if (!through) return;
    let live = true;
    const timer = setTimeout(
      () =>
        api.serialProfiles(paper, run.revision, through).then(
          (profiles) => {
            if (live) setCast(profiles);
          },
          (e) => {
            if (live) setError(String(e));
          },
        ),
      65,
    );
    return () => {
      clearTimeout(timer);
      live = false;
    };
  }, [paper, run.revision, through]);
  const index = dates.indexOf(through);
  const move = (date: string) => {
    if (!date || date === through) return;
    setError("");
    setQuery("");
    setCast(undefined);
    setThrough(date);
  };
  const rows =
    cast?.filter((p) => [p.name, ...p.aliases].some((s) => s.toLowerCase().includes(query.trim().toLowerCase()))) ?? [];
  const person =
    rows.find((p) => p.name === choice[0]) ??
    rows.find((p) => choice.some((name) => p.name === name || p.aliases.includes(name))) ??
    rows[0];
  const choose = (p: Profile) => setChoice([p.name, ...p.aliases]);
  const history = person?.history ?? [];
  const last = history.at(-1);
  return (
    <section className="pen serial cast">
      <header className="pen-row">
        <div>
          <small>
            {t("serial.title")} · {run.title}
          </small>
          <h2>{t("cast.title")}</h2>
        </div>
        {through && (
          <button
            onClick={() => {
              if (person) choose(person);
              setQuery("");
              setMap(!map);
            }}
          >
            {t(map ? "links.profile" : "links.title")}
          </button>
        )}
        <button onClick={close}>{t("cast.back")}</button>
      </header>
      {!through ? (
        <p>{t("cast.locked")}</p>
      ) : (
        <>
          <div className="cast-dates">
            <label>
              {t("cast.through")}{" "}
              <select value={through} onChange={(e) => move(e.target.value)}>
                {dates.map((d) => (
                  <option key={d} value={d}>
                    {format(d)}
                  </option>
                ))}
              </select>
            </label>
            <button aria-label={t("cast.earlier")} disabled={index === 0} onClick={() => move(dates[index - 1])}>
              ←
            </button>
            {map && (
              <input
                className="relations-range"
                type="range"
                aria-label={t("cast.through")}
                aria-valuetext={format(through)}
                min={0}
                max={dates.length - 1}
                value={index}
                disabled={dates.length === 1}
                onChange={(e) => move(dates[+e.target.value])}
              />
            )}
            <button aria-label={t("cast.later")} disabled={index === dates.length - 1} onClick={() => move(dates[index + 1])}>
              →
            </button>
            <span>{t("cast.limit", { date: format(dates[dates.length - 1]) })}</span>
          </div>
          {error ? (
            <p role="alert">{error}</p>
          ) : !cast ? (
            <p role="status">{t("cast.loading")}</p>
          ) : map && person ? (
            <SerialConnections
              key={through + person.name}
              cast={cast}
              person={person}
              through={through}
              choose={choose}
              format={format}
            />
          ) : (
            <div className="cast-grid">
              <div className="cast-list">
                <input
                  type="search"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  aria-label={t("cast.filter")}
                  placeholder={t("cast.filter")}
                />
                <div key={through}>
                  {rows.map((p) => (
                    <button key={p.name} aria-pressed={person === p} onClick={() => choose(p)}>
                      <strong>{p.name}</strong>
                      <span>{format(p.history.at(-1)!.date)}</span>
                    </button>
                  ))}
                </div>
              </div>
              {person && last ? (
                <div className="cast-page" key={person.name + through}>
                  <div className="cast-heading">
                    <span aria-hidden="true">
                      {person.name
                        .split(" ")
                        .slice(-2)
                        .map((w) => w[0])
                        .join("")}
                    </span>
                    <div>
                      <h3>{person.name}</h3>
                      {!!person.aliases.length && (
                        <p>
                          {t("cast.aliases")} · {person.aliases.join(" · ")}
                        </p>
                      )}
                    </div>
                  </div>
                  <dl>
                    {[
                      [t("cast.first"), format(history[0].date)],
                      [t("cast.last"), format(last.date)],
                      [t("cast.issues"), history.length],
                    ].map(([label, value]) => (
                      <div key={label}>
                        <dt>{label}</dt>
                        <dd>{value}</dd>
                      </div>
                    ))}
                  </dl>
                  <div className="cast-order">
                    <h4>{t("cast.history")}</h4>
                    <button onClick={() => setOldest(!oldest)}>{t(oldest ? "cast.newest" : "cast.oldest")}</button>
                  </div>
                  <ol>
                    {(oldest ? history : [...history].reverse()).map((m) => (
                      <li key={m.date}>
                        <strong>
                          <time dateTime={m.date}>{format(m.date)}</time> · {t("serial.part", { number: m.part })}
                        </strong>
                        {m.source && <small>{m.source}</small>}
                        <blockquote>
                          {m.fragment && "… "}
                          {m.quote}
                          {m.fragment && " …"}
                        </blockquote>
                        {m.together.length > 0 && (
                          <div className="cast-links">
                            {t("cast.together")}
                            {m.together.map((name) => (
                              <button
                                key={name}
                                onClick={() => {
                                  setChoice([name]);
                                  setQuery("");
                                  document.querySelector(".cast-heading")?.scrollIntoView({ block: "nearest" });
                                }}
                              >
                                {name}
                              </button>
                            ))}
                          </div>
                        )}
                      </li>
                    ))}
                  </ol>
                </div>
              ) : (
                <p>{t(query ? "cast.noMatch" : "cast.empty")}</p>
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}
