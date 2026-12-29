// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { useI18n } from "./i18n";
import type { Profile } from "./SerialProfiles";
import { connections, neighbourhood, type Edge } from "./castGraph";
import "./connections.css";

type Props = { cast: Profile[]; person: Profile; choose: (p: Profile) => void; through: string; format: (d: string) => string };

export function SerialConnections({ cast, person, choose, through, format }: Props) {
  const { t } = useI18n();
  const [page, setPage] = useState(0);
  const [selected, select] = useState(0);
  const edges = connections(cast);
  const { names, visible, shared, pages, total } = neighbourhood(edges, person.name, through, page);
  const links = [...visible, ...shared];
  const edge = links[selected];
  const focus = (name: string) => choose(cast.find((p) => p.name === name)!);
  const move = (n: number) => {
    setPage(n);
    select(0);
  };
  const label = (e: Edge) => e.a + " ↔ " + e.b;
  const points = new Map([[person.name, [50, 50]]]);
  names.forEach((name, i) => {
    const angle = (names.length < 3 ? 0 : -Math.PI / 2) + (i * Math.PI * 2) / names.length;
    points.set(name, [50 + 35 * Math.cos(angle), 50 + 36 * Math.sin(angle)]);
  });
  return (
    <>
      <div className="relations-bar">
        <select aria-label={t("cast.filter")} value={person.name} onChange={(e) => focus(e.target.value)}>
          {cast.map((p) => (
            <option key={p.name}>{p.name}</option>
          ))}
        </select>
        <span>
          {t("links.circle", { count: total })} · {t("links.book", { count: edges.length })}
        </span>
        {pages > 1 && (
          <div>
            <button aria-label={t("links.prev")} disabled={page === 0} onClick={() => move(page - 1)}>
              ←
            </button>{" "}
            {page + 1} / {pages}{" "}
            <button aria-label={t("links.next")} disabled={page + 1 === pages} onClick={() => move(page + 1)}>
              →
            </button>
          </div>
        )}
      </div>
      <div className="relations">
        <div>
          <div className="relations-chart" role="group" aria-label={t("links.title")}>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
              {[18, 36, 45].map((r) => (
                <circle key={r} cx="50" cy="50" r={r} />
              ))}
              {links.map((link, i) => {
                const [x, y] = points.get(link.a)!;
                const [u, v] = points.get(link.b)!;
                // Bend secondary lines so they cannot hide a spoke across the centre.
                const curve = i < visible.length ? "" : `Q${(x + u) / 2 - (v - y) * 0.32} ${(y + v) / 2 + (u - x) * 0.32} `;
                const d = `M${x} ${y} ${curve}${u} ${v}`;
                return (
                  <g key={i} onClick={() => select(i)}>
                    <path
                      d={d}
                      className={i === selected ? "chosen" : i < visible.length ? "spoke" : "shared"}
                      strokeWidth={1.4 + Math.min(link.history.length, 7) * 0.55}
                    />
                    <path d={d} className="hit" strokeWidth={14} />
                  </g>
                );
              })}
            </svg>
            {Array.from(points, ([name, [x, y]]) => (
              <button
                key={name}
                className="relation-node"
                aria-pressed={name === person.name}
                onClick={() => focus(name)}
                style={{ left: x + "%", top: y + "%" }}
              >
                <span aria-hidden="true">
                  {name
                    .replace(/^(Miss|Mrs?\.|Dr\.|Professor|Lord|Count|Lady|Sir|Madam) /, "")
                    .split(" ")
                    .slice(-2)
                    .map((n) => n[0])
                    .join("")}
                </span>
                <strong>{name}</strong>
              </button>
            ))}
            {visible.map((e, i) => {
              const [x, y] = points.get(names[i])!;
              return (
                <button
                  key={i}
                  aria-pressed={selected === i}
                  className="relation-count"
                  title={label(e)}
                  aria-label={label(e)}
                  onClick={() => select(i)}
                  style={{ left: 50 + (x - 50) * 0.52 + "%", top: 50 + (y - 50) * 0.52 + "%" }}
                >
                  {e.history.length}
                </button>
              );
            })}
          </div>
          <p className="relations-note">{t("links.note")}</p>
        </div>
        <div className="relations-detail">
          {!edge ? (
            <>
              <h3>{person.name}</h3>
              <p>{t("links.none")}</p>
            </>
          ) : (
            <>
              <h3>{t("cast.together")}</h3>
              <div className="relations-pairs">
                {links.map((e, i) => (
                  <button key={i} aria-pressed={i === selected} onClick={() => select(i)}>
                    {i < visible.length ? names[i] : label(e)} · {e.history.length}
                    {e.history[0].date === through ? " · " + t("links.new") : ""}
                  </button>
                ))}
              </div>
              <div key={selected + ":" + page} className="relations-citations">
                <div className="relations-names">
                  <button onClick={() => focus(edge.a)}>{edge.a}</button> ↔{" "}
                  <button onClick={() => focus(edge.b)}>{edge.b}</button>
                </div>
                <small>
                  {t("links.since")} · {format(edge.history[0].date)}
                </small>
                {[...edge.history].reverse().map((c) => (
                  <div key={c.date}>
                    <strong>
                      {format(c.date)} · {t("serial.part", { number: c.part })}
                    </strong>
                    {c.source && <small>{c.source}</small>}
                    <blockquote>{c.quote}</blockquote>
                  </div>
                ))}
              </div>
            </>
          )}
        </div>
      </div>
    </>
  );
}
