// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { useI18n } from "./i18n";
import { previousWeek, releasedIssues, type CatchRange, type Run } from "./serialPlan";

type Props = {
  run: Run;
  preview: (index: number) => void;
  format: (date: string) => string;
  save: (range: CatchRange) => Promise<boolean>;
  bookmark: (date: string | null) => Promise<boolean>;
};

export function SerialCatchUp({ run, format, save, bookmark, preview }: Props) {
  const { t } = useI18n();
  const issues = releasedIssues(run.parts, run.today);
  const latest = issues.at(-1)?.date ?? "";
  const [after, setAfter] = useState(run.read_through ?? previousWeek(issues));
  const [until, setUntil] = useState(latest);
  const [saved, setSaved] = useState(false);
  const chosen = issues.filter((d) => d.date > after && d.date <= until);
  const first = chosen[0],
    last = chosen.at(-1);
  const minutes = chosen.reduce((sum, d) => sum + d.minutes, 0);
  const span = first && last ? { first: first.date, last: last.date } : undefined;
  const week = span && Date.parse(span.last) - Date.parse(span.first) === 6 * 86400000;
  const savedPlace = run.read_through ?? "";
  const previewAfter = (date: string) => {
    const next = issues.find((d) => d.date > date);
    if (next) preview(next.first - 1);
  };
  const options = (from: string) =>
    issues
      .filter((d) => d.date > from)
      .map((d) => (
        <option key={d.date} value={d.date}>
          {format(d.date)}
        </option>
      ));
  return (
    <details
      className="serial-catch"
      onToggle={(e) => {
        if (e.currentTarget.open) previewAfter(after);
      }}
    >
      <summary>
        {t("serial.catch")}{" "}
        <span>
          {!latest
            ? t("serial.unreleased")
            : savedPlace === latest
              ? t("serial.caught")
              : savedPlace
                ? t("serial.place", { date: format(savedPlace) })
                : t("serial.noPlace")}
        </span>
      </summary>
      {latest && (
        <>
          <div className="serial-form">
            <label>
              {t("serial.after")}
              <select
                value={after}
                onChange={(e) => {
                  setSaved(false);
                  setAfter(e.target.value);
                  previewAfter(e.target.value);
                  if (e.target.value >= until) setUntil(latest);
                }}
              >
                <option value="">{t("serial.begin")}</option>
                {options("")}
              </select>
            </label>
            <button
              disabled={savedPlace === after}
              onClick={async () => {
                if (await bookmark(after || null)) {
                  setSaved(false);
                  previewAfter(after);
                }
              }}
            >
              {after ? t("serial.remember") : t("serial.clearPlace")}
            </button>
            <label>
              {t("serial.until")}
              <select
                value={until}
                disabled={after === latest}
                onChange={(e) => {
                  setSaved(false);
                  setUntil(e.target.value);
                }}
              >
                {after === latest ? <option value={latest}>{format(latest)}</option> : options(after)}
              </select>
            </label>
            <button
              onClick={() => {
                setAfter(previousWeek(issues));
                previewAfter(previousWeek(issues));
                setUntil(latest);
                setSaved(false);
              }}
            >
              {t("serial.week")}
            </button>
          </div>
          {span && last ? (
            <div className="serial-bundle">
              <section>
                <small>{t(week ? "serial.weekTitle" : "serial.catch")}</small>
                <h3>{run.title}</h3>
                <strong>
                  {format(span.first)}
                  {span.last !== span.first && " – " + format(span.last)}
                </strong>
                <p>{t("serial.totals", { issues: chosen.length, parts: last.last - first.first + 1, minutes })}</p>
                <button className="primary" onClick={async () => setSaved(await save(span))}>
                  {t("serial.download")}
                </button>
                {saved && <p role="status">{t("serial.downloaded")}</p>}
                <button
                  disabled={savedPlace >= until}
                  onClick={async () => {
                    if (await bookmark(until)) {
                      setAfter(until);
                      setUntil(latest);
                      setSaved(false);
                    }
                  }}
                >
                  {t("serial.mark", { date: format(until) })}
                </button>
              </section>
              <ol>
                {chosen.map((d) => (
                  <li key={d.date}>
                    <time dateTime={d.date}>{format(d.date)}</time>
                    <span>
                      {d.first === d.last
                        ? t("serial.part", { number: d.first })
                        : t("serial.partRange", { first: d.first, last: d.last })}
                    </span>
                    <span>{d.minutes} min</span>
                  </li>
                ))}
              </ol>
            </div>
          ) : (
            <p role="status">{savedPlace === latest ? t("serial.place", { date: format(latest) }) : t("serial.noMore")}</p>
          )}
        </>
      )}
    </details>
  );
}
