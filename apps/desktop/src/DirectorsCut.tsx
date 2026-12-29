// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from "react";
import { api } from "./api";
import { gothic, preset, restore, type Design, type Proof } from "./cutDesign";
import { useI18n } from "./i18n";
import { platform } from "./platform";
import "./directorsCut.css";

const key = "deckle.press.v1";
const pages = ["binding", "leaf", "chapter"] as const;

function Page({ title, body, css = "" }: { title: string; body: string; css?: string }) {
  const policy = "default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'";
  return <iframe title={title} sandbox="" srcDoc={`<!doctype html><meta http-equiv="Content-Security-Policy" content="${policy}">
    <style>body{margin:9%;color:#241c14;background:#fffdf7}h2{text-align:center}p{text-align:justify}${css}</style>${body}`} />;
}

export default function DirectorsCut({ path, title }: { path: string; title: string }) {
  const { t } = useI18n();
  const [design, set] = useState(() => {
    try { return restore(localStorage.getItem(key)); } catch { return gothic; }
  });
  const [page, select] = useState<typeof pages[number]>("binding");
  const [result, show] = useState<{ proof: Proof; design: Design }>();
  const [error, fail] = useState("");
  const [status, report] = useState("");
  const [saving, lock] = useState(false);
  const proof = result?.proof;
  const pending = design !== result?.design;
  function update(patch: Partial<Design>) {
    report("");
    fail("");
    set({ ...design, ...patch });
  }

  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      api.directorsCut(path, design).then(proof => {
        if (active) show({ proof, design });
      }).catch(e => { if (active) fail(String(e)); });
    }, 400);
    return () => { active = false; clearTimeout(timer); };
  }, [design, path]);

  async function save() {
    if (!proof || pending || saving) return;
    lock(true);
    fail("");
    report("");
    try {
      const suffix = platform.kind === "web" ? " " + Date.now() : "";
      const name = title.replace(/[\\/:*?"<>|]/g, "-").slice(0, 120);
      const to = await platform.saveFile({ defaultName: name + " - Victorian Gothic" + suffix + ".epub", filterName: "EPUB", extensions: ["epub"] });
      if (!to) return;
      await api.directorsCut(path, design, to, proof.fingerprint);
      await platform.afterSave(to);
      report(t("cut.saved"));
    } catch (e) { fail(String(e)); }
    finally { lock(false); }
  }

  return <div className="cut">
    <fieldset disabled={saving}>
      <small>{t("cut.edition")}</small>
      <h2>Victorian Gothic</h2>
      <div className="cut-book">{title}</div>
      <strong>{t("cut.cloth")}</strong>
      <div className="cut-colors">{(["red", "green"] as const).map(color =>
        <button key={color} aria-pressed={design.green === (color === "green")} onClick={() => update({ green: color === "green" })}>
          <span className={color} />{t(`cut.${color}`)}
        </button>)}</div>
      <label>{t("cut.art")}
        <select value={design.plate} onChange={e => update({ plate: Number(e.target.value) })}>
          <option value="0">{t("cut.castle")}</option><option value="1">{t("cut.ship")}</option><option value="2">{t("cut.pass")}</option>
        </select>
      </label>
      <label>{t("cut.imprint")}<input maxLength={60} value={design.imprint} onChange={e => update({ imprint: e.target.value })} /></label>
      {(["illustrated", "initials"] as const).map(k => <label className="cut-toggle" key={k}>
        <input type="checkbox" checked={design[k]} onChange={e => update({ [k]: e.target.checked })} />{t(`cut.${k}`)}
      </label>)}
      <label>{t("cut.note")}<textarea disabled={!proof} rows={5} maxLength={4000} value={design.introduction ?? proof?.introduction ?? ""}
        onChange={e => update({ introduction: e.target.value })} placeholder={t("cut.optional")} /></label>
      <button onClick={() => {
        try { localStorage.setItem(key, preset(design)); report(t("cut.reused")); }
        catch (e) { fail(String(e)); }
      }}>{t("cut.reuse")}</button>
      <button className="primary" disabled={pending} onClick={save}>{saving ? t("cut.saving") : t("cut.save")}</button>
      <div role="status">{error || (pending ? t("cut.wait") : status)}</div>
      {error && <button onClick={() => update({})}>{t("cut.retry")}</button>}
    </fieldset>
    <section className="cut-stage" aria-busy={pending}>
      <div className="cut-pages">{pages.map(k => <button key={k} aria-pressed={page === k} onClick={() => select(k)}>{t(`cut.${k}`)}</button>)}</div>
      {proof && <div className="cut-pair">
        {page !== "leaf" && <figure><figcaption>{t("cut.original")}</figcaption>
          {page === "chapter" ? <Page title={t("cut.original")} body={proof.original} /> :
            proof.source_cover ? <img src={proof.source_cover} alt={title} /> : <div>{t("cut.none")}</div>}
        </figure>}
        <figure><figcaption>{t("cut.tab")}</figcaption>
          {page === "binding" ? <img src={proof.jacket} alt={title} /> :
            <Page title={t("cut.tab")} body={page === "chapter" ? proof.opening : proof.title_leaf} css={proof.css} />}
        </figure>
      </div>}
      {proof && <small>{t("cut.count", { count: proof.chapters })}</small>}
    </section>
  </div>;
}
