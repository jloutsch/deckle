# Daily • Next edition

The first Daily tab opens on the next dated issue. Keep the existing paper switcher,
press controls, delivery, saved links, reading history and Sections. Give the draft a
larger masthead in its own font, one dominant headline, two columns of related stories
and a separate list of slots waiting for the press. Use deep green for controls and
selection, a quiet desk around the sheet and a dark appearance. Stack on small screens.

Select a front-page or inside headline by mouse or keyboard. Make it the lead, switch back to automatic,
leave it out for this issue or restore it. Set an optional maximum number of news
stories for the issue. Show the revised Paperwhite estimate after each change.
The limit follows section order, reserving a place for a chosen news lead. Saved
reading and regular features have their own space. An omitted save stays queued.
A reset removes this issue's choices. No changes to digest.toml or extra network calls.

Use edition-edits.json beside the paper's state, keyed by local issue date. Retain
today for rebuilds when editing a later issue. Save atomically, refuse damaged data
and reject stale dates. Identify saves by queue ID and news by section and RSS
headline (the live cache has no URLs). A renamed or displaced headline falls back
to normal lead selection. Apply edits after section limits and deduplication, before
AI editing, puzzle harvesting and layout. The same rules drive the draft, CLI,
scheduled builds and cover. Preview builds the displayed date. Send now continues
to deliver today's paper and explicitly identifies that date when different.

## Implementation

- [x] Shared issue state, selection, estimates and print path
- [x] Desktop and web commands, Daily interface and translations
- [x] Reader documentation, regression checks and visual verification
