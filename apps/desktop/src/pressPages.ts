// SPDX-License-Identifier: GPL-3.0-or-later
type FetchPage = (index: number, large: boolean) => Promise<string | null>;

// A reader belongs to one PDF. Share pending requests, keep the contact sheet and
// only the three most recently opened full-size pages. Errors can be retried.
export function pressPages(fetchPage: FetchPage) {
  const thumbs = new Map<number, Promise<string | null>>();
  const full = new Map<number, Promise<string | null>>();
  const read: FetchPage = (index, large) => {
    const cache = large ? full : thumbs;
    const existing = cache.get(index);
    if (existing) {
      cache.delete(index);
      cache.set(index, existing);
      return existing;
    }
    const request = fetchPage(index, large);
    cache.set(index, request);
    if (large && full.size > 3) full.delete(full.keys().next().value!);
    const forget = () => { if (cache.get(index) === request) cache.delete(index); };
    request.then(url => { if (!url) forget(); }, forget);
    return request;
  };
  return read;
}
