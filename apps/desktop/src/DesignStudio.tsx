// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useId, useState } from "react";
import { api } from "./api";
import { family, fields, matches, names, options, presets, styleFor } from "./design";
import { useT } from "./i18n";
import LivePreview from "./LivePreview";
import { loadMastheadFonts } from "./mastheadFonts";
import { FACES } from "./mastheadView";
import type { Change } from "./SectionsTab";
import type { DailyConfig, NextPaper, PaperDesign } from "./types";
import "./studio.css";

interface Props {
  draft: DailyConfig;
  next: NextPaper | null;
  paper: string | null;
  change: Change;
  saving: boolean;
  disabled: boolean;
}

const noop = () => {};

// A small two-ink landscape for the offline type specimen. No stock images or remote requests.
function Landscape() {
  const id = useId();
  return <svg className="studio-landscape" viewBox="0 0 700 164" aria-hidden="true">
    <defs>
      <pattern id={id} width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(28)">
        <path d="M0 0V3" stroke="#102f33" strokeWidth="1.3" />
      </pattern>
      <path id={id+"pine"} d="M0 0l-4 14 2-1-5 12 4-2-7 15 6-2-9 15 11-2v8h4v-8l11 2-9-15 6 2-7-15 4 2-5-12 2 1Z" />
    </defs>
    <path fill="#f6e7c9" d="M0 0H700V164H0Z" />
    <circle cx="490" cy="67" r="50" fill="#d77e49" />
    <path fill="#b6bcaa" d="M0 61L95 41 165 74 245 59 290 75 375 41 440 69 529 85 614 54 700 73V164H0Z" />
    <path fill="#688d88" d="M0 95L60 59 102 72 178 33 236 76 274 65 400 107 493 87 544 91 626 62 700 48V164H0Z" />
    <path fill={`url(#${id})`} d="M0 95L60 59 102 72 178 33 236 76 274 65 400 107 493 87 544 91 626 62 700 48V164H0Z" />
    <path fill="#254f50" d="M0 74Q130 72 220 104T408 112L595 84 700 54V164H0Z" />
    <path fill="#eee3c7" d="M425 111L325 122Q301 125 385 130T458 164H255Q398 148 333 139T303 120Z" />
    <g fill="#102f33">
      {Array.from({ length: 48 }, (_, i) => {
        const x = i < 22 ? i * 11 : 465 + (i - 22) * 10;
        const scale = .34 + Math.abs(333-x) / 390 * (.7 + Math.cos(i * 7.85) * .55);
        return <use key={i} href={"#"+id+"pine"} transform={`translate(${x} ${155-51*scale}) scale(${scale})`} />;
      })}
      <path d="M0 127L220 151 292 164H0ZM415 164L700 125V164Z" />
    </g>
  </svg>;
}

function Specimen({ draft, style, sunday }: { draft: DailyConfig; style: PaperDesign; sunday: boolean }) {
  const t = useT();
  const columns = draft.large_print && style.columns === "three" ? "two" : style.columns;
  return <div className="studio-mat">
    <article className="studio-page" data-density={draft.large_print && style.density === "compact" ? "regular" : style.density}
      data-type={style.typography} data-rules={style.rules} data-large={!!draft.large_print} data-photo={style.pictures} data-width={style.photo_width}>
      <header>
        <span>{draft.place}</span><span>{t(sunday ? "studio.sunday" : "studio.regular")}</span>
      </header>
      <div className="studio-name" style={{ fontFamily: family(style.face ?? draft.masthead) }}>{draft.title}</div>
      <h2>{t("studio.headline")}</h2>
      {style.pictures !== "none" && draft.photos && <Landscape />}
      <p className="studio-intro" data-opening={style.opening}>{t("studio.deck")}</p>
      {style.quotes !== "off" && <blockquote className="studio-pull" data-quotes={style.quotes}>
        {t("studio.quotation")}
      </blockquote>}
      <div aria-hidden="true" className="studio-divider" data-separator={style.separator}>
        {style.separator === "ornament" && "•  •  •"}
      </div>
      <div className="studio-stories" data-columns={columns}>
        {(["town", "arts", "sport"] as const).map(k => <div key={k}>
          <span>{t(`studio.${k}`)}</span>
          <h3>{t(`studio.${k}Story`)}</h3>
        </div>)}
      </div>
    </article>
  </div>;
}

export default function DesignStudio({ draft, next, paper, change, saving, disabled }: Props) {
  const t = useT();
  const [sunday, setSunday] = useState(false);
  const [live, setLive] = useState(false);
  const [missing, setMissing] = useState<string[]>([]);
  useEffect(loadMastheadFonts, []);
  useEffect(() => {
    let active = true;
    api.mastheadMissing(draft.title).then(keys => { if (active) setMissing(keys); }).catch(noop);
    return () => { active = false; };
  }, [draft.title]);
  const style = styleFor(draft, sunday);
  const inherited = sunday && !draft.sunday_design;
  const field = sunday ? "sunday_design" : "design";
  const save = (value?: PaperDesign) => change(c => ({ ...c, [field]: value }));
  const choose = (value: PaperDesign) => save(value.face && missing.includes(value.face) ? { ...value, face: undefined } : value);
  const showLive = live && next && !next.locked;
  return <section className="studio">
    <header className="studio-heading">
      <h1>{t("studio.title")}</h1>
      <div className="proof-mode seg">
        <button className={!sunday ? "on" : ""} aria-pressed={!sunday} onClick={() => setSunday(false)}>{t("studio.regular")}</button>
        <button className={sunday ? "on" : ""} aria-pressed={sunday} onClick={() => setSunday(true)}>{t("studio.sunday")}</button>
      </div>
    </header>
    <fieldset className="studio-presets" disabled={disabled} aria-label={t("studio.presets")}>
      {names.map(name => {
        const p = presets[name];
        const active = matches(style, p);
        return <button key={name} aria-pressed={active} onClick={() => choose(p)}>
          <span style={{ fontFamily: family(p.face) }}>{t(`studio.${name}`)}</span>
          <small>{t(`studio.${name}Note`)}</small>
        </button>;
      })}
    </fieldset>
    <div className="studio-work">
      <div className="studio-preview">
        <div className="studio-toolbar">
          <div className="proof-mode seg">
            <button className={!showLive ? "on" : ""} aria-pressed={!showLive} onClick={() => setLive(false)}>{t("studio.sample")}</button>
            <button className={showLive ? "on" : ""} aria-pressed={!!showLive} disabled={!next || next.locked}
              onClick={() => setLive(true)}>{t("proof.live")}</button>
          </div>
          {showLive && <span className="small muted">{t("studio.proof", {date: next.date})}</span>}
        </div>
        {showLive ? <LivePreview key={next.date} paper={paper} next={next} studio={style} face={family(draft.masthead)}
          disabled={disabled} onSelect={noop} onProof={noop} onEdit={noop} />
          : <Specimen draft={draft} style={style} sunday={sunday} />}
      </div>
      <fieldset className="studio-settings" disabled={disabled}>
        <div className="studio-heading">
          <h2 className="daily-h2">{t("studio.settings")}</h2>
          <button className="link" disabled={!draft[field]} onClick={() => save()}>{t(sunday ? "studio.follow" : "studio.reset")}</button>
        </div>
        <p className="small muted" role="status">{t(saving ? "studio.saving" : inherited ? "studio.inherited" : sunday ? "studio.separate" : "studio.autosave")}</p>
        <label>{t("studio.face")}
          <select value={style.face ?? ""} onChange={e => save({ ...style, face: e.target.value || undefined })}>
            <option value="">{t("studio.paperFace")}</option>
            {FACES.map(f => <option value={f.key} disabled={missing.includes(f.key)} key={f.key}>{f.label}</option>)}
          </select>
        </label>
        {fields.map(k => <div key={k} className="studio-option" role="group" aria-label={t(`studio.${k}`)}>
          {k === "opening" && <h3>{t("studio.composition")}</h3>}
          <span>{t(`studio.${k}`)}</span>
          <div className="seg">
            {options[k].map(v => <button key={v} aria-pressed={style[k] === v} className={style[k] === v ? "on" : ""}
              onClick={() => save({ ...style, [k]: v })}>{t(v === "regular" ? "studio.regularDensity" : `studio.${v}`)}</button>)}
          </div>
        </div>)}
        <div className="studio-option" role="group" aria-label={t("photo.default")}>
          <span>{t("photo.default")}</span>
          <div className="seg">
            {(["full", "column", "inset"] as const).map(width => {
              const active = (style.photo_width ?? "full") === width;
              return <button key={width} aria-pressed={active} className={active ? "on" : ""}
                onClick={() => save({ ...style, photo_width: width })}>{t(`photo.${width}`)}</button>;
            })}
          </div>
        </div>
        {style.opening === "dropcap" && <p className="small muted">{t("studio.raised")}</p>}
        {draft.large_print && <p className="small muted">{t("studio.large")}</p>}
        {!draft.photos && <p className="small muted">{t("studio.noPhoto")}</p>}
        {next?.locked && <p className="small">{t("studio.locked")}</p>}
      </fieldset>
    </div>
  </section>;
}
