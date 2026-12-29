# The Serial · 0.18

A reader picks one reflowable DRM-free EPUB from Books for each paper. In Daily
they preview a numbered run, choose the first and last parts to skip front and
back matter, and schedule or replace the run. Stop removes the local run.
Never change the source book or send it to a model.

Use spine order and chapter headings. Preserve paragraph text, discard markup
and images, and escape the result. Offer whole chapters or a soft time budget
at 200 words/minute, breaking between paragraphs and never merging chapters.
Show the opening, title, word estimate and dates before committing. Refuse a
changed source between preview and save. A reader can assign individual dates
to match a diary or letters, including several installments on one date.

Default dates follow the paper's selected weekdays at scheduling time. Freeze
dates and text in private per-paper state. Missing a delivery, changing the
weekdays, previewing or rebuilding never shifts the run. A locked edition keeps
its snapshot. Reject stale writes and invalidate stale proofs. Keep the serial
out of news ranking, AI briefs and headline puzzles. Include its length in the
next edition estimate. Both PDF and EPUB carry a section opening, book and author,
part number, optional closing lines from the preceding installment, and a
continuation or final signoff.

Check real EPUB extraction, safe text, time splits, date selection, stale writes,
stop, repeat builds and both outputs. Capture the running UI with fictional data
and a rendered issue.

## Completing 0.18

- Diary mode detects English day–month, month–day and ISO dates in headings
  and paragraph openings, including letters with a place or weekday prefix.
  Keep inline prose intact. Split at entries, preserve book order and group
  repeated dates. Map month and day to the first possible year from the chosen
  start, rolling through December and leap days. Ignore historical years for
  scheduling. Keep undated material with its entry or available for trimming.
  Show matches and let readers adjust them before saving. No silent fallback
  when nothing matches. Diary dates override normal weekdays.
- Offer an extractive recap, the existing closing lines, or neither. Select
  representative sentences in source order from the preceding scheduled day.
  Optional character cards remember recurring names, a supporting quote and
  the installment where the evidence came from. Only earlier scheduled days
  in the selected run can inform either feature. No outside lookup or model.
  Show these aids once per issue, in the saved schedule, EPUB and PDF. Existing
  runs retain their previous behavior. Allow changing the aids on a saved run.
- On the last scheduled day, offer a standalone commemorative EPUB for the
  current run. Include a custom cover, paper name, author, dates, linked contents,
  all selected installments in order and a closing imprint. Omit repeated
  reminders. Use the frozen text even when the original is gone. Check revision
  and eligibility on the backend. Never overwrite the original. Support desktop
  Save As and a download on the web. Export before stopping or replacing a run.
- Test ambiguous dates, year boundaries, same-day grouping, skipped parts,
  future-only information, legacy runs, locked editions, early and stale exports,
  EPUB structure and web path restrictions. Capture each new surface in PR 393.

## Dracula acceptance pass · supersedes the rollover and model rules above

- Keep the unmodified Gutenberg 345 EPUB3 as an offline regression fixture.
  Ignore identified Gutenberg wrappers and introductory publishing matter.
  Keep narrative transitions, closing note and dated documents. Carry the
  source caption (writer, kind, location when supplied) with the entry into
  preview, newspaper and collection. Never invent a date for an undated text.
  Attach undated continuations to their preceding entry's day.
- In diary mode default to stable calendar order. Anchor the story season to
  its first date on or after the chosen start. Map earlier month/day pairs
  into the next calendar year once. Preserve same-day order. Offer book order
  with one entry per scheduled edition and the source datelines preserved.
  Let the reader inspect and navigate all months before saving.
- With 3 May 2027 selected, Dracula starts that day and finishes 6 November
  2027. Detect letters, telegrams, press cuttings, log entries including
  retrospective ones, times and ranges. Review date clusters and skipped days.
- Recompute reading aids after sorting and trimming. Extract whole sentences,
  consolidate unambiguous aliases using only evidence already printed,
  weight recent speakers and mentions, expire stale cards and cite evidence.
- Offer explicit one-issue summarization with the configured loopback Ollama
  model. Use bounded excerpts from the preceding scheduled day alone. Label
  generated copy, preserve the offline version on failure, reject stale and
  locked edits and permit restoring excerpts. No automatic model traffic.
- Compare the same book and start date with the saved 4ea06e33 baseline.
  Exercise both modes, calendar navigation, local inference, output and
  collection order. Include before and after captures in PR 393.

### 0.18 — Grounded recap selection

The May 15 Dracula trial invented a May 12 start for Harker’s journal.
Replace free-form generation with extractive selection. Send a bounded,
numbered set of complete sentences from the preceding issue alone to the
configured loopback Ollama model on explicit request. Accept one or two
distinct, in-range sentence numbers in strict JSON. Reconstruct in reading
order from the local book. Never print model-authored words.

Revalidate the saved selection against the preceding issue on load. Discard
legacy AI prose, malformed selections and unavailable model results in
favor of the normal excerpts. Cite the preceding issue date in the preview and paper. Show the fallback and allow retry. Keep
configuration, revision and locked-edition guards. Restore removes the AI
selection. Verify the May 15 failure by replay, run the full Dracula fixture
offline, exercise real Ollama and inspect both states in the app and EPUB.

### 0.18 — Catch-up editions

A reader returning after a week away can save one portable EPUB from
Daily → The Serial. Use the frozen run and the server's local date. No
device telemetry, network generation, automatic sending or rescheduling.

- Remember an optional last-read issue date per run. Let the reader set,
  correct or clear it. New runs start without a bookmark. Only an explicit
  action moves it. Delivery, export, preview and opening a file prove nothing
  about reading progress.
- Suggest the issues after that bookmark through the last released issue.
  With no bookmark suggest the final seven calendar days ending at the
  latest released issue. Let the reader adjust both boundaries, review the
  included dates, parts and minutes, and mark through the end after reading.
  Handle no releases and already caught up. Never list future issue titles
  in this panel.
- Include whole dates, in schedule order, preserving original numbering,
  narrators and full text. Reuse the existing reading aids once per date,
  grounded only in preceding issues, including the issue before the gap.
  Add a dated cover, linked contents and closing marker distinct from the
  final collection. Use “The Week You Missed” for a seven-day span.
- Validate revision, range, released dates, path and no-clobber in the
  existing desktop and browser export flow. Leave the collected edition
  locked until the final date. Preserve schedule, approvals and guides.
- Regression and browser rehearsal with Gutenberg Dracula from May 3,
  2026. Read through September 18 and include through September 25.
  Expect parts 106–120, six issue dates, no September 21, six parts on
  September 25. Verify all links and text, aid boundaries, no later story,
  bookmark persistence, restore and unchanged schedule. Capture inline PR
  screenshots of planning, progress and the actual EPUB.

### 0.18 — Evolving character profiles

Open **Who’s who** from a scheduled Serial to see what the book has told
you through your saved bookmark. Keep the five-part reminder cards for
the paper. Give the reader a separate, persistent history in Daily, even
when a character has dropped off those cards.

- Use the saved read-through issue, never delivery, the currently selected
  preview, today's date alone or completion of the publication schedule.
  Without a bookmark, show how to set one. Hide upcoming rows, openings,
  the ordinary calendar and future character names in this view.
- Rewind to any read issue without changing progress. Rebuild the cast from
  that inclusive prefix only, including every part of its last date.
  Validate paper, revision, saved bookmark, release and issue membership
  server-side. Drop stale results while switching dates or papers.
- Find people locally using existing X-Ray recognition and English titled
  names. Combine supported spelling variants conservatively, preserving
  the original wording. Never use a full-book index, a future alias or a
  model-generated biography. Name matching may miss people.
- Show searchable names, known variants, first and latest mentions,
  number of issues, a dated history with part citations and the document
  source, and links between characters named in the same sentence. Cite
  the sentence itself. Shared text alone cannot establish a relationship.
- Test the unmodified Gutenberg Dracula across early, middle and later
  dates, including the expansion from Mr. Hawkins to Mr. Peter Hawkins.
  Verify quotations against source paragraphs, rewind, grouped dates,
  stale or future requests, a future-only canary and prefix equivalence.
  Capture the running app at multiple checkpoints in PR 393.

### 0.18 — Story map and timeline

Open **Story map** in Daily → The Serial. Use the same read-through limit
as Who’s who. Without a bookmark show only instructions for setting one.
Keep the calendar, preview, unread issue dates and future place names out
of this view. On every request validate the paper, run revision, released
issue date and saved bookmark on the server. Share this check with profiles.
Build only from that inclusive prefix. No whole-book place index or AI.

- Step, scrub or jump between issues to rewind and advance without moving
  the bookmark. Switching dates clears stale evidence, selections and
  searches. Group all installments of the same issue together. Follow
  the reader’s schedule in either order mode.
- Give every part a dated timeline entry with its document, original
  part number and a verbatim excerpt. Include parts with no known place.
  Search the visible timeline, follow a place to its cited passages, and
  link back to a pin. Make the full timeline readable on narrow screens.
- Plot places mentioned in the available text, including historical names
  and ship logs. Use a local gazetteer and offline coastlines. Provide
  keyboard-accessible selection, zoom, panning and reset. Keep crowded
  pins selectable by name. A mention does not prove travel. Never invent
  a route or assign a coordinate to a fictional castle. Coordinates are
  approximate and ambiguous names may be missed or misidentified.
- Test with the unmodified Gutenberg Dracula. Verify the May 3 opening,
  the arrival of the Demeter log and later sea passages, clustered dates
  and all 198 timeline entries. Assert the absence of future-only evidence
  across server cutoffs and rewinds. Capture Chromium states in PR 393.

### 0.18 — Character relationship map

Open **Connections** inside **Who’s who**. Keep the same issue and
selected character when switching between the profile and map. Let the
reader step, scrub or jump between read issues without moving the bookmark.
Clear the search and selected passage on date changes. Resolve a prior
selection only against names present in that issue’s response.

- Build from the existing server-validated profile prefix. Extract pairs
  before choosing each profile’s daily highlight. A line requires two
  distinct recognized names in one complete sentence. Ignore fragments,
  castle references and self-links. Never assign a role, allegiance or
  family relationship. Recognition and alias matching remain heuristic.
- Keep one verbatim citation per unordered pair per issue with the date,
  original part number and document. Weight links by distinct issues.
  Identify links first seen in the chosen issue. Never use future names,
  quotes, layout weights or a whole-book graph.
- Put the chosen character at the centre, show direct connections and
  links among those neighbours. Keep crowded maps readable with pages
  and expose every link as a keyboard-accessible control. Select a link
  for dated evidence, then follow either endpoint. Support isolated
  characters, empty results and narrow screens.
- Test multiple links in one issue, repeat mentions, absent evidence,
  alias changes and rewind. Replay Gutenberg Dracula from the May 3
  opening to November 6. Verify citations against the original parts
  and compare early responses before and after reading later issues.
  Embed Chromium captures in PR 393 with later passages collapsed.

### PR 393 — Restore the dependency audit

Remove both transitive zbus versions flagged by RUSTSEC-2026-0724
without an advisory exception or workflow change. Keep the existing
HTTPS-only desktop link policy in the native process. Keep keyring 3.6.3,
its native Apple and Windows providers, the synchronous Unix Secret
Service provider, crypto-rust and its encrypted session selection. Remove
only the unused async provider from dependency resolution. Verify the
lockfile, Linux features, URL policy and cargo audit without accessing
any real credential store.

## 0.18 implementation checklist

- [x] Schedule, preview and deliver chapter, timed and diary installments
- [x] Grounded recaps, excerpt fallback and character cards
- [x] Commemorative collected EPUB and catch-up editions
- [x] Evolving character profiles and cited relationship maps
- [x] Interactive story map and timeline
- [x] Permanent Gutenberg Dracula fixture and bookmark checks
- [x] Replace the two affected zbus dependency chains
- [x] The Evidence Board
- [ ] Ask the Book (proposed next, outside this increment)

### 0.18 — The Evidence Board

Open **Evidence board** in The Serial. Save a reading bookmark to unlock it.
Each paper keeps its own board in the private local run. A legacy run
starts empty. Stopping or replacing a run clears the board. Explain this
in the UI. Do not include notes in editions, prompts, profiles or exports.

- Search the bookmarked text for a literal word or phrase, ignoring case.
  Cite the document, date, original part and a verbatim passage. Pin a
  character, object, event or passage. Store a source reference and the
  search phrase. The server must verify the match, never accept a client
  quotation. Show later references from the available text as reading
  advances. Matching text is a lead, never an inferred plot fact.
- Select a card to inspect its source, follow a thread or link two cards.
  Let readers add and revise their own theory for each clue. Distinguish
  reader notes and manual links from quoted text. Support removing a pin
  and its links or cutting a single thread. Provide keyboard controls,
  readable narrow layouts and a useful empty state.
- Reuse the same server-side revision, release, issue and bookmark checks
  as profiles. Rewind read-only. Date all changes at the saved bookmark,
  even when pinning a much earlier passage. Replay only changes available
  through the selected date, including the note version and link state.
  Reject stale writes, unknown pins, self-links and unverified references.
  Never return later matches, counts, notes or search terms on rewind.
- Exercise the real Gutenberg EPUB across multiple bookmarks, including
  repeated motifs, an old quote pinned later, revised theories, threads,
  removal, reload, rollback and stale requests. Compare a rewind with the
  original early board. Capture the running app for PR 393.

#### Acceptance record

- [x] Check all 33 issue cutoffs from May 3 through July 18 against
  Gutenberg 345. The sample reader pinned one clue on May 4, four by
  May 8 and six by July 18, with zero, four and six manual threads.
- [x] Verify revised notes, earlier sources pinned later, search boundaries,
  thread removal, invalid requests, reload and a rewind to the empty board.
- [x] Check the November 6 bookmark, narrow layout and stop warning.
  The screenshots use fictional reader annotations and the original text.
