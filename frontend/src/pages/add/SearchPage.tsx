import { useState } from "react";
import { Link, useLocation, useSearchParams } from "react-router";

import { useTextSearch, type TextSearch } from "../../api/catalog";
import type { Album } from "../../api/generated/Album";
import type { RecognitionView } from "../../api/generated/RecognitionView";
import { searchFrom, searchParams } from "../../features/add/textSearch";
import { count } from "../../lib/format";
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
      <PageHeader title="Nach Titel suchen" parent="/hinzufuegen" />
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

type FormProps = { initial: TextSearch; onSubmit: (search: TextSearch) => void };

function SearchForm({ initial, onSubmit }: FormProps) {
  const [artist, setArtist] = useState(initial.artist);
  const [title, setTitle] = useState(initial.title);
  const [catalogNumber, setCatalogNumber] = useState(initial.catalogNumber);
  const values = { artist: artist.trim(), title: title.trim(), catalogNumber: catalogNumber.trim() };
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
  if (result.isError) {
    return <Failure error={result.error} onRetry={() => void result.refetch()} />;
  }
  const { albums } = result.data;
  if (albums.length === 0) {
    const manual = searchParams(search);
    return (
      <div className="stack">
        <p>Dazu gibt es keine Schallplatte. Prüfe die Schreibweise oder lass ein Feld leer.</p>
        <Link className="button" to={`/hinzufuegen/manuell?${manual}`}>
          Manuell erfassen
        </Link>
      </div>
    );
  }
  return (
    <section className="stack full">
      <h2>{count(albums.length, "Album", "Alben")}</h2>
      <ul className="pressings">
        {albums.map((album) => (
          <li key={album.master_id ?? album.pressings[0]?.id}>
            <AlbumLink album={album} catalogNumber={search.catalogNumber} />
          </li>
        ))}
      </ul>
    </section>
  );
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
        {hasMatch && (
          <span className="badges">
            <span className="sticker">Katalognummer passt</span>
          </span>
        )}
      </span>
    </Link>
  );
}
