# The Deckle Daily

A morning paper built on your machine and delivered to your Kindle. This page holds the full
reference; the README has the overview.

In the app: the **Daily** tab shows the next edition as it stands (below), sets up the paper
(name, place, feeds), saves links to Your Reading, copies the bookmarklet, sets the press time, and
builds or sends an edition on demand. Everything below is the same thing from the command line; both edit the same
`digest.toml`, and your own comments in it are kept.

A morning paper built on your machine: weather (Open-Meteo), local news (a Google News search
plus any local feeds), your RSS/Atom feeds, Powerball and Mega Millions, a horoscope Deckle
writes itself, a puzzle page, and "On this day" from Wikipedia. Its cover is a generated front page, so the
Kindle library tile is today's paper. Every story comes with its full text and photos (grayscale
for e-ink, in color once Deckle has seen a [color Kindle](#photos-on-a-color-kindle)), pulled Reader-View style from the publisher, so nothing sends you to a browser; a
story behind a paywall runs as a brief. No keys or accounts; a source that fails prints
"unavailable today" and the paper still ships.

```sh
deckle digest init                  # starter config: ~/Library/Application Support/deckle/digest.toml
deckle digest build -o ./out        # today's edition as an EPUB
deckle digest run --to device       # build, convert, send (cover first), keep the newest 3
deckle digest push                  # deliver a queued edition to the Kindle now connected
deckle digest puzzle                # today's puzzle, and yesterday's answers
deckle digest shelf                 # what From Your Shelf would print now (--forget deletes it)
deckle digest morgue search mill    # every kept edition: list, search, show, send again
deckle digest watch                 # keep running; deliver whenever a Kindle connects
deckle digest schedule --at 05:30   # both, automatically: the paper daily, the watcher from login
deckle digest schedule --off        # and gone again
deckle digest next [--fetch]        # next edition so far (--fetch checks the feeds first)
deckle digest stop [--undo]         # skip the next scheduled paper, once (or restart the presses)
```

`schedule` installs two LaunchAgents on macOS (or two Task Scheduler tasks on Windows) that run the
`deckle` you scheduled from, so schedule from a stable one: `cargo install --path crates/deckle-cli`.
A Mac asleep at 5:30 builds the paper when it wakes. Logs: `~/Library/Logs/Deckle/`.

## The Serial

Open **Daily → The Serial** and pick a reflowable, DRM-free EPUB from Books.
Choose a first edition and **One chapter**, **Diary dates** or 5 to 30 minutes.
**Preview schedule** shows the opening of each part. Choose the first and last
parts to leave out a preface or endnotes. For chapter and timed schedules, the first part you keep gets the
first date. Check the dates before choosing **Schedule serial**.

Deckle reads the text in spine order. A new chapter file or a level 1–3 heading
starts a part. A book with unusual markup may split in unexpected places.
Pictures and original styling stay in the source book. Timed parts use about
200 words per minute and keep paragraphs together, even a long one. The limit
is 1,500 parts and 16 MB of chapter markup.

**Diary dates.** For a novel told in letters, choose **Diary dates** under
**Per edition**. Deckle looks at headings and paragraph openings for English
dates such as *3 May*, *Whitby, May 3rd* or an ISO date like *1897-05-03*.
Deckle recognizes common letter, telegram, newspaper and ship’s log
datelines. Project Gutenberg’s standard header and license stay out of the run.

- **Calendar order** anchors the first dated entry to its next occurrence on
  or after your start date. Other entries follow the same annual cycle.
  A May letter after a June chapter goes back into May. December to January
  crosses a year and February 29 waits for a leap year. Original years stay
  in the text. Use this for a single season. Reordering can reveal events
  earlier than the author intended.
- **Book order** keeps the author’s sequence and prints one part per scheduled
  edition. Choose this for multi-year stories or to preserve a mystery.

Undated passages share the preceding date in calendar order, or the first
date at the beginning. Open **Reading calendar** before saving. Select a
highlighted day to preview it, then select it again to cycle through parts
marked with a dot. Check dates manually, particularly on days your paper
skips. A missed delivery won’t shift the story.

**Reading aids.** **Story so far** selects up to two complete sentences from
the previous scheduled day. **Include previous closing lines** brings back
the last 240 characters instead. **None** omits both. **Character cards**
show up to three names with a quote and part number from the previous five
parts. Deckle merges common variants of names. It can still miss a person
or confuse similar names. Guides assume you’re caught up through yesterday.

For a saved issue with **Story so far**, select **Select excerpts with Ollama**
on its first part. Configure a local Ollama model in **Settings → AI** first.
Deckle sends up to 64 numbered sentences from the preceding issue. Ollama
picks one or two numbers. Deckle copies those sentences from the book in
reading order and verifies the selection again when opening the run.
The picks can still miss context. Use **Restore excerpts** to return to
the default. If Ollama fails, the selection cannot be verified or the run
contains an older AI summary, Deckle falls back to the default excerpts.

Use **Save reading aids** to change these settings on a running serial. The
PDF and EPUB print reminders once per date, before the first part. The story
appears before Sunday Magazine and stays outside the news limit and AI editor.

**Catch-up edition.** Open **Daily → The Serial → Catch-up edition**.
Under **Start after**, choose the last issue you finished. **Save my place**
remembers it for this paper and serial. Deckle uses the dates on the schedule.
It cannot tell whether you opened a delivery on your reader.

Choose **Include through** to stop at any released issue. Without a bookmark
Deckle suggests the seven calendar days ending with the latest released
issue. **Last 7 days** returns to that range. Check the list of dates,
original part numbers and estimated reading time, then choose **Save
catch-up EPUB**. Transfer it like any other EPUB. The file includes all
parts on each selected day and the saved reading aids once per issue.
The opening recap can refer to the last issue before the gap. A seven-day
span gets the cover *The Week You Missed*. The regular schedule stays put.

After reading, choose **Mark through … as read**. Saving a file alone leaves
your bookmark in place. To correct it, choose another date and save your
place. To remove it, choose **From the beginning** and **Clear bookmark**.
Replacing or stopping the run also clears its bookmark.

**Evidence board.** Save your place under **Catch-up edition**, then
open **Evidence board** in The Serial. Search for a word or phrase
from the issues you’ve read. Choose **Passage**, **Character**, **Object**
or **Event**, then **Pin clue** beside a result. Each card keeps the
original part number, date and a passage from the book. The pinned date
records when you added it to your board.

Choose a card and **Find mentions** to track a recurring name or object.
Search ignores case and uses the spelling you enter. It shows one excerpt
per matching paragraph, up to 200 results from the latest parts first.
It won’t guess alternate names or spellings.

Under **My theory**, write a note and select **Save theory** before
leaving. Under **Threads**, choose a second clue and **Connect**. Select
the connected name to follow the thread. **Cut thread** keeps both cards.
**Remove clue** also removes its threads from that point on. The threads
and theories are yours. The book supplies the quoted passages.

Move **Story through** back to revisit an earlier board. Even a clue from
the opening chapter stays hidden until the issue where you pinned it.
The earlier view is read-only. Select the bookmark button to return to
your saved issue. Each paper keeps its history in the local serial file.
Notes and links stay out of printed editions, exports and model prompts.
Stopping or replacing the serial clears the board and its history.

**Story map.** Save your place under **Catch-up edition** and open
**Story map** at the top of The Serial. Use **Story through**, the arrows
or the slider to visit any issue through your bookmark. The map and
timeline rewind together. Changing the date clears your search and place
selection and leaves your bookmark alone.

Choose a pin, a place in the list or a name under **New this issue**.
The timeline shows one passage per matching part, newest first. Select a
place beneath a passage to find it on the map. Choose **All places** to
bring back the full timeline. Search covers the titles, dates, place
names and displayed excerpts. Parts with no recognized place still have
an entry. Drag the map or focus it and use the arrow keys. Use **+** and
**−** to zoom and **⌖** to fit all places again.

A pin means the text mentions a place. A letter can name a distant
port, and a ship’s log can give a destination before the ship sets sail.
Deckle draws no route. The built-in list matches exact spellings and
capitalization. It can miss names or mistake one place for another.
The coastlines, rivers and most town positions come from
[Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/).
Locations are approximate. Everything runs offline.

**Who’s who.** Save your place under **Catch-up edition**, then open
**Who’s who** at the top of The Serial. Pick a character or search for a
name you remember. Each profile shows the first and latest mentions Deckle
found, how many issues mention the person and one passage per issue.
The date, part number and document title tell you where to find it.
Names under **Named together** open other profiles from the same sentence.
A shared sentence doesn’t establish a relationship.

Use **Story through** or the arrows to revisit an earlier issue. Deckle
builds the list from the start of your saved run through that date,
including every part on that day. Moving back hides names, aliases and
passages learned later. Your bookmark stays put. Mark an issue read only
when you’ve finished all its parts. If you use calendar order, the evidence
follows your schedule, which can differ from the author’s order.

Matching runs locally without an AI model. It looks for English titles
and recurring names, up to 256 candidate names. It can miss someone or
confuse similar names. The printed character cards still focus on recent
parts. You can open profiles even with those cards switched off.

**Connections.** In **Who’s who**, find a character and select
**Connections**. The character is in the centre. Solid lines connect
them to people named in the same sentence. Dotted lines connect people
around them. The selected line turns rust red. Choose a name to move
that person to the centre, or use the list above the map. The arrows
beside the connection count page through larger circles six names at a time.

Select a line, its number or a button under **Named together** to read
the passages. Each number counts distinct issues with evidence for that
pair. A thicker line means more issues. The map keeps one passage per
pair per issue, even when the profile highlights a different passage.
**New** marks a pair whose earliest matching passage is in this issue.
**All pairs** counts every pair found through the selected date.

Use the slider to rewind and **View profile** to return to the selected
character. Name matching can change as you read. A later introduction can
help Deckle recognize a name in an earlier passage. Rewinding removes that
later context. Lines don’t tell you how the characters feel about each
other or whether they have met.

**Collected edition.** On the last scheduled date, reopen The Serial and
choose **Save collected EPUB**. The book includes the run’s cover, paper,
dates, linked contents, story and closing imprint. It leaves out the daily
reminders. The date unlocks the book even if you missed a delivery. Choose a
new name on desktop. On the web the file downloads from the server’s Exports
folder. Save your copy before replacing or stopping a run.

Each paper keeps one run in a private local `serial.json`, including its text.
Moving the EPUB won’t interrupt it. Preview another schedule to replace it,
or choose **Stop serial** and confirm to clear it. Locked editions and copies
already built keep their stories.

## Press Room

Open **Daily → Press Room**, pick a PDF size and choose **Review PDF**. Deckle
lays out the next edition with the same renderer it uses for PDF exports. The
overview shows every page in order, with its printed label and section. A label
like B1 marks the start of a new part of the paper. The viewer also shows your
position in the full PDF.

Open a page and use the arrows to turn pages. **Zoom in** lets you scroll through
the type at a larger size. **Fit page** returns to the whole sheet. When the
whole page is visible, the left and right arrow keys turn pages. Esc closes it.
These are images of the PDF pages rendered locally with PDFium. Reflowable
editions have different page breaks. Use **Next edition → Live preview** for EPUB.

**Publication checks** flag unavailable or empty sections, an issue without
content, repeated news headlines or links, missing or unreadable photo references,
blank pages and a front page that runs onto another sheet. A short continuation
means a section ends with text confined to the top fifth of a new page. Select a
warning to inspect the page. These checks are advisory. A short page can be
intentional, and a clean report cannot guarantee that every source is complete.
Source notes appear separately. Return to **Next edition** to make changes or
lock an issue.

Changing size reuses the loaded stories and leaves delivery settings alone.
The options cover A5, iPad, Kindle Scribe and the three reMarkable sizes.
For photos, a matching enabled reMarkable takes priority, followed by the first
matching PDF output and then the screen default. The review uses the next issue’s
edits and editorial rules and skips the optional AI editor. Unlocked deliveries
can change when sources update. **Review locked PDF** uses the locked stories
without a new gather.

Deckle keeps one proof in memory. Opening another preview replaces it. Reload
sources if the review expires. Reviewing sends nothing, leaves saved reading in
place and does not add a copy to the archive.

## The Time Machine

Choose **Daily → The Time Machine**. The first visit opens the
[New-York Tribune for April 16, 1912](https://www.loc.gov/resource/sn83030214/1912-04-16/ed-1/?sp=1),
the morning after the Titanic sank. Step back to April 15 and forward to
April 17 to see how reporting changed. Early figures can conflict.

- Choose **Newspaper** to compare the *Tribune*, *The Sun*, the *Evening
  Star* in Washington and *The San Francisco Call* on the same date.
  Set **Issue date** and press **Open issue**. The date range is 1756–1930.
  Each title covers only part of that range. Deckle asks for the first
  edition and leaves missing days blank.
- Use the page menu or arrows, zoom with **+** or **−**, and drag or
  scroll to read a column. Press the percentage to reset to column width.
  **Library of Congress** opens the source. **Transcript** searches
  machine-read text on that page when available. Always check the scan,
  especially for dates, casualty figures and column breaks.
- **Add page** keeps a page in **My edition**. Choose a saved row to
  reopen it, or × to remove it. **Save EPUB** writes 1–20 selected pages
  in order, with a table of contents, source links, scans and available
  transcripts. Desktop asks for a new filename. Web downloads the book
  from Deckle/Exports. No reader connection is required.

Only this window remembers your selection. Save before closing it.
The server or desktop process keeps up to 40 pages or 96 MiB in memory.
Reopen older pages if they expire. Export uses the cached copies offline.
The archive runs independently of scheduled Daily editions.

![The April 16 Tribune in The Time Machine](screenshots/time-machine/front.png)

## Sunday Magazine

Choose **Daily → Sunday Magazine**. The arrows move one week at a time, starting
with the Sunday on or after the next edition. Each paper keeps its own drafts.

- Add a **Feature** for a large headline, a **Photo essay** for full-width
  pictures, or a **Column** for a named series. On a later Sunday, **Reuse a
  column** starts with its last byline and an empty manuscript.
- Open a story to write or add up to three images in **Photo Desk**. Use the
  arrows to reorder stories. The first story’s first image goes on the cover.
  **Edit cover** changes the magazine name, headline and cover lines. Leave
  the headline blank to follow the lead story. The cover preview is a sketch.
  Check final pagination in **Press Room** when Sunday is the next edition.
- Choose **Include in edition** when each story has a headline and text and
  each photo essay has a picture. The supplement starts at M1 in that Sunday’s
  paper. Sunday picture settings apply. Saving changes to an included issue
  updates the supplement. **Move to drafts** keeps it out of the paper.

Locking the edition freezes its magazine too. Including a supplement does
not add a delivery day. It travels with the paper when you build that date.
The web app saves manuscripts and pictures on your Deckle server in the
same private writing file as Editor’s Pen.

## Editor’s Pen

Choose a paper in **Daily → Editor’s Pen**, then **New article** or **New letter**.
Give it a headline, add a byline if you like and write in the space below.
Separate paragraphs with a blank line. Select words for bold or italic, or
use the toolbar to add a subhead or quotation. The preview updates as you
type. On a narrow screen, switch between **Edit** and **Preview**.

**Save draft** keeps the piece out of the paper. Select it and choose **Edit**
to keep writing. **Include in edition** adds it to the date shown, initially
the next issue. Choose a date when your paper runs. Each issue can have one
letter and several original articles. They sit outside the automatic news
limit. Check placement in **Next edition** and review the PDF in **Press Room**.

Use **Update edition** to revise or reschedule a piece. **Move to drafts**
withdraws it. Unlock a locked issue before changing its contents, or use
**Copy to draft** to start another piece from it.

Deckle stores each paper’s Markdown and dates in `editors-pen.json` beside
its edition edits. The web app previews and saves on your Deckle server.
Markdown links and image URLs keep only their text. The writer fetches no media and the
AI editor skips original copy. Included writing travels with the paper to
the destinations you set up.

## Photo Desk

Open an article or letter in **Editor’s Pen → Photo Desk**. Choose **Add photos**
or drop images into the editor. Each piece can hold three JPEG, PNG or WebP
files of up to 24 MB each. Deckle stores resized JPEG copies without camera
metadata in the manuscript. Keep the originals for other uses. In the web
app the copies go to your Deckle server when you save.

The first photo leads. Use **Move earlier** or **Move later** to change the
order. Other photos appear between paragraphs. Choose a wide, square or
portrait crop and adjust its position. **Original** restores the whole frame.
Add a caption, photo credit and alt text for readers who can’t see the image.
Switch between **Color** and **E-ink** to preview without changing delivery.

**Design studio → Photo Desk · default width** sets full width, column
(half width) or inset (one third) for regular and Sunday issues. A photo’s
**Print width** can override this. Hiding story photos also hides their
captions and credits in the edition. Your draft keeps the pictures.

In **Press Room**, a check points to the PDF page for each missing credit,
missing alt text or small crop (under 600 pixels wide or 250 high).
Choose **Photo Desk** under a check to edit that photo, update the edition
and review the PDF again. Unlock a locked edition before changing it.

## Editorial desk

Choose a paper in **Daily → Editorial desk**. **Review stories** loads the same
sources as a live preview. Change a rule to see the revised selection without
downloading the stories again. Reload sources to start fresh. The initial headlines
in Next edition come from the cache. Use the review or live preview to see the
selection based on the articles themselves.

Rules save automatically for this paper, including Sunday. They start off.
A locked issue keeps its stories and comparisons. Changes apply to future issues.
**Reset rules** keeps your followed topics. Use **Unfollow** to remove one.

- **News reading time** targets 10, 20, 30 or 60 minutes at 220 words a minute.
  Saved reading and extras are separate. The first story stays even if it runs
  long. Other stories that won't fit are skipped. A story count limit still applies.
- **Balance sections** takes turns across sections. Your chosen lead and explicitly
  placed stories get first choice, followed by topics you follow. Enter a phrase
  or follow a headline to favor similar headlines from your existing sources.
- **Group related stories** merges copies with the same article URL (ignoring
  common tracking tags) or identical text of at least 35 words. Related articles
  share a front-page headline but remain separate inside. A match needs at least
  three significant headline words in common and 60% overlap with the longer set.
  Similar headlines can cover different events. Turn grouping off to separate them.
- **Compare with yesterday** shows wording from yesterday’s local archive next
  to today’s headline, or compares opening excerpts if the headline is unchanged.
  This only compares text. It cannot verify a change of fact. Without yesterday’s
  archive there is nothing to compare.

These rules run locally without an AI service. The optional AI editor can still
change the final unlocked issue. Example settings in `digest.toml` (zero minutes
means no time limit) follow.

```toml
[desk]
minutes = 20
balanced = true
group = true
updates = true
following = ["town council", "winter concert"]
```

## Design studio

Open **Daily → Design studio** and choose the paper you want to change. Try
**Broadsheet**, **Morning Brief**, **Sunday Review**, **Financial** or **Local**.
Each sets a starting point. Changes save automatically for this paper. **Reset design**
returns to the original look. To change one issue’s stories, use [Next edition](#edit-one-edition).

**Sample** uses a local illustration and example stories. **Live preview** loads the
next issue’s sources once and shows the selected design on those pages. Change the
design without fetching the stories again. The date stays the same when you switch
between **Regular edition** and **Sunday**. You can try a Sunday design on Tuesday’s
stories without moving press time.

Sunday follows the regular design until you change something under **Sunday**.
**Use regular design** removes that override. Choosing Sunday Review as the regular
design applies it throughout the week. The issue date still determines when the
Sunday features appear. A locked issue keeps its studio settings.

The EPUB uses the chosen type, spacing, headline columns and dividers. **Mixed** pairs
serif text with sans serif headlines. Large print limits headlines to two columns
and keeps at least regular spacing. A bundled face selected here goes into the EPUB
and appears on the cover and PDF. **Paper’s own face** keeps the existing
[masthead setting](#the-titles-typeface). A custom font file stays on your machine.
Reader font settings can override the EPUB. PDFs use their own typesetting and
page layout with the selected spacing and story photo treatment.

Under **Story typography**, choose how the articles look in the EPUB and PDF.
The sample shows the settings even when the next edition has no matching stories.

- **Story opening** leaves the first paragraph plain, makes it bold or starts it
  with a drop cap. PDF and large print raise the initial above the line. An opening
  printed on the front page gets the treatment once, never on its continuation.
- **Pull quotes** sets a passage from a longer story between thin rules or in
  bold. **Off** removes the extra copy and keeps the quotation in the article.
  A story without a suitable quotation gets no pull quote.
- **Between stories** uses a line, a three-dot ornament or white space. The rules
  under the masthead and section titles are independent.

Choose **Sunday Review** to try drop caps, bold quotes and ornaments together.
**Morning Brief** uses bold openings and white space and leaves out pull quotes.
Existing saved papers keep their settings until you make a change.

**Story photos** controls how the paper prints photos from news, original writing and saved stories.
It leaves source fetching, separate books, weather icons and puzzles alone.
**As fetched** respects the reader’s color settings. Turning photos off at the
source still takes precedence.

For a hand-edited `digest.toml`, use `[design]` and optionally `[sunday_design]`.
Each is a complete design. Omit the Sunday table to follow the regular one.

```toml
[design]
face = "caslon"          # a bundled masthead key, omit to keep the paper’s own
photo_width = "full"     # full, column, inset
typography = "mixed"     # serif, mixed, sans
density = "compact"      # compact, regular, airy
columns = "three"        # one, two, three
rules = "fine"           # fine, double, bold, none
pictures = "mono"        # original, mono, none

[sunday_design]
face = "bodoni"
density = "airy"
columns = "one"
rules = "none"
```

## Edit one edition

Open **Daily → Next edition**. The date under the masthead is the next scheduled morning
on your chosen days, or today without a schedule. **Build preview file** builds that date using the
stories available now. **Send today’s paper** always builds today, even when the draft is
for a later day.

- Select a headline and choose **Make lead story**. If the headline changes or falls out
  of the feed before press time, Deckle picks the lead as usual. You can also switch back
  to automatic selection yourself.
- **Leave out of this issue** removes a story after the usual section limits. Saved reading
  stays in the queue. **Restore** makes it eligible again.
- Enter a **News story limit** and choose **Apply**. The news fills in section order, keeping
  a spot for a chosen news lead. Clear the field and apply to go back to the section limits.
  Saved reading, weather and puzzles are separate. The length is an estimate in Paperwhite pages.
- **Reset edition** clears those choices and this issue’s layout. To change every issue, use **Sections**.

Open **More headlines** below the front page to edit stories from inside the paper.
Use **Keep as lead** to hold the current lead even if a newer story arrives.
Deckle keeps choices by date in `edition-edits.json` beside `digest.toml` or in the extra
paper’s own state folder. Rebuilding the same date uses the same choices. News matches by
section and exact headline, saved reading by queue entry. These edits require no network call.

### Live preview

In **Daily → Next edition**, choose **Live preview**. Deckle loads the issue’s sources
once, including saved links and candidates left out of the issue so you can restore
them. Use **Reload sources** for newer stories. The headlines list can differ from the
preview when a feed changes or a page won’t load.

Open a headline to read the story and select it for editing. You can also choose a
story in the editor. Promote it, leave it out, restore it or apply a news limit and
the front page updates without fetching the sources again. Use the arrows to turn
pages or jump to a section from the menu. Switch to **Headlines** for the shorter view.

The preview uses the EPUB layout. Paperwhite and Scribe show grayscale pages. The
iPad view keeps available color. The device sizes are approximate and the counter is
for the current section. Fonts and page breaks can differ on your reader.

Deckle keeps one open preview in memory. Opening a new one replaces it. The preview skips
the AI editor and leaves your reading queue, puzzles and delivery schedule alone.
For an unlocked edition, **Build preview file** still uses the usual settings and current sources.

### Lay out the issue

Choose **Edit headlines** in Live preview. Click a front-page headline, type a new one
and press Enter to save or Esc to cancel. Drag a headline onto another to move it.
**Read** turns the links back on. The list beside the page also has up and down buttons.
The first story leads. Reordering pins the lead and the order for this issue.

Select a story in the list or the story menu. Give a front-page tile a headline alone,
a brief or a standard opening, or a wide feature. The lead has its own opening. If the
lead has photos, choose one by number and keep the original shape or crop the center
to a square or wide picture. The EPUB preview shows the result. Other formats can
lay out the same stories differently.

Move a news story to another news section with **Section**. Saved reading stays in
Your Reading. Use **Section order** to move whole sections. **Undo** and **Redo**
work while the editor stays open. **Layout templates** saves section order and tile
sizes by position on this device or browser. Choose a saved name to apply it to the
current stories. Templates leave headlines and photos with the original edition.

### Lock edition

Choose **Lock edition** when the preview is ready. Deckle keeps the stories, photos,
weather and puzzles shown for that paper and date. Check for missing stories first.
Locking does not send anything. Builds and scheduled delivery for that date use the
saved issue, skipping fresh source gathering and the AI editor. **Send today’s paper**
still uses today’s date. Locking tomorrow’s issue won’t change today’s.

**Unlock edition** discards the snapshot and reloads sources with your dated edits.
The snapshot is a compressed JSON file named `edition-YYYY-MM-DD.json.gz` beside
`edition-edits.json`. It can include private reading and subscription content. It stays
on the machine that builds the paper until unlocked or removed. A damaged snapshot
stops the build. A missing snapshot means the issue is unlocked.

**Save to tomorrow's paper.** Anything you save during the day prints in the next edition as
*Your Reading*, whole and with its photos; pieces over 4,000 words become their own book that rides
along with the paper.

```sh
deckle save https://example.com/story     # or a saved .html page (sites you're signed into)
deckle save --list                        # what's waiting, and what printed
deckle save --bookmarklet                 # bookmarklets for your browser (needs `digest watch`)
deckle save --bookmarklet --page > b.html # the same as a page: open it, drag each to the bookmarks bar
```

Or drop links (`.webloc`, `.url`, `.txt`) and saved pages into `~/Deckle/Inbox`. Point
`[reading] inbox` in `digest.toml` at an iCloud Drive folder and an iPhone Shortcut ("Save File")
saves from your phone. The queue is a plain file, `reading.jsonl`, next to `digest.toml`.

`deckle save --bookmarklet` prints two bookmarklets: **Save to paper** (above) and **Save recipe**,
which sends the page to the cookbook instead (see below). Both send only the page's address and
title, never its contents, and both need `digest watch` running. Each opens a small Deckle window
that shows what it's about to save; press **Save** there. A page you click a bookmarklet on can
open that window but can't press its button, so no page can add to your reading by itself.
Bookmarklets made before this still work and show the same window.

In the app, **Open the install page** (on the Daily tab's Reading room, the Cookbook's Add page,
and the welcome on first launch) writes `bookmarklets.html` next to `digest.toml` and opens it in
your browser, where each bookmarklet is a button to drag to the bookmarks bar, with a line on how
to show the bar in Safari, Chrome, Edge and Firefox. The web app shows the same buttons in place.
The welcome's Save to paper page watches for your first save and says when it landed; **Settings →
About** shows the welcome again.

The same Inbox takes books: drop an `.epub`, `.docx` or `.kfx` there and it's sent later. The
file's extension decides: `.epub`, `.docx` and `.kfx` are books, and `.webloc`, `.url`, `.txt`
and `.html` are articles. Each book is converted like `deckle run` would (a KFX is copied as it
is) and waits in the outbox with the paper; see below for how it's finished on push. It moves to `Inbox/Sent`, or to `Inbox/Unreadable`
with a `.txt` saying why it couldn't be converted. Without Kindle Previewer the built-in
converter makes the Kindle copy when a Kindle is set up; when nothing set up takes the book, it is still converted and
waits in the outbox for a Kindle, and the file moves to `Inbox/Sent`. A book that needs Previewer
(fixed layout) stays in the Inbox until it's installed.

Recipes have their own folder, `Inbox/Recipes` (made on the first scan): links (`.webloc`, `.url`,
`.txt`) and saved pages (`.html`) dropped there go to the cookbook instead of Your Reading, and
move to `Inbox/Recipes/Sent`, or to `Inbox/Recipes/Unreadable` with a `.txt` saying why. Only
`watch` adds them (not `build`, `run` or `push`). A link it can't fetch yet, such as one that
syncs in before Wi-Fi is up, waits and is retried for a day; a page that's gone (404) or isn't a
recipe goes to `Unreadable` at once. Deckle doesn't guess which kind a link is: the folder you drop it in decides. An iPhone Shortcut pointed
at the iCloud Inbox's `Recipes` folder saves recipes from your phone. `Recipes` is reserved, so a
Kindle named "Recipes" gets no Inbox folder of its own (`watch` says so once). The Save recipe
bookmarklet drops its link there too. See [the cookbook](cookbook.md).

No Kindle plugged in at build time? The edition waits in the outbox and goes over on the next
`push`, or as soon as you plug in while `watch` is running.

One entry that won't go doesn't hold up the rest: the push sends everything else and prints
`not sent: <name>: <why>` for it. It stays in the outbox and is tried again, and named again,
on every push until it goes or you remove it. Only a reader that's unplugged mid-push, one that
can't be written to at all (a drive mounted read-only) or a lost MTP session stops the push,
with one message, and what wasn't sent stays queued. A single book on the reader that's locked
or read-only only costs that book: it's named, with "unlock or delete it". `digest push` exits with an error only then;
`digest run` only when its own edition didn't go (a stop before it went counts, one after
doesn't), so the scheduler doesn't print the paper again for another book's sake. A run also
counts as failed while any connected reader hasn't got the edition, even if another has: the
scheduler's next run is what sends it again, and it sends it again, in place of the copy
already there, to the readers that have it too. When a
paper's edition is queued both as a Kindle book and as a PDF and the one this Kindle takes
fails, the other goes in its place and the failed one leaves the outbox.

Long reads and Inbox books are finished for the Kindle that takes them: the slow conversion
step (Kindle Previewer, or the built-in converter) runs when they're queued, and the push picks PDOC or EBOK for that Kindle (and the per-Kindle
mode you set in the app), adding X-Ray and Word Wise where it ships as EBOK. That step stays
offline: basic X-Ray, no Amazon match, and Word Wise only once its database has been downloaded
by a `deckle run`. If finishing fails, the book still goes over as a personal document with its
cover. The paper itself is always PDOC.

What `watch` does on plug-in is set per Kindle in `digest.toml`: `[sync]` holds the defaults
(`push = true`, `prune = true`, `clippings = false`), and `[sync.devices."<sync id>"]` overrides
them for one device, using the id `deckle devices` shows. Push, prune and clippings share one
connection. `clippings = true` writes the Kindle's highlights as Markdown into the highlights
folder (set it once with `deckle highlights export --to <dir>`, or in **Settings → Kindles**). It
runs once per plug-in, in the same connection as a push or a prune when there is one.

### Photos on a color Kindle

Once Deckle has seen a Kindle with a color screen (a Colorsoft or a Scribe Colorsoft, by its
serial or its name, over USB or in the Devices tab), the paper keeps its photos in color: the
Kindle book, the Scribe PDF, the email and the Morgue's copy. Every Kindle gets the same paper; a
gray one shows the color photos in gray, as it would have anyway. `photos = "color"` or
`"gray"` under `[sync]` settles it for every Kindle, for a Colorsoft Deckle doesn't recognize or
a house without one any more.

### Next edition

Daily opens on [Next edition](#edit-one-edition). Use the paper’s name to switch papers
or open its settings. **Sections** sets the order and sources, **Reading** holds saved
stories, **Editions** shows past issues and **Delivery** sets where they go.

- **The press bar** says when the paper goes to press ("Goes to press at 05:30 · in 14 h 22 m"),
  with the time and the switch for the morning schedule.
- **Skip the next paper** skips the next scheduled paper, once (`deckle digest stop`). The stop is a
  date in `press.json` next to `digest.toml`: it lapses by itself after that morning, and
  **Restart the presses** (`deckle digest stop --undo`) lifts it before. A Mac asleep through
  press time still skips it. **Send today’s paper** overrides a stop (`deckle digest run --force`).
- **The front page** shows the date, lead and a selection of headlines. Saved articles appear
  at once. Deckle checks RSS headlines when you open the tab or bring it to the front, at most
  twice an hour per feed. Weather, the lottery, the horoscope and On This Day fill in at press time.
- **Automatic lead selection** gives local news first choice, then the first
  section in your page plan with a story, saved articles included.
- **The page plan** lists the sections in order with their budgets. Drag a row (or use the
  arrows) to reorder; pick how many stories Your Reading, Local and each feed print. Each edit
  writes `digest.toml` at once, keeping your comments. "About N Kindle pages" comes from the sizes
  of your own past editions (Readership), or from rough defaults until there are some.
- **This week**: how far you read each of the last six papers, from Readership.

`deckle digest next` prints the same view (`--json` for data). It only reads files; `--fetch`
checks the feeds first, under the same twice-an-hour limit.

### Topics and feeds

Each `[[feeds]]` entry is its own section, in order. Besides a plain RSS/Atom `url`, an entry
can take a Google News **topic** (`WORLD`, `NATION`, `BUSINESS`, `TECHNOLOGY`, `ENTERTAINMENT`,
`SPORTS`, `SCIENCE`, `HEALTH`), more feeds in `urls`, and a `full_text` setting. Tick topics in
the Daily tab (**Sections → + Add a section → A news topic**) or write them in `digest.toml`:

```toml
[[feeds]]
name = "Sports"
topic = "SPORTS"
urls = ["https://example.com/more.rss"]   # optional extra feeds, merged in
full_text = "lead"              # true, false or "lead"
# max_items = 5                 # stories; default 5 for a topic, 10 for a plain feed
```

- Every source of an entry (the topic, `url`, `urls`) is merged, newest first, and a story that
  appears in several is printed once (matched by title).
- `full_text = "lead"` is the default for a topic: the top story prints whole, the rest as short
  briefs. `true` prints every story whole, `false` none. A plain `url` entry follows the global
  full-text setting unless you set it.
- **No repeats across sections:** Local, a `[[feeds]]` section and a subscribed paper's section drop
  a story whose title an earlier news section already printed, then refill from their next-newest
  stories. Other places keep their own stories and only record their titles; Your Reading is never
  trimmed or recorded.

#### Feeds on your own network

The Daily fetches only public internet addresses, so a feed can't make your computer open a page
on your network (your router, a NAS, a service on this machine) and print it. A feed, calendar or
subscription you set up at a private address or a local name (`http://192.168.1.20/feed.xml`,
`http://nas.local:8080`) is fetched as before, at exactly that address and port; a link inside it
to anywhere else on your network is refused, and the story says "private address refused".
Anything else on your network goes in:

```toml
[fetch]
allow_private = ["http://nas.local:8080", "http://192.168.1.20"]
```

An address you type yourself (`deckle run http://nas.local/story`, the app's address field) may
be on your network for that one fetch. Links the bookmarklet or the reading inbox sends are
treated like a feed's.

- With `HTTPS_PROXY` or `HTTP_PROXY` set, the proxy fetches the pages and its own rules apply;
  Deckle doesn't check those addresses.
- On an IPv6-only network with DNS64, addresses in `64:ff9b::/96` are judged by the IPv4 address
  inside them. A network that uses `64:ff9b:1::/48` or its own private prefix for NAT64 needs
  `allow_private`.

### Your interests

A topic section gives you everyone's sports. An **interest** gives you yours: "Carolina
Panthers", "Rust", "e-ink readers", "Moore County Schools". Each `[[interests]]` entry is its own
section, and every morning Deckle searches Google News for it (the name in quotes, or your own
`query`), merges in any `also` searches and `feeds`, keeps only the stories whose headline names
the interest, and prints the top story whole with the rest as briefs. Add them in the Daily tab
(**Sections → + Add a section → Something you follow**), from the terminal, or in the file:

```toml
sections = ["reading", "weather", "local", "interests", "feeds", ...]

[[interests]]
name = "Carolina Panthers"      # the section's title; the search is the name in quotes
# query = "\"Carolina Panthers\" NFL"   # your own search instead; Google's OR and -word work
# also = ["Bryce Young"]        # more searches, merged; a story naming one is relevant
# not = ["Florida Panthers"]    # a story whose headline has one of these is dropped
# feeds = []                    # RSS feeds merged in
# max_items = 5
# full_text = "lead"            # top story whole, the rest briefs; true or false
# max_age_hours = 72            # interests move slower than the wires
```

- **Relevance:** Google's search is loose, so a story stays only if its headline (or a feed
  item's description) names the interest or an `also` phrase, as whole words: "Rust" never
  matches "trust". The top story's own text is checked again after it's fetched; one that turns
  out to be about the wrong Rust is dropped and the next is tried.
- **`not`** is the reader's word: "Florida Panthers" keeps the hockey team out. A one-word name
  with everyday meanings ("Rust" is also a surname, a film and what happens to iron) wants its own
  `query`: the card's search field, or `--query` from the terminal.
- **A quiet day** leaves the section out of the paper rather than printing an empty one; the
  build notes "Nothing new about Rust today." A source that failed prints "Unavailable today"
  as any section does.
- Interests sit before your feeds in the starter, so your interest wins a story over Sports.
  Each is a row in the page plan (budget editable there) and in How far you read.
- **With the AI editor on** (`[llm]`), the editor also scores each interest story: about the
  interest, merely mentioning it, or about something else that shares the words. The last kind
  is dropped and the rest are ordered by score; a section with nothing left prints "Nothing new
  about Rust today." Only headlines and excerpts go to the provider, never your `not` list.
- Interests live in each paper's own file, so Dad's paper has Dad's.

```bash
deckle digest interests                       # list them
deckle digest interests add "Rust" --query '"Rust" programming' --also "Cargo"
deckle digest interests remove "Rust"
deckle digest --paper kid-courier interests add "Dinosaurs"
```

The paper noticing what you read and suggesting new interests, and accepting one with a tap on
the Kindle, come in later increments (`docs/superpowers/specs/2026-10-25-interests-design.md`).

### The front page and section fronts

After the lead, the first front-page story of at least 300 words gets a wide slot with
its reading time, estimated at 220 words per minute. The EPUB shows its first photo when
there is one. The remaining headlines sit in two columns in the EPUB, followed by
**Inside today** with links to each section. A section with two or
more stories opens with **In this section**, a list of its stories. Every story ends with
**↩ <Section> · ↩ Front page** links back to the section's front and the paper's front page.

Caveats: the ↩ glyph may not render in every Kindle font (it needs a fallback; check on yours).
The look on e-ink hasn't been checked on a device yet (see `docs/devices.md`). And since the
Kindle records the furthest position you reached, jumping from the front page to a late section
counts every earlier section as reached in *How far you read* (see below).

### Earlier coverage

Deckle checks the previous seven dates in this paper's [Morgue](#the-morgue). When two
headlines in the same news section share at least three significant words and most of
their wording, **Earlier coverage** prints the earlier date and headline under today's
headline. You can compare the two yourself. A match can be wrong, and a renamed story
can slip through. Repeated headlines and recurring features are skipped. Only local
archive files are used, after the optional AI editor has finished.

### The Sunday edition

A paper dated Sunday gets a longer opening on the front page, roughly 180 words instead
of 110. The longest eligible story among the other front-page headlines and the articles
in Your Reading gets the wide slot. Your chosen lead stays in place.

**The week in review** prints up to one headline per day from Monday through Saturday,
favoring each day's lead. Only sections still in the paper count. Missing dates, stories
you left out and headlines already in Sunday's news are skipped. With no eligible
headlines the review stays out. If you play the word ladder, look for the six- or
seven-step **Sunday challenge** on the puzzle page and its answer on Monday.

The date on the paper decides this, including in Live preview. Your delivery schedule stays
the same.

### Other places

Keep up with a relative's town or a trip: each extra place gets its own local news section,
printed right after your own Local and built the same way (its Google News search and any local
feeds, merged, newest first). The search is the place's name unless you give your own. Weather, the almanac and the cover stay on your place. Add places in
the Daily tab (**Sections → + Add a section → Another town**), or in `digest.toml`:

```toml
[[local.places]]
name = "Asheville, NC"          # the section's title
google_news = "Asheville NC"    # optional; empty searches the name
feeds = []                      # local paper RSS feeds, merged in
# max_items = 6                 # stories; default: [local] max_items
```

Each place is its own row in the page plan (its story budget is editable there) and in How far
you read, where a Drop suggestion removes just that place. Turning Local off turns the places off
with it.

### News in another language

Google News has an edition per country and language. Local, each other place, each interest and
each topic feed read the US English one unless you pick another under the section in the Daily
tab (**Language & Region**: Deutschland, España, France, Italia, Brasil, or Custom). In
`digest.toml` it's three keys, Google's own, on any of those sections:

```toml
[[interests]]
name = "Juventus"
hl = "it"                       # language
gl = "IT"                       # country
ceid = "IT:it"                  # edition: country:language
```

On this day reads English Wikipedia unless you give another language's code (`it`, `de`, `pt`,
…). A code that isn't one prints the section as unavailable.

```toml
[onthisday]
language = "it"
```

### How far you read

Each time a Kindle connects (`watch`, `push`, or the Devices tab), Deckle reads the reading
position the Kindle keeps for every edition still on it: the `.yjf` file in the edition's `.sdr`
folder. It does this first in the connection, before prune removes old editions. When an edition
is built, Deckle notes where each of its sections starts. Put together, the Daily tab's
**Editions → How far you read** panel and `deckle digest readership` show, over the last 14
editions, how many you opened, how far in you usually get, and per section how often you got to
it. With 7 opened editions it suggests up to three edits: **Drop it** for a section near the end
you rarely reach, **Move up** for a feed you rarely reach. One click (or `deckle digest readership apply
<n>`) changes `digest.toml`, keeping its comments; **Dismiss** (`… dismiss <n>`) hides one for
14 editions.

- It's on by default (`[sync] readership = true`, per device under `[sync.devices."<sync id>"]`,
  or **Settings → Kindles**). Everything stays in `readership.json` next to `digest.toml`.
- "Got to" means got to or past: the Kindle moves its furthest position on a contents jump too,
  so jumping to *On This Day* counts every section before it as reached. That can hide a Drop
  suggestion, never invent one.
- Editions that went by email only aren't tracked: no KFX is built for them on this machine, so
  there's nothing to compare the position against (`usb_too = true` editions are).

### Deckle noticed

The paper notices what you read and suggests new interests, on this Mac only. Each time your
Kindle connects, Deckle looks at three things: the stories you jumped back to the front from
(the Kindle keeps the last few page jumps in its reading data), the passages you highlighted
in the paper itself (from `My Clippings.txt`), and the authors of the books in progress on your
shelf. A subject that comes up in three stories on two different days within two weeks becomes
a suggestion under **Deckle noticed** in the Editions room, beside How far you read:

> **Bryce Young** · You read 4 stories about Bryce Young in the last 14 days.
> [Add as interest] [Not interested]

- **Add as interest** writes the `[[interests]]` entry (an author gets a narrower search,
  `"Brandon Sanderson" author OR book`) and puts `interests` in `sections` if it wasn't there.
- **Not interested** sets the subject aside for 90 days.
- Nothing changes the paper on its own; a suggestion waits for a click.
- What isn't a signal: how far you read (reading straight through reaches every story),
  highlights in books, and words you looked up.

It's on by default and lives in `interests.json` beside `readership.json` (per paper). Turn it
off in **Paper settings… → Learning what you like** (in the menu under the paper's name) or
with `[learning] enabled = false`. Taps need
`[sync] readership`; highlights are read from the Kindle whenever learning is on.

```bash
deckle digest interests                      # interests, then what Deckle noticed
deckle digest interests accept "Bryce Young"
deckle digest interests dismiss "Bryce Young"
deckle digest interests why "Bryce Young"    # the stories behind it
```

Renaming an interest in the app keeps its history: its readership rows and what Deckle noticed
move to the new name.

**Nudges in the paper** (`[learning] nudges = true`, off by default, or the second checkbox
under Your interests): the paper itself carries what Deckle noticed, as its last pages, one per
suggestion. Each says why and has one link, "Tap here to make Bryce Young a section.", which
opens a confirmation page with one link back to the front. The Kindle keeps the page a jump
was made from, so at the next connection those two jumps add the interest, exactly as the
app's button would, and the run notes "Added Bryce Young to your interests (you tapped it in
the paper)." Turning pages can't accept, and neither can leaving the page by Go To. Kindle
only: other outputs get the paper without these pages. It ships off until a tap has been
confirmed in a Kindle's reading data (see the design spec).

With the AI editor on, the morning build also asks it to name what Deckle noticed, from the
headlines only ("Young" becomes "Bryce Young", with a search that finds him and not every
Young), so the suggestion reads properly and **Add as interest** uses that search. Highlighted
text and your shelf never go to the provider.

### The weather page

The **Weather & Almanac** page has a five-day strip (a picture, the high and low, and a word or
two such as "Showers, pm" or "Frost at dawn"), what it's like right now, and an almanac.
On a Kindle copy made by the [built-in converter](books.md#the-built-in-converter-beta), the
strip is a line a day, its picture first, instead of five columns; every other copy keeps the
columns. The almanac has:

- Sunrise, sunset and daylight, with the change from yesterday.
- The usual first (or last) frost, in the 45 days before it.
- The moon: phase, how much is lit, and the next full or new moon with its traditional name
  (Harvest, Hunter's, Blue Moon; northern hemisphere only).
- An equinox, solstice or clock change in the next 7 days.
- A meteor shower paragraph when one is active.

Only the forecast comes from the network (Open-Meteo, the same single request as before).
**The sun, moon, seasons and showers are worked out by Deckle itself**, so the almanac still prints
when the forecast is down.

The frost dates come from a 30-year climate record (1991–2020) for your place: one request to
Open-Meteo's archive, the first time, cached in `almanac.json` next to `digest.toml`. A place
where frost is rare (under 15 years in 30) gets no frost line.

**Your Day** adds today's events from your calendars, plus one line when rain or snow is likely
during one of them ("Rain likely around 4 PM, during School pickup."). Private and confidential
events print as "Busy". Add calendars in the Daily tab's **Sections → Weather & almanac**, or in
`digest.toml`:

```toml
[day]
calendars = ["~/Calendars/Home.ics", "webcal://p01-caldav.icloud.com/published/2/…"]
max_items = 8
weather_note = true
```

A calendar is an `.ics` file or a private address (`https://` or `webcal://`). To find yours:

- **Google Calendar:** Settings → the calendar → *Integrate calendar* → *Secret address in
  iCal format*.
- **iCloud:** in Calendar, the calendar's share button → *Public Calendar* → copy the link.
- **Outlook:** Settings → *Calendar* → *Shared calendars* → *Publish a calendar* → the ICS link.

A private address lets anyone holding it read that calendar, so Deckle never writes it into its
messages or logs; it shows only the host (`https://calendar.google.com/…`). Calendars are read when
the paper is built and the events go into that edition only. **One exception:** with email delivery
on, the paper (agenda included) passes through Amazon on its way to your Kindle.

### The puzzle page

Near the back of the paper, after the horoscope: **The Mini**, a 5×5 crossword, and a **word
ladder** (one 4-letter word into another, a letter a rung). Up to two of the mini's answers come
from yesterday's headlines, clued as the headline with the word blanked: "Leaf ____ peaks on the
ridge this weekend (Local, yesterday)". The rest are clued from a short dictionary definition.
The next paper prints **Yesterday's answers**: the filled grid and the ladder.

The grids (the mini, the word search and yesterday's answers to both) are printed as pictures
in the EPUB (`images/s<n>-mini.png`, `-search.png`, …): a Kindle sets any HTML table as a
full-width box with a zoom button, which stretched the squares into wide rows. The
PDF edition still draws the grid itself, in vector.

- **Writing on it with a Scribe's pen.** The Kindle book reflows, so the pen opens an Active
  Canvas box or a sticky note (the ✓ and ✗ save or discard it); a Kindle only takes ink
  straight on the page in a PDF copied over USB. To write on the whole paper, crossword
  included, send it to that Kindle as a PDF ([The paper as a PDF on a Kindle
  Scribe](#the-paper-as-a-pdf-on-a-kindle-scribe)). For more puzzles in ink, make a puzzle
  book (`deckle puzzles`; see [Puzzle books](puzzle-books.md)).

- **Check your answers on a Kindle that keeps notes.** Highlight a clue, add a note with your
  answer (case, spaces and punctuation don't matter; for the ladder, highlight its line and write
  the whole path). The next time that Kindle connects (`watch`, `push`, or the Devices tab), Deckle
  reads the notes from `My Clippings.txt`, and the next paper says "You solved 4 of 10". This
  runs whenever the puzzle is in `sections`, even with `[sync] clippings = false` (no highlights
  are exported then). A Kindle Scribe (2024) keeps its notes where they can't be read over USB:
  you get the answers without a score, and the hint line goes away.
- **The same puzzle all day.** Each day's puzzle is made once and kept in `puzzles.json` next to
  `digest.toml` (the last 60 days), so every rebuild, the email copy and tomorrow's answers
  match what you saw. `deckle digest puzzle` prints today's (and yesterday's answers);
  `--json` gives the same as data.
- **Offline.** The words come from a list built into Deckle from Wiktionary and wordfreq (CC BY-SA
  4.0); nothing about your paper leaves your Mac for the puzzle. If a mini can't be made, the
  ladder still prints; if nothing can, the page says "Unavailable today".

It's in the starter config. An existing `digest.toml` doesn't get it on its own: add `"puzzle"`
to `sections`, or switch it on in the Daily tab. Optional settings:

```toml
[puzzle]
ladder = true
theme = true      # clues from yesterday's headlines
```

### The Morgue

Every edition you've had, kept on purpose. A newspaper's morgue is its archive of back issues;
Deckle's is a plain folder, `~/Deckle/Morgue` (next to the Inbox), that you can see, back up or
point at iCloud Drive. The Kindle keeps only the newest three, and the cache folder is the kind
of place a cleaner empties.

- **What's kept.** Each build (`digest build`, `run`, the schedule, the app's Build) copies its
  EPUB into `YYYY/YYYY-MM-DD.epub` with a small `YYYY-MM-DD.json` beside it holding the
  headlines, teasers and each story's text. After conversion the KFX is kept too, for fast
  re-sending, for two weeks. The first time it runs, Deckle also brings in the editions still in
  the cache folder.
- **A year by default.** `[morgue] keep_days = 365` (`0` keeps everything). Only files named
  exactly `YYYY/YYYY-MM-DD.epub`, `.json` or `.kfx` are ever deleted; notes or renamed copies you
  put in the folder are left alone and never listed. A folder that can't be written (iCloud
  offline, a full disk) doesn't fail the paper: the run says "Morgue: couldn't save the edition
  (…)".
- **What's in the files.** The sidecars and EPUBs hold the full text of the "Your Reading"
  articles you saved, not just headlines. If you point the folder at iCloud Drive or another
  synced folder, that text syncs with it.
- **Every edition, in the Daily tab's Editions room.** A month of front pages, each with the paper's name and its
  lead headline; days with no paper are blank, and the next one says "Tomorrow, 05:30". Type a
  word and the days with a match light up, with the matching stories listed. Click a day for its
  weather and lead, how far you read ("You read about 91%, to Local"), how many passages you
  highlighted, and whether it's still on the Kindle, with **Send again**, **Open** and **Show in
  Finder**. The card's footer shows the folder and its size and lets you change the folder.
- **Search.** Every word has to match, ignoring case and accents, in a story's headline, teaser or
  full text: `mill brewery` finds the stories with both, `cafe` finds "Café". From the terminal:
  `deckle digest morgue search mill brewery`, `deckle digest morgue list --month 2026-10`,
  `deckle digest morgue show 2026-10-21`. Add `--json` for data.
- **Send again.** `deckle digest morgue send 2026-10-21` (or the button) queues the kept KFX, or
  converts the kept EPUB first, as `deckle-daily-2026-10-21.kfx`. It goes over the next time a
  Kindle connects and then stays for a week, even though it's older than the newest three; after
  that it's pruned like any other.
- **What the counts are.** "Passages highlighted" counts that edition's highlights in the last
  `My Clippings.txt` read (so it needs the highlights, puzzle or shelf reads on, and a Kindle that
  keeps the file; a Scribe doesn't). "On the Kindle" comes from the reading positions read at the
  last connection. Both live in `morgue.json` next to `digest.toml`, and an edition with no
  record shows no such line.

```toml
[morgue]
folder = "~/Deckle/Morgue"
keep_days = 365
```

### From Your Shelf

A page drawn from your own Kindle, after your feeds: **On your nightstand** (the books you're in the
middle of, how far in, how long since you opened them, and a nudge back into the newest one),
**You highlighted this … ago** (a passage from at least six months back, with your note under it; when nothing that old
qualifies, one at least 30 days old is used instead)
and **Words you looked up this week**.

- **It's as of the last plug-in.** The page says which Kindle and when ("Taken from your Kindle
  (Scribe) when it was last plugged in, Wednesday"). Deckle reads the Kindle when it connects
  (`watch`, `push`, or the Devices tab) and keeps one snapshot per Kindle in `shelf.json` next to
  `digest.toml`. A snapshot older than 30 days isn't printed. A Kindle plugged in while an
  edition is being made waits for the edition to finish with `shelf.json` (a moment), so neither
  loses what the other wrote.
- **KFX, MOBI and AZW3 books, up to three folders down.** A book Deckle can't open (over MTP,
  or a MOBI) shows a title read from its file name, and a percent from the Kindle's own
  progress ("about 15%"). PDFs and text files have no reading position and don't appear.
- **The nightstand works on every Kindle, the Scribe included.** It comes from the reading
  positions the Kindle keeps beside each book. The highlight and the words appear only on Kindles
  that share them: a Paperwhite over USB does; the Scribe 2024 doesn't over USB (#99), and the
  Daily tab says "Highlights and words aren't shared by this Kindle." instead of failing.
- **Percent.** Exact for books Deckle sent and for any KFX on a USB-storage Kindle; a book with
  no known end shows its last-read day without a percent.
- **More than one Kindle.** Each is told apart by its USB serial number, so two Paperwhites keep
  separate snapshots (`deckle devices` shows each one's sync id, `<model>/<volume>#<serial>`).
  If the serial can't be read (an unusual OS setup), a Kindle is known by its model and volume
  name, as before, and two of one model would share a snapshot. Settings written for the older
  id (`[sync.devices."Kindle/Kindle"]`) still apply to every serial-id Kindle of that model.
  Give each Kindle the name the page should use with `[sync.devices."<id>"] name = "Mom's Kindle"`;
  without one the page says "Kindle", or the Scribe's model.
- **What it shares.** The page reads only books, never the Kindle's account. Turn it off for
  one Kindle with `[sync.devices."<id>"] shelf = false`, for all of them under Settings →
  Kindles, or leave `"shelf"` out of `sections`. **Forget what my Kindles shared** on the Daily
  tab (or `deckle digest shelf --forget`) deletes every snapshot.
- **Email.** With email delivery on, the paper (this page included) passes through Amazon.
- **Where the words' definitions come from.** A short definition only from a Word Wise database
  already on this Mac; Deckle never downloads one for this.

It's in the starter config. An existing `digest.toml` doesn't get it on its own: add `"shelf"` to
`sections`, or switch it on in the Daily tab. Optional settings:

```toml
[shelf]
nightstand = true
highlights = true
words = true
hide = []         # titles containing any of these stay off the nightstand

[sync]
shelf = true      # read the books (and what the Kindle shares) when it connects
```

Unlike books, the digest goes online by design: each edition fetches the sources in your config.

## Many papers: one for each Kindle

One Mac can print a separate paper for each Kindle in the house. `digest.toml` stays the main
paper. Each other paper is a file of its own in `papers/` beside it:

```bash
deckle digest papers new --title "The Kid Courier" --for "Maya"   # writes papers/kid-courier.toml
deckle digest papers                                              # lists every paper
deckle digest --paper kid-courier run                             # builds that one now
deckle digest --paper kid-courier schedule --at 07:00 --days sat  # Saturdays at 7
deckle digest schedule                                            # every paper's job, and the watcher
```

A paper's file name, its *slug*, is lowercase letters, digits and dashes (`kid-courier`). Each
paper has its own title, sections, feeds, place, `keep`, export folders, reMarkable and email
`to`, plus three new keys:

```toml
reader = "Maya"                   # who it's for
kindle = "Mom's Kindle"           # only this Kindle gets it (its name or sync id); leave out for any
large_print = true                # a layout for big type (below)
```

- **Shared settings.** `[sync]`, `[reading]` (the Inbox and saved articles) and the email
  account (`from`, `smtp_host`, `smtp_port`, `username`) are household settings. They're set
  in `digest.toml` only, and every paper uses them. A paper file that sets one is refused,
  with a message saying which.
- **Saved articles** print in the main paper only.
- **Bound papers.** A paper with `kindle` set waits in the outbox until that Kindle connects,
  and no other Kindle takes it. `push` says "1 book waits for Mom's Kindle". Name a Kindle
  first with `deckle devices name`. A bound paper doesn't go to a Kobo, PocketBook, reMarkable
  or export folder.
- **Pruning.** Each paper's editions are named `deckle-daily-<slug>-YYYY-MM-DD`. Each paper is
  pruned by its own `keep`, so one paper never removes another's.
- **Per-paper state.** Each paper keeps its own readership and puzzles in `papers/<slug>/`, and
  its Morgue editions in a `<slug>/` folder inside the Morgue.
- **Schedules.** Each paper has its own job. `schedule --at` saves `[schedule] at` (and
  `days`) in that paper's file and installs every paper's job, plus the one watcher. On macOS
  that's a LaunchAgent per paper (`com.casavargas.deckle.digest.<slug>`); on Windows, a task
  (`\Deckle\Digest-<slug>`). A main paper you scheduled before many papers keeps its job
  until you set its time again. `schedule --off` removes everything; with `--paper`, only that
  paper's job.
- **After an update.** The watcher notes which build it started from (`watcher.json`, next to
  `digest.toml`). When the app opens and the watcher's program has been replaced since, or the
  watcher predates that note, the app restarts it, so a new bookmarklet route works straight
  away instead of after the next login.
- **Large print.** `large_print = true` lays the paper out for big type: nothing smaller than
  the body text, bigger headlines, heavier rules, the five-day forecast as a list (one day a
  line), and one photo a story. Set the text size on the Kindle itself (Aa). It applies to
  every book on that Kindle.
- **For now:** the `digest morgue` commands work on the main paper only. The app's Your papers
  is coming.
- **Removing a paper:** delete its file, then run `deckle digest schedule --at …` for any
  paper (or `--off`) so its job goes too.

## The title's typeface

The paper's name is drawn on the cover, and at the top of the PDF edition, in one of ten faces
that come with Deckle. The app shows each with your paper's name in it, under **Paper settings →
Masthead** (the paper menu on the Daily tab). In `digest.toml` it's `masthead`:

```toml
masthead = "consent"   # the default: Manufacturing Consent
# Blackletter: "consent", "grenze" (Grenze Gotisch), "pirata" (Pirata One), "texturina",
#              "unifraktur" (UnifrakturMaguntia, the old default; "blackletter" still means it)
# No blackletter: "playfair", "bodoni", "caslon" (Libre Caslon Display),
#                 "serif" (Old Standard Bold), "sans" (Inter Bold)
# Or the path to a .ttf file, e.g. "~/Fonts/Fraktur.ttf"
```

- Every face is under the SIL Open Font License; each licence is beside its font in
  `crates/deckle-digest/fonts`.
- Only the title changes: the date band, the ears and the headlines keep their own faces.
- A file must be **TrueType (`.ttf`)**; `.otf` and `.ttc` aren't read.
- A missing file, one that isn't TrueType, or a face without a letter of your title falls back
  to Manufacturing Consent, then to Old Standard when that lacks a letter too, and the run says
  why ("Masthead font: …"). The paper still comes out. The app marks the faces that can't draw
  your title.
- **Inside the book the title is your Kindle's own font**, because a Kindle sets the text in the
  font you picked on it (Aa → Font). This setting can't reach that.
- A long read's "Deckle Reads" cover uses Manufacturing Consent.

## Email to Kindle (opt-in)

With no cable, the paper can arrive over Wi-Fi: `digest run` emails its EPUB to your Kindle's
Send-to-Kindle address (`…@kindle.com`) through your own mail account. This one is labelled
because the paper then goes through Amazon, which converts it with its own typesetting. Long reads
and Inbox books stay on USB, where they get X-Ray and Word Wise.
(`docs/superpowers/specs/2026-10-21-send-to-kindle-email-design.md`)

1. Uncomment `[email]` in `digest.toml` (or fill in the **Delivery → Email to Kindle** on the Daily tab):
   `to`, `from`, `smtp_host`, `smtp_port` (587 STARTTLS or 465 TLS; plain-text SMTP is refused),
   `username`. `to` must end in `@kindle.com` or `@free.kindle.com`.
2. Save the password in the system keychain: `deckle digest email password` (asks without echo;
   `--stdin` for scripts), or the card's password field. It's never written to `digest.toml`.
   Gmail and iCloud need an app password, made with 2-step verification on:
   [Google](https://myaccount.google.com/apppasswords),
   [Apple](https://support.apple.com/en-us/102654).
3. Add the `from` address to Amazon's Approved Personal Document E-mail List (*Manage Your Content
   and Devices → Preferences → Personal Document Settings*), or Amazon drops the email.
4. `deckle digest email test` (or **Send a test**) sends a one-page EPUB. Then set
   `enabled = true`.

```sh
deckle digest email password [--stdin]   # save the SMTP password in the keychain
deckle digest email test                 # a one-page test EPUB to your Kindle
deckle digest email forget               # delete the keychain entry
```

- **As a PDF to write on** (`pdf = true`, or **Send it as a PDF to write on** on the card): the
  email carries the Kindle Scribe PDF ([below](#the-paper-as-a-pdf-on-a-kindle-scribe))
  instead of the EPUB, so Amazon delivers it as a PDF the pen writes straight onto rather than
  converting it into a Kindle book. Every Kindle on that address gets the PDF. The 45 MB cap
  still applies; photos are gray unless there's a [color Kindle](#photos-on-a-color-kindle). Not yet checked on a device: email one paper and draw on it
  before relying on it.

When the email goes out, the paper skips the USB outbox (`usb_too = true` sends both, so two
copies). When it fails (no password, login refused, no network, over 45 MB), the paper is queued
for USB as before and the run's report says why. `--to <folder>` and `digest push` never email.

- **Emailed papers pile up in the Kindle's Docs.** Amazon gives Deckle no way to delete them, so
  `keep` only prunes USB editions; clear old ones in
  [Manage Your Content and Devices](https://www.amazon.com/mycd).
- **The keychain entry** is `com.casavargas.deckle.smtp`, account `<username>@<smtp_host>`. With no
  keychain at all (Linux without Secret Service, CI), `DECKLE_SMTP_PASSWORD` is read instead and
  the report says so.
- **macOS dev builds:** the scheduled run uses the app's own signed binary, which reads the entry
  the app wrote with no prompt. A separately built and signed `deckle` (e.g. `cargo install`)
  makes macOS ask once whether "deckle wants to use your confidential information": choose
  **Always Allow**, or the 5:30 run waits on that dialog.

## Papers you subscribe to

If you pay for a newspaper's website, the Daily can sign in as you and read its full articles.
Most small-town US papers run on BLOX (TownNews): sign in once
(`deckle digest subscribe`) and the paper's stories print in full. A story your plan doesn't
cover, or one the site withholds, prints as a stranger sees it, with a note saying why. Any other
site's stories print as a stranger would see them: a free story in full, and a story the site
withholds as a headline with a note saying why. A saved article the site withholds waits in Your
Reading without using up its tries.
(`docs/superpowers/specs/2026-10-25-publisher-subscriptions-design.md`)

Add the account to `digest.toml` (one block per site; the password is not stored here):

```toml
# A newspaper you subscribe to: the paper signs in as you to read its full articles. The
# password is not stored here; it goes in the system keychain. One block per site.
# [[subscriptions]]
# site = "yourpaper.com"          # just the host, no https:// or path
# username = "you@example.com"
```

Print the paper's own sections as a group in your paper with `[[subscribed]]` (in `digest.toml`
or a paper's file under `papers/`; the site should also have a `[[subscriptions]]` account):

```toml
# Print a subscribed newspaper's own sections in full, as a group in the paper. The site
# should also be in [[subscriptions]] above. Sections for a BLOX site: news, sports, opinion,
# obituaries, business, lifestyles.
# [[subscribed]]
# site = "yourpaper.com"
# name = "Your Paper"             # optional heading; the site is used without it
# sections = ["news", "sports"]   # in print order
# max_items = 8                   # per section; defaults to [local] max_items
# max_age_hours = 48              # defaults to [local] max_age_hours
```

The group prints as its own section, in file order, with each story's kicker carrying the
paper's name. `max_items` is stories per section and `max_age_hours` the age window; both
default to `[local]`'s. The `subscribed` section sits in `sections` right after `local` (add or
move it there like any other), and the **Print this paper** switch on the Subscriptions card adds
the block and lets you tick its sections and set the stories per section. A story already printed
by an earlier section is skipped (other places excepted: they keep their own stories), so the paper
doesn't repeat itself; each section asks the site for five stories beyond its budget to refill from.

Removing a subscription on the card drops this paper's group only. Another paper's file under
`papers/` keeps its `[[subscribed]]` block, and that paper then prints the group as a stranger
sees it, with the note below.

If the site has a `[[subscribed]]` block but no account in `[[subscriptions]]`, the edition says so
("No subscription for <site> in digest.toml") and the stories print as a stranger sees them.

```sh
deckle digest subscribe                     # list your sites and their state
deckle digest subscribe yourpaper.com --username you@example.com
                                            # add or update the account, ask for the password
                                            # without echo, save it, sign in once
deckle digest subscribe yourpaper.com --stdin   # read the password from one line of stdin
deckle digest subscribe yourpaper.com --test    # sign in only, to check the password
deckle digest subscribe yourpaper.com --forget  # remove the account, keychain entry and session
```

The same fields are in **Daily → Sections → Subscribed papers**: site, username, a write-only
password, **Save password**, **Test sign-in** and **Remove**. `deckle digest lint <url>` prints
`signed in as <user> at <site>` (or why it couldn't) before its usual report.

- **The password** lives in the system keychain: service `com.casavargas.deckle.site`, account
  `<username>@<site>`. With no keychain at all (Linux without Secret Service, CI),
  `DECKLE_SITE_PASSWORD_<SITE>` is read instead: the site uppercased, anything that isn't a letter
  or digit as `_` (`DECKLE_SITE_PASSWORD_GAZETTE_EXAMPLE`).
- **The session** (the cookies from signing in) is kept in `sessions/<site>.json` beside
  `digest.toml`, one file per site, readable only by you, and only ever sent to the site over
  HTTPS (a plain `http://` link is fetched signed out). Delete it to sign out; the next run signs
  in again. `--forget` deletes it too, and works without a keychain (there is just no password to
  delete).
- **The site** must be a bare host: no user name, port or trailing dot (`yourpaper.com`).

## Export folders: an iPad, a Kobo, a Boox, any folder

The paper doesn't have to go to a Kindle. Each `[[export]]` folder gets every morning's edition
as an EPUB, plugged in or not, and keeps the newest few. An iCloud Drive folder puts it in an
iPad's Files app (tap it to open it in Books); a Dropbox or Google Drive folder reaches a Boox.
(`docs/superpowers/specs/2026-10-23-other-readers-design.md`)

**A Kobo without the cable.** A Kobo linked to Dropbox
([Kobo's steps](https://help.kobo.com/hc/articles/360033830114)) fetches what's in Dropbox's
`Apps/Rakuten Kobo` folder when you tap **Sync**. Point an export there with `format = "kepub"`
and the paper is waiting each morning after one tap. Picking that folder in the app sets the
KEPUB and gray photos for you. Pruning only cleans the Dropbox folder: an edition the Kobo already
fetched stays on the Kobo until you remove it there. Not yet checked on a Kobo
(`docs/devices.md`).

```toml
[[export]]
name = "iPad"
dir = "~/Library/Mobile Documents/com~apple~CloudDocs/Deckle Daily"
format = "epub"                  # or "kepub" for a Kobo; "pdf": laid out for one screen (below)
photos = "color"                 # or "gray" for an e-ink reader
keep = 7                         # editions kept in the folder; 0 keeps all
books = false                    # also the long reads, not only the paper
```

Or use **Delivery → Export folders** on the Daily tab: **+ Add a folder** opens on iCloud Drive
on a Mac.

- **Color.** With any `photos = "color"` export, the stories' photos are kept in color and the
  run also writes a color edition beside the paper (`color/` in the build folder). The Kindle's
  paper, the Morgue and email still get the grayscale one, unless there's a
  [color Kindle](#photos-on-a-color-kindle).
- **No Kindle Previewer needed.** Without Previewer and with no Kindle set up, `digest run`
  still builds the paper and puts it in the export folders, says "no Kindle copy" in its notes,
  and queues nothing for a Kindle. Long reads then print inside the paper, unless an export takes
  them (`books = true`). With Previewer installed, the Kindle gets its copy (under the default,
  made by the built-in converter, with Previewer for what it can't do); without it, the
  built-in converter (beta) makes the copy when a Kindle is set up (named, seen by the app, or
  plugged in) or the setting is the built-in converter on its own
  ([cli.md](cli.md#kindle-conversion)).
  That copy shows the weather strip a line a day ([the weather page](#the-weather-page)); under
  the **Kindle Previewer when installed** setting its report says "convert: made by the built-in
  converter (beta); Kindle Previewer is not installed". A folder that can't be written is a line
  in the report, unless nothing took the paper (no folder, outbox or email): then the run fails,
  and the Docker daemon tries again in 15 minutes.
- **Only the morning run exports.** `digest run` does, like email; `digest build` and
  `--to <folder>` don't.
- **Pruning** only removes `deckle-daily-YYYY-MM-DD.epub` files beyond `keep` (`.kepub.epub` in a
  KEPUB folder, `.pdf` in a PDF one); long reads and anything else in the folder stay.
- **A folder that's missing** is made when its parent exists. When the parent is missing too
  (iCloud Drive turned off), the run's report says so and the paper still ships everywhere else.

## KOReader over Wi-Fi

KOReader runs on Kobos, PocketBooks, Boox tablets, reMarkables and jailbroken Kindles. Deckle
can serve it two things over your home network (KOReader hub design,
`docs/superpowers/specs/2026-10-30-koreader-hub-design.md`):

- **A catalog (OPDS):** today's paper, the last two weeks of papers, and the books waiting for
  your e-readers, each as an EPUB or, for a Kobo, a KEPUB. In KOReader: Search → OPDS catalog → +,
  with the catalog URL, the username and the password.
- **Progress sync:** KOReader's own sync, pointed at this computer instead of the internet.

Turn it on in Delivery → **KOReader over Wi-Fi**, choose a password, and copy the two URLs the
card shows. Or from the command line:

```toml
[reader_server]
enabled = true
port = 47220                     # the default
username = "deckle"
```

```sh
deckle reader-server password    # asked for without echo; only its MD5 is kept
deckle reader-server status      # on or off, and the URLs to type into KOReader
```

- The watcher serves it, so the app (or `deckle digest watch`) has to be running. Changes apply
  within a tick, no restart.
- The password's MD5 is kept in `reader-server.json` beside `digest.toml`, readable only by you.
  KOReader's sync protocol sends exactly that MD5, so treat the file like a password.
- It's plain HTTP on every network interface. Use it at home or over Tailscale, never open to the
  internet. `DECKLE_READER_SERVER_BIND` limits the address it listens on.
- Five wrong passwords from one address are free; after that the address waits 1 s, then 2,
  4, … up to five minutes, and each is logged with the address. Other readers are never kept
  out by it.
- **Progress sync:** in KOReader, Tools → Progress sync → Custom sync server, the sync URL; then
  Log in with the same username and password (registering is closed: the account is Deckle's).
  Each position lands in the paper's Readership, as `koreader/<device id>`, to the section, or
  for any other book on From Your Shelf under the reader's name. KOReader names a book by the
  MD5 of its file; Deckle remembers that for every file it hands over (the catalog, a Kobo's or
  PocketBook's drive, an export folder) in `koreader-documents.json`. For a book that came from
  elsewhere, turn on KOReader's "Send document metadata" so Deckle learns its title. Positions
  are kept in `koreader-sync.json`.
- Not yet checked with KOReader on a real device (`docs/devices.md`).

### calibre's wireless connection: books over Wi-Fi

KOReader has a built-in way to take books from calibre over Wi-Fi (Tools → calibre → Connect).
Deckle can answer it instead of calibre, so a book gets to the reader with no cable and no
plugin (calibre bridge design, `docs/superpowers/specs/2026-10-31-calibre-bridge-design.md`).

In the app, turn on **KOReader's calibre connection** in the Daily tab's Delivery, then send books
from **Settings → KOReader → Over Wi-Fi**. Every reader that has connected is listed there with
its books and free space. **Send books…** picks from the Books tab's library (Deckle's, calibre's
and your folders'), and **Remove** takes a book off.

```toml
[wireless]
enabled = true
port = 9090                      # calibre's own; pick another if calibre's wireless server is on
discovery = true                 # answer readers looking for calibre on the network
library_name = "Deckle"
paper = true                     # the newest paper when a reader connects; it keeps three
```

```sh
deckle wireless password         # optional; the reader is asked for it (--clear for none)
deckle wireless queue any ~/Books/dune.epub      # or the reader's name, e.g. "KOReader (Kobo_frost)"
deckle wireless queue any notes.docx --as-is     # --as-is: the file exactly as it is
deckle wireless remove "KOReader (Kobo_frost)" "Frank Herbert/Dune - Frank Herbert.epub"
deckle wireless status           # listening or not, the address, readers seen, what's queued
```

- **First time:** on the reader, choose an inbox folder (Tools → calibre → Wireless settings),
  then Connect. It finds Deckle by itself. If it can't (calibre holds the broadcast ports, or
  Deckle runs in Docker without host networking), type the address the card shows into Wireless
  settings → Server address.
- **What goes:** a book is made ready the way a Kobo gets it. Word, PDF, text and Markdown files
  are imported, and every EPUB is cleaned, but it stays an EPUB, since KOReader reads EPUB as
  it is. It lands as `<author>/<title> - <author>.epub` in the inbox folder, and KOReader records
  it for its calibre search with the book's calibre id, title, authors, series and tags.
- **When it goes:** books go as soon as the reader connects, or within a couple of seconds if
  it's already connected.
- **The paper:** with `paper` on, a reader that connects gets the newest edition of the main
  paper in `Deckle/`, once. Deckle's papers beyond the newest three are taken off. Other books
  in that folder are left alone.
- **One reader at a time,** as with calibre. A second one is told Deckle is busy. A session ends
  after 15 minutes with nothing to do, or when the reader disconnects.
- **The password** is kept as is in `wireless.json` beside `digest.toml`, readable only by you,
  because calibre's challenge needs it. Only addresses on your home network are answered. It's
  optional, but it is what keeps other devices on your network from taking the connection:
  without one, any of them can connect as a reader and keep yours waiting. Five wrong passwords
  from one address are free; then that address waits, doubling up to five minutes.
- **Connecting:** a reader has 10 seconds to finish connecting (and give the password), and
  until it has, it doesn't hold the connection, so a device that connects and says nothing keeps
  no one out. Four can be connecting at once, one per address. The same reader reconnecting
  after a Wi-Fi drop takes over its old session.
- **Limits:** a reader's book list may name up to 50,000 books, and Deckle remembers the last 32
  readers it has seen.
- **If calibre's own wireless server is on,** it already has port 9090 and the broadcast ports:
  give Deckle another port and type the address on the reader, or turn calibre's off.
- **Who runs it:** the watcher, like the reader server. `deckle wireless serve` runs it in the
  foreground instead.
- **Checked** against KOReader's own calibre client (its `wireless.lua`, run on LuaJIT in CI), not
  yet on a real reader (`docs/devices.md`).

## KOReader plugins

With a Kobo, PocketBook or jailbroken Kindle plugged in (or `--from <folder>`, a copy of its
drive), Deckle manages KOReader's plugins, in **Settings → KOReader** or from the command line
(`docs/superpowers/specs/2026-10-31-koreader-plugins-design.md`):

```sh
deckle koreader plugins list                      # built in and added, on or off, and patches
deckle koreader plugins install owner/repo        # newest release, else the default branch
deckle koreader plugins install ./thing.koplugin.zip
deckle koreader plugins update appstore           # again from where it came from
deckle koreader plugins remove appstore
deckle koreader plugins rollback appstore         # the copy the last change kept
```

- Install and update show what they'll write and ask first (`--yes` for scripts). Plugins run
  code on your reader: install what you trust.
- An archive must hold exactly one `<name>.koplugin` folder (or be a repository whose top is the
  plugin) with a `main.lua`, nothing outside it, and under 20 MB unpacked.
- KOReader's built-in plugins are never replaced or removed. On a reader they share the
  `plugins/` folder with yours, so Deckle tells them apart by KOReader's own list of built-in
  names, in any letter case (a reader's storage ignores case).
- What a change replaces or removes is kept in `deckle-backup/plugins/` in KOReader's folder,
  and where each plugin came from in `deckle-plugins.json` beside it.
- `deckle koreader backup` now includes your added plugins and `patches/`, and
  `restore --settings` puts them back.
- **On and off:** `deckle koreader plugins enable|disable <name>`. KOReader rewrites its settings
  when it closes, so Deckle doesn't edit them over USB: it leaves the change in
  `deckle-pending.lua`, the Deckle plugin applies it when KOReader starts and asks for a restart,
  and `list` shows it as waiting until then. This needs the Deckle plugin on the reader.
  `deckle koreader plugins patches on|off` switches every patch at once, directly.
- KOReader loads new plugins at its next start.

### The plugin store

**Settings → KOReader → Plugin store**, or `deckle koreader store …`:

```sh
deckle koreader store list                        # Deckle's Recommended list
deckle koreader store search dictionary           # GitHub's koreader-plugin topic
deckle koreader store show owner/repo             # its README and newest release
deckle koreader store install bookends            # by name or repository
deckle koreader store updates                     # installed plugins with a newer release
```

- **Recommended** is a short list in Deckle's repository
  (`crates/deckle-core/koplugin/recommended.json`), each plugin pinned to a release and its
  SHA-256. Installing one downloads exactly that file and refuses it if a byte differs, so it's
  what was reviewed; it updates when the list moves its pin. A weekly check makes sure every pin
  still downloads and matches. The app fetches the newest list, and uses the one built into this
  Deckle when it can't.
- **Discover** searches GitHub for repositories with the `koreader-plugin` topic, by stars or by
  last update, labeled **Not reviewed**: read the details (the README) first. Installing one takes
  its newest release (or its default branch) through the same checks as any install.
- **Updates:** for each plugin Deckle installed from GitHub, the store says when there's a newer
  release (for a Recommended one, a newer pin). Nothing updates by itself.
- The store goes online only while it's open, or when you run a `store` command, and nothing
  about your reader or books is sent. GitHub's answers are kept for an hour. Without a token
  GitHub allows about 60 requests an hour; `DECKLE_GITHUB_TOKEN` (any token, read access to public
  repositories) raises that, and goes only to GitHub's API.
- Patches aren't in the store yet; plugins are.

### The Deckle plugin: the paper by itself

```sh
deckle koreader plugins install deckle
```

installs Deckle's own plugin, which fetches today's paper from **KOReader over Wi-Fi** (turn that
on first) with no taps:

- when the reader wakes with Wi-Fi on, when it joins Wi-Fi, and when the file browser opens, at
  most every ten minutes and never while a book is open;
- or from **Tools → Deckle → Get today's paper**.

It asks Deckle what today's paper is, skips it if it's already there, downloads it into
`Deckle/` in KOReader's home folder, checks its size and SHA-256, says "Today's paper is here",
and keeps the last three papers it fetched (Tools → Deckle → Papers kept). A Kobo gets KEPUB.

- No reader can wake itself on a timer, so the paper arrives when you pick the reader up. **Turn
  Wi-Fi on when waking, to fetch** (off by default; it costs battery) makes waking enough.
- Deckle writes the plugin's settings to `settings/deckle.lua`: the server's address, the
  username and the password's MD5, never the password. Installing again updates those and keeps
  the rest. `DECKLE_READER_SERVER_URL` sets the address it's given.
- With several papers, it fetches the household's main paper (`digest.toml`'s).
- **Tools → Deckle → Use Deckle for progress sync** points KOReader's progress sync at Deckle
  (server, username and key), after asking. Automatic sync stays as you set it.

## Kobo

A Kobo gets the paper too, with no Kindle Previewer: plug it in once (or keep it plugged in for
`digest run`, `digest push` or `digest watch`) and Deckle remembers it. From then on each
morning's edition is also queued as an EPUB, and goes over the next time the Kobo is connected,
as a KEPUB in a `Deckle/` folder of its own, so the Kobo shows page counts and reading
statistics for it. Eject the Kobo to see the new paper: it only looks for books after an eject.
(`docs/superpowers/specs/2026-10-23-other-readers-design.md` §8)

- **Long reads and Inbox books** go along as KEPUBs too. An Inbox book is converted for the Kobo
  first; when no Kindle copy is made (no Previewer and no Kindle set up), or the Kindle copy is
  refused, the Kobo's is enough for it to leave the Inbox.
- **`keep`** prunes the Kobo the same way: only `Deckle/deckle-daily-*.kepub.epub` beyond the
  newest `keep`; nothing outside `Deckle/` is touched.
- **Highlights and From Your Shelf.** `[sync] clippings = true` exports the Kobo's highlights and
  notes as Markdown, as for a Kindle (`deckle highlights export --to <dir>` works with a Kobo
  plugged in and no Kindle). From Your Shelf prints the books you're reading on it with the
  percent the Kobo keeps, and a past highlight. A Kobo has no looked-up words list, and no
  readership report yet.
- **The database** (`.kobo/KoboReader.sqlite`) is copied out and the copy read; the Kobo's own
  file is never opened.
- **Books by hand:** `deckle run book.epub` (or `.docx`, `.pdf`, `.txt`, a URL) with a Kobo and no
  Kindle plugged in sends it to the Kobo, cleaned and as a KEPUB.
- **Per device:** a Kobo's sync id is `kobo/<serial>` (`[sync.devices."kobo/N418…"]`).
- **Other mount points:** `DECKLE_MOUNTS` (a path list, as `PATH` is written) replaces the places
  Deckle looks for a drive.

The Kobo support is built against Kobo's files as the e-reader community documents them and
tested on a simulated drive; it hasn't been checked on a Kobo yet (`docs/devices.md`).

## PocketBook

A PocketBook works like a Kobo, with plain EPUB: plug it in once and each morning's edition, the
long reads and Inbox books go over as EPUBs into its `Deckle/` folder, pruned to `keep`
(`Deckle/deckle-daily-*.epub` only). `deckle run book.epub` with a PocketBook and no Kindle
plugged in sends it there. No Kindle Previewer is needed. Its sync id is `pocketbook/<volume>`.

Highlights and From Your Shelf don't read a PocketBook yet. Deckle knows one by its `system/`
folders (`system/explorer-3/`, or `system/config/` with `system/profiles/`, and no `documents/`);
like the Kobo, it hasn't been checked on a real one (`docs/devices.md`).

Deckle remembers every Kobo and PocketBook it has seen in `readers.json` beside the app's
`devices.json`; while that names one, `digest run` queues the paper for it, plugged in or not.

## The paper as a PDF on a Kindle Scribe

Each Kindle takes the paper as the Kindle book (the default) or as a PDF laid out for a Kindle
Scribe's screen (1860 × 2480), the one kind of file its pen writes straight onto. The PDF is the
[PDF edition](#the-pdf-edition-and-a-remarkable): fixed pages, the paper's fonts, the crossword
grid in its place, gray photos (in color with a [color Kindle](#photos-on-a-color-kindle)).

- **Choose it per Kindle:** on its **This Kindle** page in the Devices tab, **Send the paper
  as → PDF to write on** (beside its Name), or `deckle devices paper pdf` with it plugged in
  (`--kindle <name or sync id>` for one that isn't, or with several connected; `book` goes
  back). It's saved as `paper = "pdf"` under `[sync.devices."<id>"]` in `digest.toml`, and
  starts with the next edition.
- **How it goes:** while any Kindle asks for it, each run also makes the Scribe PDF and queues
  `deckle-daily-<date>.pdf` beside the Kindle book. A Kindle set to PDF gets the PDF, any other
  the book, and the one not sent is dropped when the other goes. Over USB (mass storage or
  MTP), like the book.
- **By email instead:** `pdf = true` under `[email]` attaches the PDF instead of the EPUB, for
  every Kindle on that address ([Email to Kindle](#email-to-kindle-opt-in)).
- **Pruning** counts the PDFs with the books toward `keep`, and removes an old PDF with its
  `.sdr` folder, which is where the Scribe keeps its ink.
- **What you give up:** text size, Word Wise and X-Ray, and the puzzle check (it reads notes
  on highlighted clues, which a PDF's ink isn't).

## The PDF edition and a reMarkable

The paper can also be a PDF laid out for one screen: the page is the screen's size, so nothing is
zoomed or panned, and the masthead, the weather strip, the photos and the crossword grid keep
their places. It has an outline (front page, sections, stories) and the front page links to each
section. The text is the paper's own fonts, so it can be searched and copied.
(`docs/superpowers/specs/2026-10-23-pdf-edition-design.md`)

Screens: `remarkable-2` (the default), `remarkable-paper-pro`, `remarkable-paper-pro-move`,
`ipad`, `a5`, `kindle-scribe`.

- **In an export folder:** `format = "pdf"` and `screen = "…"` in an `[[export]]` block, or **As:
  PDF** on the Daily tab's Delivery → Export folders. Pruning counts `deckle-daily-*.pdf` there.
- **To a reMarkable**, over its USB web interface (no account, no cloud): turn on *Settings →
  Storage → USB web interface* on the tablet, then

  ```toml
  [remarkable]
  enabled = true
  screen = "remarkable-2"          # or remarkable-paper-pro, remarkable-paper-pro-move
  books = false                    # also the long reads, as EPUBs
  ```

  or **Delivery → reMarkable** on the Daily tab. Each morning's PDF waits in its own outbox and is
  uploaded the next time the tablet is plugged in and answers (`digest run`, `push` or `watch`).
  The photos are gray on a reMarkable 2 and in color on a Paper Pro (`photos = "gray"` or
  `"color"` overrides it). A file the tablet already shows is not sent twice.
- **Over Wi-Fi:** the tablet's web interface answers only on the USB cable out of the box. If
  you've put it on your network (the community `webinterface-wifi` tweak, or an SSH port
  forward), set `address = "http://<the tablet's address>"` under `[remarkable]`, or **Address**
  on the card; Deckle asks there instead. `deckle devices` shows the tablet when it answers.
- **Books too:** `deckle run --to remarkable book.epub manga.cbz`, or **Send to reMarkable** on
  the app's Inbox. A comic goes as an image-only PDF fitted to the screen; anything else as an
  EPUB. They wait in the same outbox and go with the next push.
- **Over SSH** (`transport = "ssh"`): instead of the web interface, Deckle writes the paper
  straight into the tablet's document folder, in a **Deckle** folder, over Wi-Fi as well as
  the cable, and **prunes** old papers there (`keep`), which the web interface can't. Every
  reMarkable has an SSH login; the password is on the tablet under *Settings → Help → About →
  Copyrights and licenses* (the "GPLv3 Compliance" lines). Save it once with
  `deckle digest remarkable password`, check with `deckle digest remarkable test`, and set
  `ssh_host` to `10.11.99.1` (the cable) or the tablet's Wi-Fi address. The tablet's host key
  is trusted the first time and pinned in `remarkable-hostkey.json` beside `digest.toml`; a
  key that changes stops the send until you delete that file.
  - **What it costs:** the tablet's reader (xochitl) only notices new files when it's
    restarted, which takes a few seconds and closes whatever you were writing. Deckle restarts
    it only when nothing on the tablet has changed for ten minutes; otherwise the paper is on
    the tablet, shows after the next restart, and Deckle tries again on its next push.
  - **Wi-Fi:** SSH answers only on the cable out of the box on a Paper Pro and on a
    reMarkable 2 past OS 3.20; reMarkable's own `rm-ssh-over-wlan on`, run once over the cable,
    opens it on your network. That's a setting you change on the tablet; Deckle never runs it.
  - **Paper Pro, Paper Pro Move, Paper Pure:** on these, SSH exists only after reMarkable's
    **Developer Mode, which factory-resets the tablet and ends warranty support.** That is
    your decision, made on the tablet; Deckle never turns it on, never asks you to, and doesn't
    recommend it. The USB web interface works on every model without it.
  - Deckle runs nothing else on the tablet: it reads and writes document files, marks its
    own old papers deleted, and restarts the reader. No account, no cloud.
- **Without the tablet's cloud:** Deckle never signs in to reMarkable's cloud. If you'd rather
  pull than push, an export folder in Dropbox, Google Drive or OneDrive (`[[export]]`,
  `format = "pdf"`, `screen = "remarkable-2"`) shows up in the tablet's own integration for that
  service, which reMarkable says works without a Connect subscription; open it there and tap
  the paper to import it.
- **No pruning on a reMarkable:** its USB web interface can't delete, so older papers stay on the
  tablet until you remove them there.
- **No Kindle Previewer needed** for either.

The reMarkable side is built from how its USB web interface is known to work (`GET
/documents/`, `POST /upload` at `10.11.99.1`) and tested against a stand-in; it hasn't been
checked on a tablet yet (`docs/devices.md`). The page sizes for each screen are checked there
too.

## Reading data into calibre

Deckle can write what your readers say about each book into your calibre library (calibre bridge
design, `docs/superpowers/specs/2026-10-31-calibre-bridge-design.md` §5): how far you got,
whether you finished, when you last read it, and KOReader's stars. It goes into calibre columns
you choose, only through calibre's own `calibredb`, and never over a value you set in calibre.
It's off until you turn it on.

In the app: Settings → Library → **Reading data into calibre**.

1. Choose a column for each piece you want: an integer or decimal column for progress, a
   yes/no column for read, a date column for last read, a rating (or integer) column for the
   stars. No columns that fit? **Create the usual ones** adds `#deckle_progress`, `#deckle_read`,
   `#deckle_last_read`, `#deckle_rating` and `#deckle_highlights` (shown as Markdown). That
   changes the library, so close calibre first.
2. Read **Next batch**: every value it would write, before and after. Books matched only by
   title and author wait for a **Yes**, once. Values you set in calibre are listed as left alone.
3. Turn it on. The watcher writes once a minute at most, after a reader has been read.

```sh
deckle calibre status            # the library, calibredb, the columns, the next batch
deckle calibre create-columns    # calibre closed
deckle calibre map progress deckle_progress    # or read, last_read, rating, highlights; `none` to stop
deckle calibre preview           # the next batch; `deckle calibre confirm 1` (or all) for matches
deckle calibre on                # the watcher writes; `deckle calibre write` writes now
```

- **Where it comes from:** a Kobo's database and KOReader's sidecars, read as the reader is
  plugged in, and KOReader's progress sync to Deckle. These are kept in `reading-log.json`
  beside `library.json`. A book Deckle can find calibre's id in (any book calibre put on the
  reader) is matched exactly. Any other book is matched by title and author, and asked about
  once.
- **Each column holds:**
  - **progress:** only goes forward, unless you start a book again (it was marked read, and now
    the reader says it isn't);
  - **read:** finished or not;
  - **last read:** when you last opened it;
  - **stars:** KOReader's own (a Kobo doesn't share its stars).
- **calibre open:** calibre won't let another program change a library it has open, so a batch
  waits and says so. Either close calibre, or turn on calibre's content server and give Deckle
  its address with the library's id (`http://localhost:8080/#Calibre_Library`, or
  `deckle calibre server <url> --username <name>`). A password goes in the system keychain
  (`deckle calibre password`) or `DECKLE_CALIBRE_PASSWORD`.
- **What it remembers:** what it last wrote, in `calibre-writeback.json` beside `library.json`.
  That's how it tells its own values from yours.
- **Needs calibre itself:** `calibredb` is found on `PATH` or where calibre installs. The Docker
  image doesn't include calibre.
- **Highlights:**
  - **The column:** a long-text column gets every highlight and note as Markdown, under its
    chapter, oldest first, from KOReader and a Kobo. It's written whole each time something
    changes.
  - **calibre's own annotations** (off by default, `deckle calibre annotations on`): highlights
    also go into calibre's annotations, with `calibredb annotations import`, so they're listed and
    searchable in calibre's Browse annotations. This needs calibre 9.18 or later; Deckle checks
    the `calibredb` it uses and leaves the switch off otherwise.
  - **What the annotations can't do:** calibre's viewer can't jump to them, because readers keep
    their own positions, not calibre's. The same highlight is never imported twice.

## Shelves from calibre

Rules make a Kobo's shelves and KOReader's collections follow calibre (calibre bridge design §6).
A shelf holds the books that are on the reader. Shelves you made yourself are never emptied: a
rule with the same name joins one, adding books and taking none off.

In the app: Settings → Library → **Shelves from calibre**. Add rules, then plug in a reader to
see what they'd change, and **Fix shelves**. Or turn on **Keep them in step by themselves**.

```sh
deckle shelves add "Science fiction" tag:Sci-Fi
deckle shelves add x "series:*"                       # one shelf a series
deckle shelves add Austen "author:Jane Austen" --reader kobo/N418170012345
deckle shelves add Bedside "column:#shelf=Bedside"    # a calibre column's value
deckle shelves add "To read" "search:To read"         # a saved search (calibredb runs it)
deckle shelves list | remove 2 | auto on
deckle shelves preview              # what it'd change on the plugged-in Kobo or PocketBook
deckle shelves kobo-ok kobo/N418170012345   # once per Kobo, then:
deckle shelves apply
```

- **Which books:** a book on the reader is matched by the calibre id inside it, so books calibre
  (or Deckle, from calibre) put there.
- **A Kobo's shelves:** Deckle writes the Kobo's own database, which it does nowhere else, and
  only after you say yes once for that Kobo.
  - **Why the yes:** a Kobo signed in to a Kobo account may sync shelves with Kobo's servers.
  - **Safeguards:** it backs the database up first (`.kobo/KoboReader.sqlite.deckle-…`, the last
    three are kept), changes only the shelf tables in one go, and writes nothing if the tables
    aren't what it expects.
  - **Afterwards:** eject the Kobo so it reads them again.
- **KOReader over USB:** its collections are made by the Deckle plugin the next time KOReader
  starts, so install the plugin first (Settings → KOReader). KOReader rewrites its own file, so
  Deckle never writes it directly.
- **KOReader over Wi-Fi:** with the calibre connection, collections are made during the session.
  Deckle has to learn where KOReader keeps calibre's books once: put any book Deckle sent in any
  collection, and from then on they follow. A KOReader too old for collections over Wi-Fi is
  noted and not asked again.
- **What Deckle remembers:** the shelves it made, in `.kobo/deckle-shelves.json` and
  `<KOReader>/deckle-shelves.json` on the reader. Only those lose books, and they go when their
  rule does.
- **The rules** are in `calibre-shelves.json` beside `library.json`.
- **Not done:** Kindle collections.

## The edition bundle, for reader apps

`format = "bundle"` in an `[[export]]` block (or **As: Bundle** on the Daily tab) puts each
morning's edition in the folder as data rather than a finished file: a
`deckle-daily-YYYY-MM-DD.deckle` folder with `edition.json`, the photos (in color) and icons,
the cover and the EPUB. A native reader app draws the paper from it, with the front page plan,
each story's text and link, the weather as numbers and the crossword with its answers.
`books = true` adds the long reads' EPUBs. `keep` prunes old bundles.

From version 1.2 a story carries `access`: `open` for a free page, `subscription` when the paper
signed in as a subscriber and read it whole, and `walled` when the site withheld it (a reader can
show the note saying why).

From version 1.1 the bundle's photos are full size for a tablet: in color, up to 2400 px on the
long side (the EPUB keeps its 1000-px e-ink copies). Each photo comes with its caption, credit
and alt text from the story's page, and where its subject is, so a reader can crop around it or
move it in parallax. Each story says who wrote it, when it was published, how long it takes to
read, where the front page put it, whether a paywall cut it short, and a sentence to pull out.

Every story the paper fetches, in any output, loses the page's furniture first: newsletter
sign-ups, "Advertisement", share prompts, related-link lists and cookie notices. Then it gets the
same typography pass as books (curly quotes, dashes). `deckle digest lint <url or saved page>`
shows what a page keeps and what it drops.

The format is documented in `docs/superpowers/specs/2026-10-23-edition-bundle-design.md` and
`docs/formats/edition-bundle.schema.json`, offered under CC-BY-4.0 and MIT, so any reader app,
open or not, can read it. `deckle digest build --bundle -o <dir>` writes one by hand.

A bundle is written into a hidden `.….deckle.tmp` folder and renamed into place, and its
`edition.json` lists every file with its size and SHA-256: a reader waits until every listed
file has arrived, so a half-synced iCloud Drive folder is never read as a whole paper.


## Fresh-paper requests

A compatible client can ask this computer to build a fresh full paper through one shared bundle
folder. Requests are **off by default**. They use the existing Deckle watcher; setup does not
add another scheduling service or change your morning schedule.

1. Update Deckle and the compatible client to versions supporting the fresh-paper protocol.
   In **Daily → Delivery**, add the existing synced folder and choose **Bundle** as its format.
2. Turn on **Fresh-paper requests** for that folder. Deckle saves pending edits, checks that this
   paper owns the folder, and installs or starts the existing watcher. **Ready** means this setup
   succeeded now, not a continuing online-status or delivery guarantee.
3. In the compatible client, select the same synced folder and wait for its request capability
   to arrive before requesting a fresh paper. Keep this computer awake, signed in, and able to
   reach the folder. The watcher and cloud-sync software must be running. Requests cannot wake
   the computer, and either direction of sync can take time.

One paper and one designated producing computer own each enabled folder; multiple compatible
clients may use it. A fresh edition goes only to the folder that requested it. It is not sent by
email, queued for USB, copied to other exports, or saved as a scheduled Morgue edition. It does
not consume saved articles or advance scheduled puzzles. Stopped presses reject requests;
scheduled weekdays do not restrict explicit requests. Existing optional model features use your
configured providers and may incur their usual costs. There is no new hosted account or service.

A request expires after 24 hours. The producer starts at most one fresh job per paper per five
minutes, with one queued next job and one active fresh job across papers. Builds have a bounded
15-minute deadline and at most three attempts. The folder retains seven fresh editions, keeping
each for at least 48 hours and protecting pending results. Cloud delivery has no fixed deadline.

### Turn off or change a folder

Turn the switch off before moving a folder to another producing computer. Changing a bundle
folder's format or removing it also disconnects the old advertisement before saving that edit.
If the old root is unavailable, requests turn off locally and the edit reports a failure; reconnect
the old root and retry so other clients can see the disabled notice. Do not assume the shared
notice disappeared just because the local switch is off. Ordinary autosave cannot enable requests
by copying `press_enabled = true`; activation requires the setup transaction.

### A folder belongs to another producer

Deckle never silently takes ownership. To deliberately reconnect an existing folder:

1. On the old producing computer, turn off requests for that paper and folder. Keep that computer
   disabled. Wait for the shared `.deckle-press/producer.json` to sync with `enabled: false`.
2. Explicitly remove **only** that folder's `.deckle-press/producer.json`, and wait for the removal
   to sync. Keep request, status, edition, return, and other files. The ordinary off switch keeps
   the ownership record, so turning it off alone does not transfer ownership.
3. On the new producing computer, check the selected paper and folder, then retry setup. Reopen
   or refresh the compatible client's selected folder after the new advertisement syncs.

When the folder moves to a different paper on the same computer, Deckle removes the old paper's
fresh editions and request statuses from it at once, after the old paper's last request finishes.
If an edition folder holds a file Deckle did not write (such as `.DS_Store`), Deckle leaves it and
the watcher log names that folder: remove it by hand and the move completes.

If the old computer is unavailable, first ensure it cannot resume its watcher or write to this
folder. Do not remove another active producer's record. A duplicate folder mapping to another
paper on this computer must also be removed or corrected before setup can succeed.

### Watcher and sync troubleshooting

- **Needs attention / setup failure:** check that the actual synced folder is mounted, downloaded,
  writable, and supports atomic file publication. Deckle does not create a replacement folder
  when a sync root is missing. Use **Retry setup** after fixing access. A failed watcher start
  never reports Ready.
- **Enabled · not checked:** the saved opt-in exists, but this window has not checked its service
  and shared binding. **Check setup** verifies the binding and starts the existing watcher.
  Startup never turns a missing or disabled advertisement back on or rewrites your saved settings.
  After an incomplete sync, missing advertisement, or watcher-start failure, use explicit setup
  again. Automatic repair and automatic refresh of the advertised paper name are not promised.
- **Watcher missing or stopped:** `deckle digest schedule` shows existing jobs without changing
  them. Use **Check setup** or **Retry setup** to repair only the watcher. For foreground diagnostics,
  `deckle digest watch` runs the existing watcher in a terminal; avoid running extra watcher
  instances alongside its installed service. `deckle digest schedule --off` removes all edition
  jobs and the watcher, so it is not the per-folder opt-out command.
- **No response:** check both devices' clocks, the stopped-presses setting, that the same folder
  is selected, and that the cloud provider has uploaded and downloaded hidden control files.
  A visible request file is not proof it reached the producer. Let the client report expiry or
  offer its explicit retry; do not delete control files to force another build. If the watcher
  log says "request history full", that folder already holds 1,000 finished requests, and new
  ones wait until older ones age out.
- **Identity unavailable:** restore this installation's private request state before reconnecting.
  It lives under Deckle's persistent application configuration directory in `press/`, separate
  from synced folders and disposable caches. Do not copy a producer identity between computers
  or manually edit it. After reinstalling without that state, use the deliberate disconnect
  procedure above before creating a new ownership record. If the message says `producer.json` is
  empty or damaged and this computer has no fresh-paper folders yet, delete that file and start
  Deckle again. On a disk without hard links (FAT, some network drives), a crash while Deckle
  first writes that file leaves it empty in this way.

## The AI editor

In **Daily → Paper settings… → AI editor** (in the menu under the paper's name), turn on
cross-feed duplicate removal, short news-section
briefs, AI-written horoscopes and interest scoring. It's off by default. The editor runs where
**Settings → AI** says, the same choice as X-Ray and chapter recaps, with the key saved there,
in the system keychain (or `OPENAI_API_KEY` / `ANTHROPIC_API_KEY` in the environment running
Deckle, which wins). A
paper that should use a different service names it under **Advanced**, which is this table:

```toml
[llm]
enabled = true                  # on its own, the paper follows Settings → AI
provider = "ollama"             # naming one makes it this paper's own: "ollama" / "anthropic" / "openai"
model = ""                      # blank uses the provider default (Ollama: qwen3:4b, or 8b with 16 GB)
endpoint = ""                   # Ollama elsewhere, or an OpenAI-compatible API base URL
```

**Ollama** keeps everything on this computer and needs no key. In the app, **Settings → AI →
On this Mac** sets it up: it says whether Ollama is running (with a Get Ollama button), downloads
the model with a progress bar and tries a prompt. On the command line, install Ollama from
[ollama.com/download](https://ollama.com/download), then `deckle llm check` says whether it's
running, whether the model is there (`deckle llm pull` downloads it, with progress) and how
fast it answers. Deckle talks to Ollama's own API, so it sets the context the paper needs
itself. Other local OpenAI-compatible servers (LM Studio) also run without a key. API keys
don't belong in this file.
Feed and local-news titles and bounded excerpts, the date and horoscope signs go to the provider;
saved reading, calendars, highlights, photos and source URLs never do. AI output is labeled and
can be wrong. The editor keeps the first story in each duplicate group and leaves news text
intact. If the provider fails, an answer is invalid, or an edition exceeds 80 stories or 20 news
sections, the original paper ships with one notice.
