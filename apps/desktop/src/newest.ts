// SPDX-License-Identifier: GPL-3.0-or-later

/** Each call starts a request and returns whether it's still the newest, so an answer that
 * comes back after a newer request started is dropped: a Kindle switched mid-read (#27). */
export function newest(): () => () => boolean {
  let n = 0;
  return () => {
    const mine = ++n;
    return () => mine === n;
  };
}
