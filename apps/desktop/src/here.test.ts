// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { hostWords } from "./here";

const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
const win = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
const linux = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15";

test("the desktop app names the computer it runs on (#27)", () => {
  expect(hostWords(mac, false)).toEqual({ host: "mac", here: "this Mac", fileManager: "Finder" });
  expect(hostWords(win, false)).toEqual({ host: "pc", here: "this PC", fileManager: "File Explorer" });
  expect(hostWords(linux, false)).toEqual({ host: "computer", here: "this computer", fileManager: "the file manager" });
});

test("the web app runs on the server, whatever the browser", () => {
  expect(hostWords(mac, true).here).toBe("the server");
  expect(hostWords(win, true).here).toBe("the server");
});
