// SPDX-License-Identifier: GPL-3.0-or-later
import { DEFAULT_REMARKABLE } from "./exportsView";
import { Switch } from "./settings/Row";
import { SCREEN_LABEL } from "./types";
import type { RemarkableConfig, Screen } from "./types";

/**
 * A reMarkable (other readers design §9): the paper as a PDF laid out for its screen, sent over
 * its USB web interface when it's plugged in. Each change saves at once. Its on switch is on
 * its row in Delivery (Daily tab redesign §8).
 */
export default function RemarkableCard({
  remarkable,
  onSave,
}: {
  remarkable: RemarkableConfig | undefined;
  onSave: (r: RemarkableConfig) => Promise<boolean>;
}) {
  const current = remarkable ?? DEFAULT_REMARKABLE;
  const change = (p: Partial<RemarkableConfig>) => onSave({ ...current, ...p });
  return (
    <section className="remarkable" aria-label="reMarkable">
      {current.transport === "ssh" ? (
        <p className="muted small">
          The paper as a PDF laid out for your reMarkable, crossword and all, so you can write on it. It goes over SSH into a
          Deckle folder on the tablet, and older papers there are removed as new ones arrive.
        </p>
      ) : (
        <p className="muted small">
          The paper as a PDF laid out for your reMarkable, crossword and all, so you can write on it. Turn on Settings → Storage →
          USB web interface on the tablet; the paper goes over the next time it's plugged in. Deckle can't delete from a reMarkable
          over its web interface, so older papers stay until you remove them.
        </p>
      )}
      {current.enabled && (
        <>
          <div className="export-row">
            <label>
              <span className="label">Model</span>
              <select value={current.screen} onChange={(ev) => change({ screen: ev.target.value as Screen })}>
                {(["remarkable-2", "remarkable-paper-pro", "remarkable-paper-pro-move"] as Screen[]).map((s) => (
                  <option key={s} value={s}>
                    {SCREEN_LABEL[s]}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="yourday-row">
            <span>Long reads too, as EPUBs</span>
            <Switch label="Long reads to the reMarkable" checked={current.books} onChange={(on) => change({ books: on })} />
          </div>
          <div className="export-row">
            <label>
              <span className="label">Address</span>
              <input
                type="url"
                placeholder="http://10.11.99.1 (USB)"
                value={current.address ?? ""}
                onChange={(ev) => change({ address: ev.target.value.trim() || undefined })}
              />
            </label>
            <p className="muted small">
              Leave blank for the USB cable. Fill in the tablet's address on your Wi-Fi if you've put its web interface there.
            </p>
          </div>
        </>
      )}
    </section>
  );
}
