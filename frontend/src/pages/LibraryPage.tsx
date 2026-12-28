import { Plus } from "lucide-react";
import { memo, useDeferredValue, useMemo } from "react";
import { Link, useSearchParams } from "react-router";

import { useCollection } from "../api/collection";
import type { CollectionEntry } from "../api/generated/CollectionEntry";
import { arrange, noGenre, orders, type View } from "../features/library/arrange";
import { count, formatNumber } from "../lib/format";
import { genreName } from "../lib/labels";
import { joinParts } from "../lib/text";
import { Cover } from "../ui/Cover";
import { Field } from "../ui/Field";
import { PageHeader } from "../ui/PageHeader";
import { Failure, Loading } from "../ui/Status";

export function LibraryPage() {
  const collection = useCollection();
  return (
    <div className="stack full">
      <PageHeader title="Bibliothek" />
      {collection.isPending && <Loading label="Bibliothek wird geladen …" />}
      {collection.isError && <Failure error={collection.error} onRetry={() => void collection.refetch()} />}
      {collection.data && (collection.data.length === 0 ? <Empty /> : <Library entries={collection.data} />)}
    </div>
  );
}

function Empty() {
  return (
    <div className="empty">
      <h2>Noch keine Platten</h2>
      <p>Scanne den Barcode einer Hülle oder fotografiere ein Cover. Den Rest findet die App selbst.</p>
      <Link className="button button-primary" to="/hinzufuegen">
        <Plus aria-hidden size={18} />
        Erste Platte hinzufügen
      </Link>
    </div>
  );
}

/** Search, filter and order are part of the address, so «back» from a record restores them. */
function useView(): [View, (change: Partial<View>) => void] {
  const [params, setParams] = useSearchParams();
  const view: View = {
    search: params.get("suche") ?? "",
    genre: params.get("genre") ?? "",
    order: orders.find(({ key }) => key === params.get("sortierung"))?.key ?? "interpret",
  };
  const change = (changes: Partial<View>) => {
    const { search, genre, order } = { ...view, ...changes };
    const next = { suche: search, genre, sortierung: order === "interpret" ? "" : order };
    setParams(new URLSearchParams(Object.entries(next).filter(([, value]) => value !== "")), {
      replace: true,
    });
  };
  return [view, change];
}

function Library({ entries }: { entries: CollectionEntry[] }) {
  const [view, change] = useView();
  // The text field reacts at once, the list of a large collection follows a moment later.
  const { search, genre, order } = view;
  const deferredSearch = useDeferredValue(search);
  const visible = useMemo(
    () => arrange(entries, { search: deferredSearch, genre, order }),
    [entries, deferredSearch, genre, order],
  );
  const genres = [...new Set(entries.flatMap((entry) => entry.genres))].sort((a, b) =>
    genreName(a).localeCompare(genreName(b), "de"),
  );
  const hasRecordsWithoutGenre = entries.some((entry) => entry.genres.length === 0);
  const isFiltered = view.search !== "" || view.genre !== "";

  return (
    <>
      <div className="filters">
        <Field label="Suche" className="filter-search">
          {(control) => (
            <input
              {...control}
              type="search"
              placeholder="Interpret, Titel, Label"
              autoComplete="off"
              enterKeyHint="search"
              value={view.search}
              onChange={(event) => {
                change({ search: event.target.value });
              }}
            />
          )}
        </Field>
        <Field label="Genre" className="filter-select">
          {(control) => (
            <select
              {...control}
              value={view.genre}
              onChange={(event) => {
                change({ genre: event.target.value });
              }}
            >
              <option value="">Alle Genres</option>
              {genres.map((genre) => (
                <option key={genre} value={genre}>
                  {genreName(genre)}
                </option>
              ))}
              {hasRecordsWithoutGenre && <option value={noGenre}>Ohne Genre</option>}
            </select>
          )}
        </Field>
        <Field label="Sortierung" className="filter-select">
          {(control) => (
            <select
              {...control}
              value={view.order}
              onChange={(event) => {
                change({ order: orders.find(({ key }) => key === event.target.value)?.key ?? "interpret" });
              }}
            >
              {orders.map(({ key, label }) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </select>
          )}
        </Field>
        <p className="soft" role="status">
          {isFiltered
            ? `${formatNumber(visible.length)} von ${count(entries.length, "Platte", "Platten")}`
            : count(entries.length, "Platte", "Platten")}
        </p>
      </div>
      {visible.length === 0 ? (
        <div className="empty">
          <p>Keine Platte passt zu dieser Auswahl.</p>
          <button
            type="button"
            className="button"
            onClick={() => {
              change({ search: "", genre: "" });
            }}
          >
            Alle anzeigen
          </button>
        </div>
      ) : (
        <Crate entries={visible} />
      )}
    </>
  );
}

const Crate = memo(function Crate({ entries }: { entries: CollectionEntry[] }) {
  return (
    <ul className="crate">
      {entries.map((entry) => (
        <li key={entry.id}>
          <Record entry={entry} />
        </li>
      ))}
    </ul>
  );
});

function Record({ entry }: { entry: CollectionEntry }) {
  return (
    <Link to={`/sammlung/${entry.id}`} className="crate-record">
      <span className="crate-cover">
        <Cover url={entry.cover_url} title={entry.title} />
        {entry.media_condition && (
          <span className="crate-grade">
            <span className="visually-hidden">Zustand </span>
            {entry.media_condition}
          </span>
        )}
      </span>
      <span className="crate-title">{entry.title}</span>
      <span className="crate-artist">{joinParts([entry.artist, entry.year])}</span>
    </Link>
  );
}
