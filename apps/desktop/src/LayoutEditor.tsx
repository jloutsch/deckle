// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, useState } from "react";
import { useT } from "./i18n";
import { applyTemplate, arrange, customize, design, emptyLayout, move, sameStory, sectionOrder, sizes, template, type Template } from "./layout";
import type { Design, EditionStory, IssueEdits, NewspaperProof, TileSize } from "./types";

const storageKey = "deckle.layout.templates.v1";
function loadTemplates(): Template[] {
  try {
    const items = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    return items.filter((p: Template) => typeof p.name === "string" && Array.isArray(p.sections) && p.sizes.every(s => sizes.includes(s)));
  } catch { return []; }
}

interface Props {
  proof: NewspaperProof;
  edits: IssueEdits;
  selection: EditionStory | null;
  select: (story: EditionStory) => void;
  save: (edits: IssueEdits) => void;
}

export default function LayoutEditor({ proof, edits, selection, select, save }: Props) {
  const t = useT();
  const [templates, setTemplates] = useState(loadTemplates);
  const [failed, setFailed] = useState(false);
  const drag = useRef<{ front: boolean; index: number } | null>(null);
  const layout = edits.layout ?? emptyLayout;
  const { front, news, stories } = proof;
  const sections = sectionOrder(proof);
  const keys = [...front, ...Object.keys(stories).filter(k => !front.includes(k))];
  const key = keys.find(k => selection && sameStory(stories[k], selection)) ?? keys[0];
  const story = stories[key];
  const item = story && design(layout, story);
  const place = front.indexOf(key);
  const title = (k: string) => design(layout, stories[k]).headline ?? stories[k].title;
  const section = (k: string) => proof.chapters.find(c => c.key === k)?.title ?? k;
  const patch = (value: Partial<Design>) => save(customize(edits, story, value));

  function store(items: Template[]) {
    try {
      localStorage.setItem(storageKey, JSON.stringify(items));
      setTemplates(items);
      setFailed(false);
    } catch { setFailed(true); }
  }

  function rows(list: string[]) {
    const isFront = list === front;
    function shift(from: number, to: number) {
      if (from === to) return;
      const order = move(list, from, to);
      if (isFront) {
        select(stories[list[from]]);
        save(arrange(edits, proof, order));
      } else save({ ...edits, layout: { ...layout, sections: order } });
    }
    return <ol className="layout-list">
      {list.map((k, i) => {
        const label = isFront ? title(k) : section(k);
        return <li key={k} draggable onDragStart={e => {
          drag.current = { front: isFront, index: i };
          e.dataTransfer.setData("text/plain", label);
        }} onDragEnd={() => { drag.current = null; }}
          onDragOver={e => { if (drag.current?.front === isFront) e.preventDefault(); }}
          onDrop={e => {
            e.preventDefault();
            if (drag.current?.front === isFront) shift(drag.current.index, i);
            drag.current = null;
          }}>
          <span aria-hidden="true">⠿</span>
          {isFront ? <button className="row-title" aria-pressed={key === k} title={label} onClick={() => select(stories[k])}>{label}</button>
            : <span className="row-title">{label}</span>}
          <button disabled={!i} aria-label={t("layout.up", { title: label })} onClick={() => shift(i, i-1)}>↑</button>
          <button disabled={i === list.length-1} aria-label={t("layout.down", { title: label })} onClick={() => shift(i, i+1)}>↓</button>
        </li>;
      })}
    </ol>;
  }

  return <div className="layout-editor">
    <h2 className="daily-h2">{t("proof.front")}</h2>
    {rows(front)}
    {story && <>
      <select className="proof-picker" value={key} aria-label={t("proof.story")} onChange={e => select(stories[e.target.value])}>
        {keys.map(k => <option value={k} key={k}>{title(k)}</option>)}
      </select>
      <form key={JSON.stringify([story, item.headline])} onSubmit={e => {
        e.preventDefault();
        const headline = String(new FormData(e.currentTarget).get("headline")).trim();
        if (headline) patch({ headline: headline === story.title ? null : headline });
      }}>
        <input required maxLength={240} name="headline" aria-label={t("layout.headline")} defaultValue={title(key)} />
        <button className="ghost">{t("edition.apply")}</button>
      </form>
      {place > 0 && <label>{t("layout.size")}
        <select value={item.size} onChange={e => save(customize(arrange(edits, proof, front), story, { size: e.target.value as TileSize }))}>
          {sizes.map(s => <option value={s} key={s}>{t(`layout.${s}`)}</option>)}
        </select>
      </label>}
      {place === 0 && proof.photos[key] > 0 && <>
        <label>{t("layout.photo")}
          <select value={item.photo ?? ""} onChange={e => patch(e.target.value === "" ? { photo: null, crop: "original" } : { photo: Number(e.target.value) })}>
            <option value="">{t("layout.auto")}</option>
            {Array.from({ length: proof.photos[key] }, (_, i) => <option key={i} value={i}>{i+1}</option>)}
          </select>
        </label>
        <label>{t("layout.crop")}
          <select value={item.crop} onChange={e => patch({ photo: item.photo ?? 0, crop: e.target.value as Design["crop"] })}>
            {(["original","wide","square"] as const).map(c => <option key={c} value={c}>{t(`layout.${c}`)}</option>)}
          </select>
        </label>
      </>}
      {story.section !== "reading" && news.length > 0 && <label>{t("proof.section")}
        <select value={item.section ?? story.section} onChange={e => patch({ section: e.target.value })}>
          {Array.from(new Set([story.section, ...news])).map(k => <option value={k} key={k}>{section(k)}</option>)}
        </select>
      </label>}
      <div className="layout-actions">
        {(place !== 0 || !edits.lead) && <button className="ghost" onClick={() => save({ ...edits, lead: story })}>
          {t(place === 0 ? "edition.keep" : "edition.promote")}
        </button>}
        <button className="link" onClick={() => save({ ...edits, omitted: [...edits.omitted, story],
          lead: edits.lead && sameStory(edits.lead, story) ? null : edits.lead })}>{t("edition.omit")}</button>
      </div>
    </>}
    {sections.length > 1 && <details><summary>{t("layout.sections")}</summary>{rows(sections)}</details>}
    <details>
      <summary>{t("layout.templates")}</summary>
      <p className="small muted">{t("layout.reuse")}</p>
      {templates.map(p => <div key={p.name} className="layout-actions">
        <button className="link" onClick={() => save(applyTemplate(edits, proof, p))}>{p.name}</button>
        <button className="ghost" onClick={() => store(templates.filter(x => x !== p))}>{t("layout.remove")}</button>
      </div>)}
      <form onSubmit={e => {
        e.preventDefault();
        const name = String(new FormData(e.currentTarget).get("name")).trim();
        if (!name) return;
        store([...templates.filter(p => p.name !== name), template(name, proof, layout)]);
        e.currentTarget.reset();
      }}>
        <input required name="name" maxLength={50} placeholder={t("layout.name")} aria-label={t("layout.name")} />
        <button className="ghost">{t("layout.save")}</button>
      </form>
      {failed && <p role="alert">{t("layout.failed")}</p>}
    </details>
  </div>;
}
