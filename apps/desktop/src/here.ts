// SPDX-License-Identifier: GPL-3.0-or-later
// Where Deckle runs, in words: the desktop app ships for Mac, Windows and Linux, and the web app
// runs on a server (#27).

export function hostWords(agent: string, web: boolean): { here: string; fileManager: string } {
  const mac = /Mac/.test(agent);
  const win = /Windows/.test(agent);
  return {
    here: web ? "the server" : mac ? "this Mac" : win ? "this PC" : "this computer",
    fileManager: mac ? "Finder" : win ? "File Explorer" : "the file manager",
  };
}

const words = hostWords(typeof navigator === "undefined" ? "" : navigator.userAgent, import.meta.env.VITE_DECKLE_TARGET === "web");

/** "this Mac", "this PC", "this computer" or "the server". */
export const here = words.here;
/** The same, starting a sentence. */
export const Here = here[0].toUpperCase() + here.slice(1);
/** "Finder", "File Explorer" or "the file manager". */
export const fileManager = words.fileManager;
