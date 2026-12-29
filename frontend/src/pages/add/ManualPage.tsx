import { useMutation } from "@tanstack/react-query";
import { ImagePlus } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useNavigate, useSearchParams } from "react-router";

import { request } from "../../api/client";
import type { Created } from "../../api/generated/Created";
import type { ManualInput } from "../../api/generated/ManualInput";
import { errorMessage } from "../../api/messages";
import { parseTracks } from "../../features/add/parseTracks";
import { searchFrom } from "../../features/add/textSearch";
import { genreName, parseGenres } from "../../lib/labels";
import { imageTypes, shrinkImage } from "../../lib/image";
import { Field } from "../../ui/Field";
import { showErrors } from "../../ui/focusInvalid";
import { Notice } from "../../ui/Notice";
import { PageHeader } from "../../ui/PageHeader";

const coverEdge = 1200;

function useCreateRelease() {
  return useMutation({
    mutationFn: async ({ release, cover }: { release: ManualInput; cover: File | null }) => {
      const form = new FormData();
      form.append("release", JSON.stringify(release));
      if (cover) {
        form.append("cover", await shrinkImage(cover, coverEdge), "cover");
      }
      return request<Created>("POST", "/api/releases/manual", { body: form });
    },
  });
}

export function ManualPage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const search = searchFrom(params);
  const [values, setValues] = useState({
    artist: search.artist,
    title: search.title,
    year: search.year,
    country: "",
    label: "",
    catalog_number: search.catalogNumber,
    barcode: params.get("barcode") ?? "",
    format: "Vinyl, LP",
    genres: search.genre && genreName(search.genre),
    tracks: "",
    description: "",
  });
  const [cover, setCover] = useState<File | null>(null);
  const [wasSubmitted, setWasSubmitted] = useState(false);
  const create = useCreateRelease();

  type Name = keyof typeof values;
  const problems: Partial<Record<Name, string>> = {};
  if (values.artist.trim() === "") {
    problems.artist = "Gib den Interpreten an.";
  }
  if (values.title.trim() === "") {
    problems.title = "Gib den Titel an.";
  }
  const year = values.year.trim();
  if (year !== "" && !/^(18[89]|19\d|20\d)\d$/.test(year)) {
    problems.year = "Gib das Jahr mit vier Ziffern an.";
  }

  const input = (name: Name, label: string, props: React.InputHTMLAttributes<HTMLInputElement> = {}) => (
    <Field label={label} error={wasSubmitted ? problems[name] : undefined}>
      {(control) => (
        <input
          autoComplete="off"
          {...props}
          {...control}
          value={values[name]}
          onChange={(event) => {
            setValues({ ...values, [name]: event.target.value });
          }}
        />
      )}
    </Field>
  );
  const area = (name: Name, label: string, rows: number, hint?: string) => (
    <Field label={label} hint={hint}>
      {(control) => (
        <textarea
          {...control}
          rows={rows}
          value={values[name]}
          onChange={(event) => {
            setValues({ ...values, [name]: event.target.value });
          }}
        />
      )}
    </Field>
  );

  return (
    <div className="stack narrow">
      <PageHeader title="Manuell erfassen" parent="/hinzufuegen" />
      <form
        className="form"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          if (Object.keys(problems).length > 0) {
            showErrors(event.currentTarget, () => {
              setWasSubmitted(true);
            });
            return;
          }
          const { genres, tracks, ...rest } = values;
          const release: ManualInput = {
            ...rest,
            year: year === "" ? null : Number(year),
            genres: parseGenres(genres),
            tracks: parseTracks(tracks),
          };
          create.mutate(
            { release, cover },
            { onSuccess: ({ id }) => void navigate(`/pressung/${id}`, { replace: true }) },
          );
        }}
      >
        <CoverPicker file={cover} onChange={setCover} />
        {input("artist", "Interpret", { required: true, maxLength: 300 })}
        {input("title", "Titel", { required: true, maxLength: 300 })}
        <div className="form-row">
          {input("year", "Jahr", { inputMode: "numeric", maxLength: 4 })}
          {input("country", "Land", { maxLength: 100 })}
        </div>
        <div className="form-row">
          {input("label", "Label", { maxLength: 100 })}
          {input("catalog_number", "Katalognummer", { maxLength: 100 })}
        </div>
        <div className="form-row">
          {input("format", "Format", { maxLength: 100 })}
          {input("barcode", "Barcode", { inputMode: "numeric", maxLength: 20 })}
        </div>
        {input("genres", "Genre", { placeholder: "Rock, Jazz", maxLength: 200 })}
        {area("tracks", "Titelliste", 6, "Ein Titel pro Zeile, zum Beispiel «A1 Intro 1:02».")}
        {area("description", "Beschreibung", 3)}
        {create.isError && <Notice tone="error">{errorMessage(create.error)}</Notice>}
        <button type="submit" className="button button-primary" disabled={create.isPending}>
          {create.isPending ? "Wird gespeichert …" : "Speichern und weiter"}
        </button>
      </form>
    </div>
  );
}

function CoverPicker({ file, onChange }: { file: File | null; onChange: (file: File | null) => void }) {
  const id = useId();
  const [preview, setPreview] = useState<string | null>(null);
  useEffect(() => {
    return () => {
      if (preview) {
        URL.revokeObjectURL(preview);
      }
    };
  }, [preview]);

  return (
    <div className="cover-picker">
      <input
        id={id}
        type="file"
        accept={imageTypes}
        className="visually-hidden"
        onChange={(event) => {
          const chosen = event.target.files?.[0] ?? null;
          onChange(chosen);
          setPreview(chosen && URL.createObjectURL(chosen));
        }}
      />
      <label htmlFor={id}>
        {preview ? (
          <img
            src={preview}
            alt="Gewähltes Cover"
            onError={() => {
              // The browser cannot show HEIC, but the server can read it.
              setPreview(null);
            }}
          />
        ) : (
          <ImagePlus aria-hidden size={28} />
        )}
        <span>{file ? `Cover ändern (${file.name})` : "Cover hinzufügen"}</span>
      </label>
    </div>
  );
}
