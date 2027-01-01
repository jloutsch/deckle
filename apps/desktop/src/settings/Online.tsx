// SPDX-License-Identifier: GPL-3.0-or-later
import type { SettingsPage } from "../settingsIndex";
import type { Settings } from "../types";
import { Switch } from "./Row";
import { aiChoice, providerName } from "../aiView";
import { here } from "../here";

interface Props {
  settings: Settings;
  set: <K extends keyof Settings>(k: K, v: Settings[K]) => void;
  onPage: (page: SettingsPage) => void;
}

/**
 * Online & privacy (Settings redesign §7): every time Deckle goes online, what it sends and to
 * whom. The switches are the same settings as on their own pages.
 */
export default function Online({ settings, set, onPage }: Props) {
  const ai = settings.llm_provider !== "off";
  const local = aiChoice(settings) === "local";
  const provider = ai ? providerName(settings) : "the service you pick";
  const rows: { title: string; sends: string; to: string; why: string; on: boolean; toggle: (on: boolean) => void; page: SettingsPage; where: string }[] = [
    { title: "Fill missing details", sends: "a book's title, author or ISBN", to: "Open Library", why: "Fills in and suggests what a book leaves empty, and finds covers.", on: settings.metadata_fill, toggle: (on) => set("metadata_fill", on), page: "books", where: "Books" },
    { title: "Match the store cover", sends: "a book's title, author or ISBN", to: "Open Library", why: "Finds the Amazon edition, so a Kindle book keeps its store cover.", on: settings.amazon_match, toggle: (on) => set("amazon_match", on), page: "books", where: "Books" },
    { title: "Wikipedia summaries", sends: "the names X-Ray finds", to: "Wikipedia", why: "Short descriptions of real people and places.", on: settings.wikipedia, toggle: (on) => set("wikipedia", on), page: "reading", where: "Reading aids" },
    {
      title: "AI model for X-Ray",
      sends: "text from the book",
      to: local ? `${provider}, so nowhere online` : provider,
      why: local ? `Better character lists, written on ${here}.` : `Better character lists. Turning it on picks Anthropic; choose a service or ${here} under AI.`,
      on: ai,
      toggle: (on) => set("llm_provider", on ? "anthropic" : "off"),
      page: "ai",
      where: "AI",
    },
    {
      title: "Chapter recaps",
      sends: "each chapter's text",
      to: local ? `${provider}, so nowhere online` : ai ? provider : "the AI model's service",
      why: "A short recap at the end of each chapter. Needs the AI model.",
      on: settings.chapter_recaps,
      toggle: (on) => set("chapter_recaps", on),
      page: "reading",
      where: "Reading aids",
    },
    {
      title: "Book summary",
      sends: "each chapter's text",
      to: local ? `${provider}, so nowhere online` : ai ? provider : "the AI model's service",
      why: "A summary of the whole book on a page after the last chapter, made by recapping each chapter first. Needs the AI model.",
      on: settings.book_summary,
      toggle: (on) => set("book_summary", on),
      page: "reading",
      where: "Reading aids",
    },
    {
      title: "Series recap",
      sends: "each chapter's text, and recaps of the earlier books in the series,",
      to: local ? `${provider}, so nowhere online` : ai ? provider : "the AI model's service",
      why: "A page before chapter 1 of a later book saying what happened so far. Needs the AI model.",
      on: settings.series_recap,
      toggle: (on) => set("series_recap", on),
      page: "reading",
      where: "Reading aids",
    },
  ];
  return (
    <div className="set-stack">
      <p className="overview-lead">Deckle works on {here}. These are the only times it goes online, what it sends, and where. Everything optional is off until you turn it on.</p>
      <section className="set-card online-rows" aria-label="You choose">
        <div className="online-head">You choose</div>
        {rows.map((r) => (
          <div key={r.title} className="online-row">
            <div>
              <strong>{r.title}</strong>
              <p className="muted">
                Sends {r.sends} to <strong className="to">{r.to}</strong>. {r.why}
              </p>
              <button className="link-action" onClick={() => onPage(r.page)}>
                {r.where} →
              </button>
            </div>
            <Switch label={r.title} checked={r.on} onChange={r.toggle} />
          </div>
        ))}
      </section>
      <section className="set-card online-rows" aria-label="Always">
        <div className="online-head">Always, and what they carry</div>
        <div className="online-row">
          <div>
            <strong>Checking for updates</strong>
            <p className="muted">When Deckle starts it asks GitHub whether there's a newer version. The request carries nothing about you or your books.</p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The Word Wise dictionary</strong>
            <p className="muted">Downloaded once from GitHub, the first time a book needs Deckle's.</p>
          </div>
        </div>
      </section>
      <section className="set-card online-rows" aria-label="Only when you ask">
        <div className="online-head">Only when you ask</div>
        <div className="online-row">
          <div>
            <strong>The Daily</strong>
            <p className="muted">
              Each edition loads the feeds, sites and saved links you chose, and so does reviewing or previewing one in the Press Room,
              Editorial desk, Next edition or Design studio. Your place's location goes to Open-Meteo for the weather and almanac, and
              a town you search for goes to its place search. What you follow and your towns go to Google News as searches, and On This
              Day and the lottery load from Wikimedia and New York State. Your calendars are fetched for Your Day. A subscribed paper
              gets your username and password when Deckle signs in. With Email to Kindle set up, the edition goes through your own mail
              account.
            </p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The AI model for the Daily and puzzle books</strong>
            <p className="muted">
              The Daily's AI editor sends the stories' text, and a puzzle book asks for its clues and theme, to{" "}
              <strong className="to">{local ? `${provider}, so nowhere online` : ai ? provider : "the AI model's service"}</strong>. Each is off until
              you turn it on.
            </p>
            <button className="link-action" onClick={() => onPage("ai")}>
              AI →
            </button>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The local model</strong>
            <p className="muted">Ollama downloads it when you press Download under AI, or run deckle llm pull.</p>
            <button className="link-action" onClick={() => onPage("ai")}>
              AI →
            </button>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The Kitchen Book</strong>
            <p className="muted">
              Saving a recipe loads its page. Engravings send the recipe's title, its chapter's name and up to eight ingredient names to the
              image service you choose, with your own key, for each recipe you ask it to draw.
            </p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>Web articles</strong>
            <p className="muted">A web address, or a saved link or page, added on the Books tab loads the article and its pictures.</p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The Rabbit Hole</strong>
            <p className="muted">In the Workshop, it loads the Wikipedia article you start from, the articles it links to, and their pictures.</p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The Time Machine</strong>
            <p className="muted">Opening it, or a page not saved yet, asks the Library of Congress for newspaper details, scans and transcripts.</p>
          </div>
        </div>
        <div className="online-row">
          <div>
            <strong>The KOReader plugin store</strong>
            <p className="muted">
              Opening the store asks GitHub for Deckle's recommended list, and searching, details and installs ask GitHub too. Nothing about your
              reader or books is sent. Answers are kept for an hour. A GitHub token in DECKLE_GITHUB_TOKEN, if you set one, goes only to GitHub's
              API.
            </p>
            <button className="link-action" onClick={() => onPage("koreader")}>
              KOReader →
            </button>
          </div>
        </div>
      </section>
      <section className="set-card online-rows" aria-label="On your home network">
        <div className="online-head">On your home network, when you turn them on</div>
        <div className="online-row">
          <div>
            <strong>KOReader over Wi-Fi and its calibre connection</strong>
            <p className="muted">
              These don't go online: they listen on your home network for KOReader, to hand it the paper and the books you send, and to take
              back reading progress. The calibre connection answers only addresses on your home network; keep the catalog to your home
              network or Tailscale. Both are off until you turn them on in Daily → Delivery.
            </p>
            <button className="link-action" onClick={() => onPage("koreader")}>
              KOReader →
            </button>
          </div>
        </div>
      </section>
      <p className="muted small">A Kindle itself may ask Amazon about books sent as Kindle books.</p>
    </div>
  );
}
