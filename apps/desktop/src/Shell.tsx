// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import Icon from "./Icon";
import type { CatalogEntry } from "./types";

const pages = { books: "Books", daily: "Daily", cookbook: "Cookbook", puzzles: "Puzzles", kindle: "Devices" };
export type Destination = keyof typeof pages;
export type Collection = "all" | "recent" | "not-on-kindle";

export function useLayoutFlag(key: string, defaultValue = false) {
  const name = "deckle.layout." + key;
  const [value, set] = useState(() => {
    try {
      return (localStorage.getItem(name) ?? String(defaultValue)) === "true";
    } catch {
      return defaultValue;
    }
  });
  return [
    value,
    (next: boolean) => {
      set(next);
      try {
        localStorage.setItem(name, String(next));
      } catch {
        /* Private windows can still switch views. */
      }
    },
  ] as const;
}

type NavigationProps = {
  rooms: (el: HTMLDivElement | null) => void;
  tab: Destination;
  go: (tab: Destination) => void;
  compact: boolean;
  toggle: () => void;
  collection: Collection;
  browse: (collection: Collection) => void;
  entries: CatalogEntry[];
  connected: boolean;
  count: number;
  review: () => void;
  settings: () => void;
};

export function Sidebar({
  rooms,
  tab,
  go,
  compact,
  toggle,
  collection,
  browse,
  entries,
  connected,
  count,
  review,
  settings,
}: NavigationProps) {
  const recent = entries.filter((b) => b.added).length;
  return (
    <aside className={"navigation" + (compact ? " compact" : "")} aria-label="Deckle">
      <div className="nav-head">
        <strong>Deckle</strong>
        <button
          className="icon"
          title={compact ? "Expand sidebar" : "Collapse sidebar"}
          aria-label={compact ? "Expand sidebar" : "Collapse sidebar"}
          aria-expanded={!compact}
          onClick={toggle}
        >
          <Icon name="sidebar" size={19} />
        </button>
      </div>
      <div className="destinations" role="tablist" aria-label="Sections" aria-orientation="vertical">
        {(Object.keys(pages) as Destination[]).map((id) => (
          <button
            key={id}
            className="nav-item"
            title={pages[id]}
            aria-label={pages[id]}
            role="tab"
            aria-selected={tab === id}
            onClick={() => (id === "books" ? browse("all") : go(id))}
          >
            <Icon name={id} size={19} />
            <span>{pages[id]}</span>
          </button>
        ))}
      </div>
      {tab === "daily" ? (
        <div className="daily-links" ref={rooms} />
      ) : (
        entries.length > 0 && (
          <div className="shortcuts">
            <h3>Library</h3>
            {recent > 0 && (
              <button
                className="nav-item"
                title="Recently added"
                aria-label="Recently added"
                aria-pressed={tab === "books" && collection === "recent"}
                onClick={() => browse("recent")}
              >
                <Icon name="clock" size={18} />
                <span>Recently added</span>
              </button>
            )}
            <button
              className="nav-item"
              title={connected ? "Not on Kindle" : "Connect a Kindle to filter your library"}
              aria-label="Not on Kindle"
              disabled={!connected}
              aria-pressed={tab === "books" && collection === "not-on-kindle"}
              onClick={() => browse("not-on-kindle")}
            >
              <Icon name="book" size={18} />
              <span>Not on Kindle</span>
              {connected && <small>{entries.filter((b) => !b.on_kindle).length}</small>}
            </button>
            <button className="nav-item" title="To send" aria-label={"To send, " + count + " books"} onClick={review}>
              <Icon name="queue" size={18} />
              <span>To send</span>
              <small>{count}</small>
            </button>
          </div>
        )
      )}
      <button className="nav-item nav-settings" title="Settings" aria-label="Settings" onClick={settings}>
        <Icon name="settings" size={19} />
        <span>Settings</span>
      </button>
    </aside>
  );
}

export function PageTitle({ tab }: { tab: Destination }) {
  return <h1 className="page-title">{pages[tab]}</h1>;
}
