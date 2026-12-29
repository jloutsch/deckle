// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { fromLabel, libraryItems, seriesLine, shelfSlots, orderShelf, type ShelfOrder, type LibraryItem } from "./libraryView";
import Inspector, { type InspectorActions } from "./Inspector";
import Icon from "./Icon";
import { useLayoutFlag, type Collection } from "./Shell";
import type { BookSearchReport, CatalogEntry, CatalogView } from "./types";

interface Props extends InspectorActions {
  list: boolean;
  inspect: boolean;
  collection: Collection;
  onBrowse: (collection: Collection) => void;
  catalog: CatalogView;
  /** A Kindle is picked in the footer: "Not on this Kindle" means something. */
  hasKindle: boolean;
  /** Paths already in To send. */
  queued: Set<string>;
  /** The top bar's search text: it filters the covers as you type. */
  query: string;
  busy: boolean;
  onAdd: (paths: string[]) => void;
}

/** Fetches covers for the cards that scroll into view, a few at a time. */
function useCovers() {
  const [covers, setCovers] = useState<Record<string, string | null>>({});
  const wanted = useRef(new Set<string>());
  const asked = useRef(new Set<string>());
  const timer = useRef<number | null>(null);
  const flush = useCallback(() => {
    timer.current = null;
    const batch = [...wanted.current].filter((p) => !asked.current.has(p)).slice(0, 24);
    batch.forEach((p) => wanted.current.delete(p));
    if (wanted.current.size) timer.current = window.setTimeout(flush, 120);
    if (batch.length === 0) return;
    batch.forEach((p) => asked.current.add(p));
    api
      .libraryCovers(batch)
      .then((rows) => setCovers((c) => ({ ...c, ...Object.fromEntries(rows) })))
      .catch(() => {});
  }, []);
  const want = useCallback(
    (path: string) => {
      if (asked.current.has(path)) return;
      wanted.current.add(path);
      if (timer.current == null) timer.current = window.setTimeout(flush, 120);
    },
    [flush],
  );
  useEffect(
    () => () => {
      if (timer.current !== null) {
        window.clearTimeout(timer.current);
        timer.current = null;
      }
    },
    [],
  );
  return { covers, want };
}

function Card({
  book,
  cover,
  selected,
  queued,
  onToggle,
  onSeen,
}: {
  book: CatalogEntry;
  cover: string | null | undefined;
  selected: boolean;
  queued: boolean;
  onToggle: (event: React.MouseEvent) => void;
  onSeen: () => void;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el || cover !== undefined) return;
    if (typeof IntersectionObserver === "undefined") {
      onSeen();
      return;
    }
    const io = new IntersectionObserver((seen) => seen.some((s) => s.isIntersecting) && onSeen(), { rootMargin: "300px" });
    io.observe(el);
    return () => io.disconnect();
  }, [cover, onSeen]);
  const index = book.series?.index;
  return (
    <button
      ref={ref}
      className={`lib-card ${selected ? "on" : ""}`}
      aria-pressed={selected}
      disabled={queued}
      onClick={onToggle}
      title={`${book.title} · ${fromLabel(book)}`}
    >
      <div className="lib-cover">
        {cover ? <img src={cover} alt="" /> : <div className="cover-placeholder">{book.title.slice(0, 1)}</div>}
        {index != null && <span className="lib-index">{index}</span>}
        {selected && (
          <span className="lib-tick" aria-hidden="true">
            ✓
          </span>
        )}
      </div>
      <span className="lib-title">{book.title}</span>
      <span className="lib-author">{book.authors.join(", ")}</span>
      <span className={book.on_kindle ? "lib-foot on-reader" : "lib-foot"}>
        {queued ? "In To send" : book.on_kindle ? "On this Kindle" : fromLabel(book)}
      </span>
    </button>
  );
}

/**
 * The Books tab's library (Books and Kindle design §8): Deckle's library, calibre and your
 * folders as covers, searched, grouped by series with their gaps, and filtered to what isn't on
 * the Kindle yet. Picked books go to To send.
 */
export default function Library({
  catalog,
  hasKindle,
  queued,
  query,
  busy,
  onAdd,
  onEdit,
  list,
  inspect,
  collection,
  onBrowse,
  ...actions
}: Props) {
  const [search, setSearch] = useState<BookSearchReport | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const searchVersion = useRef(0);
  useEffect(
    () => () => {
      searchVersion.current++;
    },
    [],
  );
  // New words drop the last Kindle search: its results answered the old ones.
  useEffect(() => {
    searchVersion.current++;
    setSearch(null);
    setSearchError(null);
    setSearching(false);
  }, [query]);
  const searchAll = async () => {
    const version = ++searchVersion.current;
    setSearching(true);
    setSearchError(null);
    setSearch(null);
    try {
      const result = await api.librarySearch(query);
      if (version === searchVersion.current) setSearch(result);
    } catch (e) {
      if (version === searchVersion.current) setSearchError(String(e));
    } finally {
      if (version === searchVersion.current) setSearching(false);
    }
  };
  const [bySeries, setBySeries] = useLayoutFlag("series");
  const [sort, setSort] = useState<ShelfOrder>("title");
  const [reverse, setReverse] = useState(false);
  const recent = collection === "recent" && catalog.entries.some((b) => b.added);
  const missing = collection === "not-on-kindle" && hasKindle;
  const grouping = bySeries && !recent;
  const order = recent ? "recent" : sort;
  const sortColumn = (key: ShelfOrder) => {
    if (recent) onBrowse("all");
    setReverse(order === key && !reverse);
    setSort(key);
  };
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const { covers, want } = useCovers();
  const items = orderShelf(
    libraryItems(
      recent ? catalog.entries.filter((b) => b.added) : catalog.entries,
      query,
      missing ? "not-on-kindle" : "all",
      grouping,
    ),
    order,
    !recent && reverse,
  );
  const count = items.reduce((n, item) => n + (item.kind === "book" ? 1 : item.books.length), 0);
  useEffect(() => setPicked(new Set()), [query, collection, search]);
  const visible = items.flatMap((i) => (i.kind === "book" ? [i.book] : i.books));
  const available = new Map(visible.map((b) => [b.path, b]));
  const selected = [...picked].flatMap((p) => {
    const b = available.get(p);
    return b && !queued.has(p) ? [b] : [];
  });
  const toggle = (path: string, extend: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      if (list && !extend && (!next.has(path) || next.size > 1)) return new Set([path]);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  const add = () => {
    onAdd(selected.map((b) => b.path));
    setPicked(new Set());
  };
  const card = (b: CatalogEntry) => (
    <Card
      key={b.path}
      book={b}
      cover={covers[b.path]}
      selected={picked.has(b.path) && !queued.has(b.path)}
      queued={queued.has(b.path)}
      onToggle={(e) => toggle(b.path, e.metaKey || e.ctrlKey || e.shiftKey)}
      onSeen={() => want(b.path)}
    />
  );
  return (
    <div className="library-layout">
      <section className={list ? "library as-list" : "library"} aria-label="Your library">
        <div className="library-head">
          <h2>{search ? "Found on your Kindles" : recent ? "Recently added" : missing ? "Not on Kindle" : "All Books"}</h2>
          <span className="muted small">
            {search ? `${search.results.length} results` : `${count} ${count === 1 ? "book" : "books"}`}
          </span>
          <div className="spacer" />
          {query.trim() && !search && (
            <button className="quiet" onClick={() => void searchAll()} disabled={busy || searching}>
              {searching ? "Searching…" : "Also search Kindles"}
            </button>
          )}
          {search && (
            <button className="quiet" onClick={() => setSearch(null)}>
              Back to library
            </button>
          )}
          {!search && (
            <>
              {(recent || missing) && (
                <button className="quiet" onClick={() => onBrowse("all")}>
                  All books
                </button>
              )}
              {!missing && hasKindle && (
                <button className="quiet mobile-filter" onClick={() => onBrowse("not-on-kindle")}>
                  Not on Kindle
                </button>
              )}
              {!recent && (
                <button className="quiet series-switch" aria-pressed={grouping} onClick={() => setBySeries(!bySeries)}>
                  Group by series
                </button>
              )}
              {!recent && (
                <label className="order-by">
                  <Icon name="sort" size={15} />
                  <select aria-label="Sort books by" value={sort} onChange={(e) => sortColumn(e.target.value as ShelfOrder)}>
                    <option value="title">Title</option>
                    <option value="author">Author</option>
                  </select>
                </label>
              )}
              {!recent && (
                <button className="icon" aria-label="Reverse order" aria-pressed={reverse} onClick={() => setReverse(!reverse)}>
                  <Icon name={reverse ? "arrow-up" : "arrow-down"} size={14} />
                </button>
              )}
            </>
          )}
        </div>
        {list && !search && (
          <div className="list-columns">
            <button className="quiet" onClick={() => sortColumn("title")}>
              Title {order === "title" && <Icon name={reverse ? "arrow-up" : "arrow-down"} size={13} />}
            </button>
            <button className="quiet" onClick={() => sortColumn("author")}>
              Author {order === "author" && <Icon name={reverse ? "arrow-up" : "arrow-down"} size={13} />}
            </button>
            <span>Source</span>
          </div>
        )}
        {catalog.warnings.map((w) => (
          <p key={w} className="warn small">
            {w}
          </p>
        ))}
        {searchError && (
          <p className="warn" role="alert">
            {searchError}
          </p>
        )}
        {searching && <p role="status">Reading connected Kindles…</p>}
        {search ? (
          <section className="book-search-results" aria-label="Search results" aria-live="polite">
            <p className="muted small">Unplugged Kindles show previous sends, not a current inventory.</p>
            {search.warnings.map((warning) => (
              <p className="warn" key={warning}>
                {warning}
              </p>
            ))}
            {search.results.length === 0 && <p>No books match.</p>}
            {search.results.map((hit, i) => (
              <article key={i} className="hit">
                <h3>{hit.title}</h3>
                <p className="muted small">
                  {hit.authors.join(", ")}
                  {hit.series ? ` · ${hit.series.name}` : ""}
                </p>
                <ul>
                  {hit.locations.map((loc, j) => (
                    <li key={j}>
                      <span className={`dot ${loc.kind === "connected" ? "on" : ""}`} aria-hidden="true" />
                      <span>
                        {loc.name} ·{" "}
                        {loc.kind === "library"
                          ? "in your library"
                          : loc.kind === "connected"
                            ? "on a connected Kindle"
                            : "sent before; may have been removed"}
                        <br />
                        <span className="muted small">
                          {loc.device ? `${loc.device} · ` : ""}
                          {loc.path}
                        </span>
                      </span>
                    </li>
                  ))}
                </ul>
              </article>
            ))}
          </section>
        ) : items.length === 0 ? (
          <p className="muted">{catalog.entries.length === 0 ? "Nothing here yet." : "No books match."}</p>
        ) : (
          <div className="lib-items">
            {items.map((it) =>
              it.kind === "series" ? (
                <div key={`series:${it.key}`} className="lib-series">
                  <h3 className="lib-series-line">
                    {(([name, rest]) =>
                      rest ? (
                        <>
                          <b>{name}</b> · {rest}
                        </>
                      ) : (
                        <b>{name}</b>
                      ))(seriesLine(it).split(" · "))}
                  </h3>
                  <div className="lib-grid">
                    {shelfSlots(it).map((s) =>
                      s.kind === "book" ? (
                        card(s.book)
                      ) : s.kind === "stub" ? (
                        <div key={`stub-${s.n}`} className="lib-stub" title={`No. ${s.n} isn't in your library`}>
                          <span>{s.n}</span>
                        </div>
                      ) : (
                        <div key={`fold-${s.from}`} className="lib-fold" title={`Nos. ${s.from}–${s.to} aren't in your library`}>
                          <b>{`${s.from}–${s.to}`}</b>
                          <span>not in your library</span>
                        </div>
                      ),
                    )}
                  </div>
                </div>
              ) : null,
            )}
            <div className="lib-grid">
              {items.filter((i): i is Extract<LibraryItem, { kind: "book" }> => i.kind === "book").map((i) => card(i.book))}
            </div>
          </div>
        )}
        {selected.length > 0 && !inspect && (
          <div className="selection-bar" role="toolbar" aria-label="Selected books">
            <span className="selection-count">{selected.length} selected</span>
            {selected.length === 1 && (
              <button
                className="quiet"
                onClick={() => {
                  const path = selected[0].path;
                  setPicked(new Set());
                  onEdit(path, covers[path] ?? null);
                }}
              >
                Edit details
              </button>
            )}
            <button className="quiet" onClick={() => setPicked(new Set())}>
              Clear
            </button>
            <button className="primary" onClick={add} disabled={busy}>
              Add to queue
            </button>
          </div>
        )}
      </section>
      {inspect && (
        <Inspector
          {...actions}
          onEdit={onEdit}
          selected={selected}
          cover={covers[selected[0]?.path] ?? null}
          busy={busy}
          add={add}
        />
      )}
    </div>
  );
}
