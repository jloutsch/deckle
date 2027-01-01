// SPDX-License-Identifier: GPL-3.0-or-later
// Where Deckle runs, in words: the desktop app ships for Mac, Windows and Linux, and the web app
// runs on a server (#27).

export type Host = "server" | "mac" | "pc" | "computer";

export function hostWords(agent: string, web: boolean): { host: Host; here: string; fileManager: string } {
  const mac = /Mac/.test(agent);
  const win = /Windows/.test(agent);
  return {
    host: web ? "server" : mac ? "mac" : win ? "pc" : "computer",
    here: web ? "the server" : mac ? "this Mac" : win ? "this PC" : "this computer",
    fileManager: mac ? "Finder" : win ? "File Explorer" : "the file manager",
  };
}

const words = hostWords(typeof navigator === "undefined" ? "" : navigator.userAgent, import.meta.env.VITE_DECKLE_TARGET === "web");

/** Which of those it is, for a translated word (`machine.<host>`). */
export const host = words.host;
/** "this Mac", "this PC", "this computer" or "the server". */
export const here = words.here;
/** The same, starting a sentence. */
export const Here = here[0].toUpperCase() + here.slice(1);
/** "Finder", "File Explorer" or "the file manager". */
export const fileManager = words.fileManager;
