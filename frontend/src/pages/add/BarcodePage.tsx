import { useState } from "react";
import { Link, useSearchParams } from "react-router";

import { useBarcodeSearch } from "../../api/catalog";
import { BarcodeScanner } from "../../features/add/BarcodeScanner";
import { PressingList } from "../../features/add/PressingList";
import { count } from "../../lib/format";
import { Field } from "../../ui/Field";
import { PageHeader } from "../../ui/PageHeader";
import { Failure, Loading } from "../../ui/Status";

/** The barcode is part of the address, so «back» leads from a pressing to the results. */
export function BarcodePage() {
  const [params, setParams] = useSearchParams();
  const barcode = params.get("nr") ?? "";
  if (barcode !== "") {
    return <Results key={barcode} barcode={barcode} />;
  }
  return (
    <div className="stack narrow">
      <PageHeader title="Barcode scannen" parent="/hinzufuegen" />
      <BarcodeScanner
        onScan={(nr) => {
          setParams({ nr });
        }}
      />
      <NumberForm
        onSubmit={(nr) => {
          setParams({ nr });
        }}
      />
    </div>
  );
}

function NumberForm({ onSubmit }: { onSubmit: (barcode: string) => void }) {
  const [value, setValue] = useState("");
  const [error, setError] = useState<string>();
  return (
    <form
      className="inline-form"
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        const digits = value.replace(/[\s-]/g, "");
        if (/^\d{8,14}$/.test(digits)) {
          onSubmit(digits);
        } else {
          setError("Ein Barcode hat 8 bis 14 Ziffern.");
        }
      }}
    >
      <Field label="Oder Nummer eintippen" error={error} className="grow">
        {(control) => (
          <input
            {...control}
            inputMode="numeric"
            autoComplete="off"
            value={value}
            onChange={(event) => {
              setValue(event.target.value);
              setError(undefined);
            }}
          />
        )}
      </Field>
      <button type="submit" className="button">
        Suchen
      </button>
    </form>
  );
}

function Results({ barcode }: { barcode: string }) {
  const search = useBarcodeSearch(barcode);
  const pressings = search.data?.pressings ?? [];
  return (
    <div className="stack">
      <PageHeader title="Pressung wählen" parent="/hinzufuegen/barcode" />
      <p className="soft">
        Barcode {barcode}
        {pressings.length > 0 && `: ${count(pressings.length, "Pressung", "Pressungen")}`}
      </p>
      {search.isPending && <Loading label="Pressungen werden gesucht …" />}
      {search.isError && <Failure error={search.error} onRetry={() => void search.refetch()} />}
      {search.isSuccess && pressings.length === 0 && (
        <>
          <p>Zu diesem Barcode gibt es weder bei Discogs noch bei MusicBrainz einen Eintrag.</p>
          <div className="button-row">
            <Link className="button button-primary" to="/hinzufuegen/suche">
              Nach Titel suchen
            </Link>
            <Link className="button" to={`/hinzufuegen/manuell?barcode=${barcode}`}>
              Manuell erfassen
            </Link>
          </div>
        </>
      )}
      <PressingList pressings={pressings} />
    </div>
  );
}
