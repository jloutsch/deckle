// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test, vi } from "vitest";
import { pressPages } from "./pressPages";

test("each PDF isolates thumbnails and limits the full-size page history", async () => {
  const fetch = vi.fn(async (index: number, large: boolean) => String(index) + large);
  const read = pressPages(fetch);
  expect(read(0, false)).toBe(read(0, false));
  for (const index of [0, 1, 2, 0, 3, 1]) await read(index, true);
  await read(0, false);
  expect(fetch).toHaveBeenCalledTimes(6);
  await pressPages(fetch)(0, false);
  expect(fetch).toHaveBeenCalledTimes(7);
});

test("an expired or failed request can be retried", async () => {
  const read = pressPages(vi.fn().mockResolvedValueOnce(null).mockRejectedValueOnce(new Error("offline")).mockResolvedValue("page"));
  expect(await read(0, true)).toBeNull();
  await expect(read(0, true)).rejects.toThrow("offline");
  expect(await read(0, true)).toBe("page");
});
