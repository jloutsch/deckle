// SPDX-License-Identifier: GPL-3.0-or-later
// The one-time question after the update (native KFX design, "Integration (phase 4)"): an owner
// who chose Kindle Previewer is asked once whether to use the built-in converter. A dialog like
// the welcome; Escape is the same as keeping Previewer.
import { useEffect, useRef } from "react";
import { useI18n } from "./i18n";
import type { Settings } from "./types";

export default function ConverterOffer({ settings, onSave }: { settings: Settings; onSave: (s: Settings) => void }) {
  const { t } = useI18n();
  const card = useRef<HTMLDivElement | null>(null);
  useEffect(() => card.current?.focus(), []);

  const keep = () => onSave({ ...settings, converter_offer_seen: true });
  const use = () => onSave({ ...settings, kindle_converter: "auto", converter_offer_seen: true });

  return (
    <div className="welcome-backdrop" role="dialog" aria-modal="true" aria-labelledby="converter-offer-title">
      <div
        className="converter-offer"
        ref={card}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") keep();
        }}
      >
        <h2 id="converter-offer-title">{t("converterOffer.title")}</h2>
        <p>{t("converterOffer.body")}</p>
        <p className="muted small">{t("converterOffer.note")}</p>
        <div className="converter-offer-buttons">
          <button className="ghost" onClick={keep}>
            {t("converterOffer.keep")}
          </button>
          <button className="primary" onClick={use}>
            {t("converterOffer.use")}
          </button>
        </div>
      </div>
    </div>
  );
}
