# The Time Machine · Deckle 0.20

Read the paper people actually received on a chosen day. Daily opens
on the first morning after the Titanic sinking, Tuesday, April 16, 1912.
Use the Library of Congress Chronicling America collection. Never invent
headlines or silently substitute another date. Contemporary accounts can
be wrong. A scan records what went to press, not the eventual death toll.

## Acceptance

- [x] Choose a date and newspaper, step through days or jump to a page
  of the first edition. Offer the Tribune, Sun, Evening Star and San
  Francisco Call. Fetch only on request. Verify date, newspaper and
  page against the archive. Show missing issues and connection errors.
- [x] Present the page image, zoomable detail, original source link,
  and searchable machine transcription labeled as fallible. Scans
  remain usable when OCR is missing. Never use OCR as date metadata.
- [x] Collect pages across papers and dates, remove selections, and
  export an offline EPUB with the original scans, text, source links
  and navigable contents. Preserve selection order. Never overwrite
  a file. Use the same desktop and web path boundaries as Daily.
- [x] Verify the real April 16 Tribune, a second paper, day and page
  navigation and EPUB integrity. Add deterministic archive response
  tests, inspect rendering, and embed actual captures in the PR.

## Boundaries

First editions in the public-domain date range through 1930. Three
bounded HTTPS reads per uncached page at most, restricted to Library
of Congress hosts. Keep a bounded session cache of verified pages.
Export the exact pages seen, without another archive request. No
account, network AI, background crawl or changes to today's paper.

## Titanic acceptance run

The April 16, 1912 Tribune contained 14 distinct scans in page order.
Page two showed the ship cutaway. Compare its individual scan against
the issue thumbnail in the [offline fixture](../../../fixtures/time-machine/README.md).
Page 13 timed out and succeeded on retry. EPUBCheck 5.4.0 passed both
the full issue and the six-page, four-paper web download without warnings.
