// SPDX-License-Identifier: GPL-3.0-or-later
import type { CatalogEntry } from "./types";
import { fromLabel } from "./libraryView";
import Icon from "./Icon";

export type InspectorActions = {
  onCut: (path: string, cover: string | null) => void;
  onTool: (tool: "surgeon" | "omnibus", paths: string[]) => void;
  onEdit: (path: string, cover: string | null) => void;
  onCloseInspector: () => void;
};

type Props = InspectorActions & {
  selected: CatalogEntry[];
  cover: string | null;
  busy: boolean;
  add: () => void;
};

export default function Inspector({ selected, cover, busy, add, onEdit, onCloseInspector, onTool, onCut }: Props) {
  const [book] = selected;
  const paths = selected.map((b) => b.path);
  const single = selected.length === 1;
  const epub = paths.every((p) => /\.epub$/i.test(p));
  return (
    <aside className="book-inspector" aria-label="Book inspector">
      <div className="inspector-head">
        <strong>{single ? "Book details" : "Inspector"}</strong>
        <button className="icon" aria-label="Close inspector" onClick={onCloseInspector}>
          <Icon name="x" />
        </button>
      </div>
      {!book ? (
        <div className="inspector-empty">
          <Icon name="book" size={33} />
          <p>Select a book to see its details and tools.</p>
        </div>
      ) : (
        <>
          {single ? (
            <>
              <div className="inspect-cover">{cover ? <img src={cover} alt="" /> : <Icon name="book" size={42} />}</div>
              <h2>{book.title}</h2>
              <p>{book.authors.join(", ")}</p>
              <dl>
                <dt>Format</dt>
                <dd>{book.path.split(".").pop()?.toUpperCase()}</dd>
                <dt>Source</dt>
                <dd>{fromLabel(book)}</dd>
                {book.isbn && (
                  <>
                    <dt>ISBN</dt>
                    <dd>{book.isbn}</dd>
                  </>
                )}
                {book.series && (
                  <>
                    <dt>Series</dt>
                    <dd>
                      {book.series.name}
                      {book.series.index != null && " · " + book.series.index}
                    </dd>
                  </>
                )}
                {book.added && (
                  <>
                    <dt>Added</dt>
                    <dd>{book.added.slice(0, 10)}</dd>
                  </>
                )}
              </dl>
              <button className="inspect-action" disabled={busy} onClick={() => onEdit(book.path, cover)}>
                <Icon name="list" />
                Edit details
                <Icon name="chevron-right" size={14} />
              </button>
            </>
          ) : (
            <>
              <h2>{paths.length} books selected</h2>
              <ol>
                {selected.map((b) => (
                  <li key={b.path}>{b.title}</li>
                ))}
              </ol>
            </>
          )}
          {(epub || (single && /\.pdf$/i.test(book.path))) && <h3>Book tools</h3>}
          {epub && single && (
            <button className="inspect-action" disabled={busy} onClick={() => onCut(book.path, cover)}>
              <Icon name="tools" />
              The Director’s Cut
              <Icon name="chevron-right" size={14} />
            </button>
          )}
          {single && /\.(pdf|epub)$/i.test(book.path) && (
            <button className="inspect-action" disabled={busy} onClick={() => onTool("surgeon", paths)}>
              <Icon name="book" />
              The Book Surgeon
              <Icon name="chevron-right" size={14} />
            </button>
          )}
          {epub && (
            <button className="inspect-action" disabled={busy || paths.length > 20} onClick={() => onTool("omnibus", paths)}>
              <Icon name="books" />
              The Omnibus Builder
              <Icon name="chevron-right" size={14} />
            </button>
          )}
          <div className="spacer" />
          <button className="primary" disabled={busy} onClick={add}>
            Add to queue
          </button>
        </>
      )}
    </aside>
  );
}
