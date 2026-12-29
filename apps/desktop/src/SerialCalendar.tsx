// SPDX-License-Identifier: GPL-3.0-or-later
import { DATE_LOCALE, useI18n } from "./i18n";
import { calendarMonths } from "./serialPlan";

export function SerialCalendar({ dates, selected, onPick }: { dates: string[]; selected: number; onPick: (i: number) => void }) {
  const { t, locale } = useI18n();
  const months = calendarMonths(dates);
  const lang = DATE_LOCALE[locale];
  const label = new Intl.DateTimeFormat(lang, { month: "long", year: "numeric" });
  const weekday = new Intl.DateTimeFormat(lang, { weekday: "narrow" });
  const full = new Intl.DateTimeFormat(lang, { dateStyle: "long" });
  const format = (d: string) => full.format(new Date(d + "T12:00:00"));
  return (
    <details className="serial-calendar">
      <summary>
        {t("serial.timeline")} · {format(dates[0])} — {format(dates[dates.length - 1])} ·{" "}
        {t("serial.issues", { count: new Set(dates).size })}
      </summary>
      <div className="serial-months">
        {Array.from(months, ([key, days]) => {
          const [year, month] = key.split("-").map(Number);
          const start = new Date(year, month - 1, 1, 12);
          const length = new Date(year, month, 0, 12).getDate();
          return (
            <section key={key}>
              <h4>{label.format(start)}</h4>
              <div>
                {Array.from({ length: 7 }, (_, i) => (
                  <small key={i}>{weekday.format(new Date(2024, 0, 1 + i))}</small>
                ))}
                {Array.from({ length }, (_, i) => {
                  const day = i + 1;
                  const entries = days.get(day);
                  const style = i === 0 ? { gridColumnStart: ((start.getDay() + 6) % 7) + 1 } : undefined;
                  if (!entries)
                    return (
                      <span key={day} style={style}>
                        {day}
                      </span>
                    );
                  const title =
                    format(dates[entries[0]]) +
                    " · " +
                    entries.map((index) => t("serial.part", { number: index + 1 })).join(", ");
                  return (
                    <button
                      type="button"
                      key={day}
                      style={style}
                      title={title}
                      aria-label={title}
                      aria-pressed={entries.includes(selected)}
                      onClick={() => onPick(entries[(entries.indexOf(selected) + 1) % entries.length])}
                    >
                      {day}
                      {entries.length > 1 && <sup>•</sup>}
                    </button>
                  );
                })}
              </div>
            </section>
          );
        })}
      </div>
      <p>{t("serial.calendarHelp")}</p>
    </details>
  );
}
