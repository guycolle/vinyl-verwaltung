import { Check } from "lucide-react";
import { useState } from "react";
import { Link, useLocation, useSearchParams } from "react-router";

import { useTextSearch, type TextSearch } from "../../api/catalog";
import type { Album } from "../../api/generated/Album";
import type { RecognitionView } from "../../api/generated/RecognitionView";
import { errorMessage } from "../../api/messages";
import { searchFrom, searchParams } from "../../features/add/textSearch";
import { count, today } from "../../lib/format";
import { genreOptions } from "../../lib/labels";
import { joinParts } from "../../lib/text";
import { Cover } from "../../ui/Cover";
import { Field } from "../../ui/Field";
import { Notice } from "../../ui/Notice";
import { PageHeader } from "../../ui/PageHeader";
import { Failure, Loading } from "../../ui/Status";

export function SearchPage() {
  const [params, setParams] = useSearchParams();
  const search = searchFrom(params);
  const state = useLocation().state as { recognition?: RecognitionView } | null;
  return (
    <div className="stack">
      <PageHeader title="Suchen" parent="/hinzufuegen" />
      {state?.recognition && <RecognitionNotice recognition={state.recognition} />}
      <SearchForm
        // Fills in the fields again after «back».
        key={searchParams(search).toString()}
        initial={search}
        onSubmit={(values) => {
          setParams(searchParams(values));
        }}
      />
      <Results search={search} />
    </div>
  );
}

const lowConfidence = 0.6;
const fewCalls = 10;

function RecognitionNotice({ recognition: { confidence, remaining } }: { recognition: RecognitionView }) {
  return (
    <Notice tone="info">
      {confidence < lowConfidence
        ? "Das Foto war schwer zu lesen. Prüfe Interpret und Titel."
        : "Vom Foto gelesen. Stimmt etwas nicht, korrigiere die Felder und suche noch einmal."}
      {remaining <= fewCalls && (remaining === 1
          ? " Heute ist noch 1 KI-Aufruf möglich."
          : ` Heute sind noch ${remaining} KI-Aufrufe möglich.`)}
    </Notice>
  );
}

/** The first records on vinyl are from 1948. There are announcements for next year. */
const lastYear = Number(today().slice(0, 4)) + 1;
const years = Array.from({ length: lastYear - 1947 }, (_, index) => String(lastYear - index));

type FormProps = { initial: TextSearch; onSubmit: (search: TextSearch) => void };

function SearchForm({ initial, onSubmit }: FormProps) {
  const [artist, setArtist] = useState(initial.artist);
  const [title, setTitle] = useState(initial.title);
  const [catalogNumber, setCatalogNumber] = useState(initial.catalogNumber);
  const [genre, setGenre] = useState(initial.genre);
  const [year, setYear] = useState(initial.year);
  const values = {
    artist: artist.trim(),
    title: title.trim(),
    catalogNumber: catalogNumber.trim(),
    genre,
    year,
  };
  const isEmpty = Object.values(values).every((value) => value === "");
  const inputs = [
    { label: "Interpret", value: artist, set: setArtist },
    { label: "Titel", value: title, set: setTitle },
    { label: "Katalognummer", value: catalogNumber, set: setCatalogNumber },
  ];
  return (
    <form
      className="search-form"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit(values);
      }}
    >
      {inputs.map(({ label, value, set }) => (
        <Field key={label} label={label}>
          {(control) => (
            <input
              {...control}
              maxLength={200}
              autoComplete="off"
              enterKeyHint="search"
              value={value}
              onChange={(event) => {
                set(event.target.value);
              }}
            />
          )}
        </Field>
      ))}
      <div className="form-row">
        <Field label="Genre">
          {(control) => (
            <select
              {...control}
              value={genre}
              onChange={(event) => {
                setGenre(event.target.value);
              }}
            >
              <option value="">Alle Genres</option>
              {genreOptions.map(({ value, name }) => (
                <option key={value} value={value}>
                  {name}
                </option>
              ))}
            </select>
          )}
        </Field>
        <Field label="Jahr">
          {(control) => (
            <select
              {...control}
              value={year}
              onChange={(event) => {
                setYear(event.target.value);
              }}
            >
              <option value="">Alle Jahre</option>
              {years.map((value) => (
                <option key={value}>{value}</option>
              ))}
            </select>
          )}
        </Field>
      </div>
      <button type="submit" className="button button-primary" disabled={isEmpty}>
        Suchen
      </button>
    </form>
  );
}

function Results({ search }: { search: TextSearch }) {
  const result = useTextSearch(search);
  if (result.fetchStatus === "idle" && result.isPending) {
    return null;
  }
  if (result.isPending) {
    return <Loading label="Alben werden gesucht …" />;
  }
  // A later page can fail without taking away the first ones.
  if (result.isLoadingError) {
    return <Failure error={result.error} onRetry={() => void result.refetch()} />;
  }
  // An album can move to the next page while somebody reads the first one.
  const albums = [
    ...new Map(result.data.pages.flatMap((page) => page.albums).map((album) => [albumKey(album), album])).values(),
  ];
  if (albums.length === 0) {
    const manual = searchParams(search);
    const hasText = [search.artist, search.title, search.catalogNumber].some((value) => value !== "");
    return (
      <div className="stack">
        <p>
          Dazu gibt es keine Schallplatte.{" "}
          {hasText ? "Prüfe die Schreibweise oder lass ein Feld leer." : "Wähle ein anderes Genre oder Jahr."}
        </p>
        {hasText && (
          <Link className="button" to={`/hinzufuegen/manuell?${manual}`}>
            Manuell erfassen
          </Link>
        )}
      </div>
    );
  }
  return (
    <section className="stack full">
      <h2>
        {result.hasNextPage && "Die ersten "}
        {count(albums.length, "Album", "Alben")}
      </h2>
      <ul className="pressings">
        {albums.map((album) => (
          <li key={albumKey(album)}>
            <AlbumLink album={album} catalogNumber={search.catalogNumber} />
          </li>
        ))}
      </ul>
      {result.isFetchNextPageError && <Notice tone="error">{errorMessage(result.error)}</Notice>}
      {result.hasNextPage && (
        <button
          type="button"
          className="button"
          disabled={result.isFetchingNextPage}
          onClick={() => void result.fetchNextPage()}
        >
          {result.isFetchingNextPage ? "Wird geladen …" : "Mehr Alben laden"}
        </button>
      )}
    </section>
  );
}

function albumKey({ master_id, pressings }: Album): string {
  return master_id === null ? `release-${pressings[0]?.id ?? ""}` : `master-${master_id}`;
}

function AlbumLink({ album, catalogNumber }: { album: Album; catalogNumber: string }) {
  const [first] = album.pressings;
  const target =
    album.master_id === null
      ? `/hinzufuegen/${first?.source ?? "discogs"}/${first?.id ?? ""}`
      : `/hinzufuegen/album/${album.master_id}?${searchParams({ artist: album.artist, title: album.title, catalogNumber })}`;
  const hasMatch = album.pressings.some((pressing) => pressing.matches_catalog_number);
  return (
    <Link className="pressing" to={target}>
      <Cover url={album.thumbnail_url} title={album.title} />
      <span className="pressing-text">
        <span className="strong">{album.title}</span>
        <span>{album.artist}</span>
        <span className="soft">
          {album.master_id === null
            ? joinParts([album.year, first?.label, first?.catalog_number])
            : joinParts([album.year && `ab ${album.year}`, "alle Pressungen"])}
        </span>
        {(hasMatch || album.in_collection) && (
          <span className="badges">
            {hasMatch && <span className="sticker">Katalognummer passt</span>}
            {album.in_collection && (
              <span className="owned">
                <Check aria-hidden size={14} /> In deiner Sammlung
              </span>
            )}
          </span>
        )}
      </span>
    </Link>
  );
}
