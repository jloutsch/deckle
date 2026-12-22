// SPDX-License-Identifier: GPL-3.0-or-later
export const NEW_ID = "00000000-0000-0000-0000-000000000000";

export function formatSelection(body: string, start: number, end: number, mark: string) {
  const inline = mark === "**" || mark === "*";
  const from = inline || start === 0 ? start : body.lastIndexOf("\n", start - 1) + 1;
  const to = inline ? end : Math.max(from, end);
  const selected = body.slice(from, to);
  const content = inline ? selected : selected.replace(/\n(?=.)/g, "\n" + mark);
  return {
    body: body.slice(0, from) + mark + content + (inline ? mark : "") + body.slice(to),
    start: from + mark.length,
    end: from + mark.length + content.length,
  };
}
