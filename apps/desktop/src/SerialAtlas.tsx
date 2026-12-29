// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { useI18n } from "./i18n";
import type { Run } from "./serialPlan";
import { entries, frame, labels, mentions, project, type Event, type Place } from "./serialMap";
import terrain from "./serialLand.json";
import "./atlas.css";

type Props = { paper: string | null; run: Run; format: (date: string) => string; close: () => void };
export default function SerialAtlas({ paper, run, format, close }: Props) {
  const { t } = useI18n();
  const dates = Array.from(
    new Set(run.parts.filter((p) => run.read_through && p.date <= run.read_through && p.date <= run.today).map((p) => p.date)),
  );
  const [index, move] = useState(dates.length - 1);
  const through = dates[index];
  return (
    <section className="pen serial atlas">
      <header className="pen-row">
        <div>
          <small>
            {t("serial.title")} · {run.title}
          </small>
          <h2>{t("atlas.title")}</h2>
        </div>
        <button onClick={close}>{t("cast.back")}</button>
      </header>
      {!through ? (
        <p>{t("atlas.locked")}</p>
      ) : (
        <>
          <div className="cast-dates">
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
            <span>{t("cast.limit", { date: format(dates[dates.length - 1]) })}</span>
          </div>
          <Issue key={through} paper={paper} through={through} revision={run.revision} format={format} />
        </>
      )}
    </section>
  );
}

function Issue({ paper, revision, through, format }: Pick<Props, "paper" | "format"> & { revision: number; through: string }) {
  const { t } = useI18n();
  const [events, setEvents] = useState<Event[]>();
  const [error, setError] = useState("");
  const [name, setName] = useState("");
  const [query, search] = useState("");
  useEffect(() => {
    let live = true;
    const timer = setTimeout(
      () =>
        api.serialAtlas(paper, revision, through).then(
          (rows) => {
            if (live) setEvents(rows);
          },
          (err) => {
            if (live) setError(String(err));
          },
        ),
      65,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [paper, revision, through]);
  if (error) return <p role="alert">{error}</p>;
  if (!events) return <p role="status">{t("cast.loading")}</p>;
  const places = mentions(events);
  const earlier = new Set(events.filter((e) => e.date !== through).flatMap((e) => e.places.map((p) => p.name)));
  const added = places.filter((p) => !earlier.has(p.name));
  const rows = entries(events, name, query);
  const choose = (value: string) => {
    setName(value);
    search("");
  };
  return (
    <div className="atlas-grid">
      <div>
        <div className="atlas-bar">
          <h3>
            {t("atlas.places")} <small>{places.length}</small>
          </h3>
          <select aria-label={t("atlas.places")} value={name} onChange={(e) => choose(e.target.value)}>
            <option value="">{t("atlas.all")}</option>
            {places.map((p) => (
              <option key={p.name}>{p.name}</option>
            ))}
          </select>
        </div>
        {places.length ? <Chart places={places} name={name} choose={choose} /> : <p>{t("atlas.empty")}</p>}
        {added.length > 0 && (
          <div className="atlas-new">
            {t("atlas.new")}{" "}
            {added.map((p) => (
              <button key={p.name} aria-pressed={p.name === name} onClick={() => choose(p.name === name ? "" : p.name)}>
                {p.name}
              </button>
            ))}
          </div>
        )}
        <p className="atlas-note">{t("atlas.note")}</p>
      </div>
      <div>
        <div className="atlas-bar">
          <h3>
            {t("atlas.timeline")} <small>{rows.length}</small>
          </h3>
          <input
            type="search"
            value={query}
            onChange={(e) => search(e.target.value)}
            aria-label={t("atlas.search")}
            placeholder={t("atlas.search")}
          />
        </div>
        <ol key={name + ":" + query} className="atlas-log">
          {rows.length === 0 && <li>{t("atlas.none")}</li>}
          {rows.map((e, i) => {
            const pin = e.places.find((p) => p.name === name);
            const quote = pin?.quote ?? e.quote;
            const pos = pin ? quote.indexOf(name) : -1;
            return (
              <li key={e.part}>
                {rows[i - 1]?.date !== e.date && <time dateTime={e.date}>{format(e.date)}</time>}
                <small>
                  {t("serial.part", { number: e.part })} · {e.source || e.heading}
                </small>
                <blockquote>
                  {pos < 0 ? (
                    quote
                  ) : (
                    <>
                      {quote.slice(0, pos)}
                      <mark>{name}</mark>
                      {quote.slice(pos + name.length)}
                    </>
                  )}
                  {!/[.!?”]$/.test(quote) && "…"}
                </blockquote>
                {e.places.map((p) => (
                  <button key={p.name} aria-pressed={p.name === name} onClick={() => choose(p.name === name ? "" : p.name)}>
                    {p.name}
                  </button>
                ))}
              </li>
            );
          })}
        </ol>
      </div>
    </div>
  );
}

function Chart({ places, name, choose }: { places: Place[]; name: string; choose: (n: string) => void }) {
  const { t } = useI18n();
  const container = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number } | null>(null);
  const [[w, h], resize] = useState([550, 460]);
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => resize([entry.contentRect.width, entry.contentRect.height]));
    observer.observe(container.current!);
    return () => observer.disconnect();
  }, []);
  const fit = frame(places, Math.max(150, w), h);
  const [offset, pan] = useState({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1);
  useEffect(() => pan({ x: 0, y: 0 }), [name]);
  const scale = fit.scale * zoom;
  const center = places.find((p) => p.name === name);
  const focus = center && zoom > 1 ? project(center) : fit;
  const left = focus.x + offset.x - w / scale / 2,
    top = focus.y + offset.y - h / scale / 2;
  const reset = () => {
    pan({ x: 0, y: 0 });
    setZoom(1);
  };
  const shift = (x: number, y: number) => pan((o) => ({ x: o.x + x / scale, y: o.y + y / scale }));
  const points = places
    .map((p) => ({ name: p.name, x: (p.lon - left) * scale, y: (project(p).y - top) * scale }))
    .sort((a, b) => Number(b.name === name) - Number(a.name === name));
  const captions = labels(points, w, h);
  return (
    <div
      ref={container}
      className="atlas-map"
      tabIndex={0}
      role="group"
      aria-label={t("atlas.pan")}
      onKeyDown={(e) => {
        const directions: Record<string, [number, number]> = {
          ArrowLeft: [-50, 0],
          ArrowRight: [50, 0],
          ArrowUp: [0, -50],
          ArrowDown: [0, 50],
        };
        if (Object.hasOwn(directions, e.key)) {
          e.preventDefault();
          shift(...directions[e.key]);
        }
      }}
      onPointerDown={(e) => {
        if (e.target !== e.currentTarget) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, y: e.clientY };
      }}
      onLostPointerCapture={() => (drag.current = null)}
      onPointerMove={(e) => {
        if (!drag.current) return;
        shift(drag.current.x - e.clientX, drag.current.y - e.clientY);
        drag.current = { x: e.clientX, y: e.clientY };
      }}
    >
      <svg
        aria-hidden="true"
        width="100%"
        height="100%"
        viewBox={[left, top, w / scale, h / scale].join(" ")}
        preserveAspectRatio="none"
      >
        <path
          d={terrain.land}
          fill="#eee7cd"
          fillRule="evenodd"
          stroke="#779a94"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
        <path d={terrain.water} fill="none" stroke="#90b8b8" strokeWidth="1" vectorEffect="non-scaling-stroke" />
      </svg>
      <div className="atlas-north" aria-hidden="true">
        N<div>✧</div>
      </div>
      {points.map(
        ({ name: n, x, y }, i) =>
          x >= 0 &&
          x <= w &&
          y >= 0 &&
          y <= h && (
            <button
              key={n}
              aria-label={n}
              title={n}
              aria-pressed={name === n}
              className="atlas-pin"
              style={{ left: x - 9, top: y - 9 }}
              onClick={() => {
                choose(n === name ? "" : n);
              }}
            >
              {captions[i] && <span style={{ ...captions[i], left: captions[i].left + 9, top: captions[i].top + 9 }}>{n}</span>}
            </button>
          ),
      )}
      <div className="atlas-tools">
        <button aria-label={t("atlas.in")} title={t("atlas.in")} disabled={zoom >= 32} onClick={() => setZoom(zoom * 2)}>
          +
        </button>
        <button aria-label={t("atlas.out")} title={t("atlas.out")} disabled={zoom <= 1} onClick={() => setZoom(zoom / 2)}>
          −
        </button>
        <button aria-label={t("atlas.reset")} title={t("atlas.reset")} onClick={reset}>
          ⌖
        </button>
      </div>
    </div>
  );
}
