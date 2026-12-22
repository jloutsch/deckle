// SPDX-License-Identifier: GPL-3.0-or-later
import { Fragment, useMemo, useRef, useState } from "react";
import { useI18n } from "./i18n";
import { placePhotos, shapes, widths } from "./photos";
import type { PaperDesign, PenPhoto } from "./types";

export function Picture({ photo, mono, measure }: { photo: PenPhoto; mono: boolean; measure?: (ratio: number) => void }) {
  return <img onLoad={e => measure?.(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)}
    className="photo-print" src={"data:image/jpeg;base64," + photo.jpeg} alt={photo.alt}
    style={{ aspectRatio: shapes[photo.shape], objectPosition: photo.x + "% " + photo.y + "%", filter: mono ? "grayscale(1)" : undefined }} />;
}

// Only split the sanitized Markdown at top-level paragraph boundaries, as in the printer.
export function Illustrated({ html, photos, design, mono }: {
  html: string; photos: PenPhoto[]; design: PaperDesign; mono: boolean;
}) {
  const blocks = useMemo(() => {
    if (!photos.length) return [html];
    const children = Array.from(new DOMParser().parseFromString(html, "text/html").body.children);
    const ends = children.flatMap((el, i) => el.tagName === "P" ? [i + 1] : []);
    const starts = placePhotos(photos.length, ends.length).map((p, i) => i ? ends[p - 1] ?? children.length : 0);
    return starts.map((start, i) => children.slice(start, starts[i + 1]).map(el => el.outerHTML).join(""));
  }, [html, photos.length]);
  return blocks.map((block, i) => {
    const p = photos[i];
    return <Fragment key={i}>
      {p && <figure style={{ width: widths[p.width ?? design.photo_width ?? "full"] }}>
        <Picture photo={p} mono={mono} />
        <figcaption>{[p.caption, p.credit].filter(Boolean).join(" · ")}</figcaption>
      </figure>}
      <div dangerouslySetInnerHTML={{ __html: block }} />
    </Fragment>;
  });
}

interface Props {
  photos: PenPhoto[];
  index: number;
  select: (n: number) => void;
  change: (photos: PenPhoto[]) => void;
  add: (files: File[]) => void;
  mono: boolean;
  toggle: () => void;
  hidden: boolean;
}

export function PhotoDesk({ photos, index, select, change, add, mono, toggle, hidden }: Props) {
  const { t } = useI18n();
  const picker = useRef<HTMLInputElement>(null);
  const photo = photos[index];
  const [ratio, setRatio] = useState(1);
  const target = photo?.shape === "wide" ? 16/9 : photo?.shape === "portrait" ? 4/5 : 1;
  const axis = ratio > target ? "x" : "y";
  const update = (data: Partial<PenPhoto>) => change(photos.map((p, i) => i === index ? { ...p, ...data } : p));
  function move(to: number) {
    const next = [...photos];
    next.splice(index, 1);
    next.splice(to, 0, photo);
    change(next);
    select(to);
  }
  return <div className="photo-desk">
    <input ref={picker} type="file" accept="image/jpeg,image/png,image/webp" multiple hidden
      onChange={e => { add(Array.from(e.target.files ?? [])); e.target.value = ""; }} />
    <div className="pen-row">
      <strong>{t("photo.title")} · {photos.length}/3</strong>
      <div className="seg">
        <button className={mono ? "" : "on"} aria-pressed={!mono} onClick={() => mono && toggle()}>{t("photo.color")}</button>
        <button className={mono ? "on" : ""} aria-pressed={mono} onClick={() => !mono && toggle()}>{t("photo.gray")}</button>
      </div>
    </div>
    {hidden && <p role="status">{t("photo.hidden")}</p>}
    <div className="photo-strip">
      {photos.map((p, i) => <button key={i} aria-pressed={i === index} onClick={() => select(i)}>
        <Picture photo={p} mono={mono} /><span>{i ? i + 1 : t("photo.lead")}</span>
      </button>)}
      {photos.length < 3 && <button className="photo-add" onClick={() => picker.current?.click()}>＋ {t("photo.add")}</button>}
    </div>
    {!photo ? <p>{t("photo.hint")}</p> : <>
      <div className="photo-mat"><Picture measure={setRatio} photo={photo} mono={mono} /></div>
      <div className="photo-select">
        <label>{t("photo.crop")}
          <select value={photo.shape} onChange={e => update({ shape: e.target.value as PenPhoto["shape"] })}>
            {(["original","wide","square","portrait"] as const).map(k => <option key={k} value={k}>{t(`photo.${k}`)}</option>)}
          </select>
        </label>
        <label>{t("photo.width")}
          <select value={photo.width ?? ""} onChange={e => update({ width: (e.target.value || null) as PenPhoto["width"] })}>
            <option value="">{t("studio.title")}</option>
            {(["full","column","inset"] as const).map(k => <option key={k} value={k}>{t(`photo.${k}`)}</option>)}
          </select>
        </label>
      </div>
      {photo.shape !== "original" && ratio !== target && <label>{t(`photo.${axis}`)}
        <input type="range" min="0" max="100" value={photo[axis]} onChange={e => update({ [axis]: Number(e.target.value) })}/>
      </label>}
      {(["caption","credit","alt"] as const).map(k => <label key={k}>{t(`photo.${k}`)}
        <input value={photo[k]} maxLength={500} onChange={e => update({ [k]: e.target.value })}/>
      </label>)}
      <div className="pen-row">
        <button disabled={!index} onClick={() => move(index - 1)}>{t("photo.earlier")}</button>
        <button disabled={index === photos.length - 1} onClick={() => move(index + 1)}>{t("photo.later")}</button>
        <button onClick={() => { change(photos.filter((_, i) => i !== index)); select(Math.max(0, index - 1)); }}>{t("photo.remove")}</button>
      </div>
    </>}
  </div>;
}
