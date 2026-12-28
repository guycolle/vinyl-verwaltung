import { Link, useParams, useSearchParams } from "react-router";

import { usePressings } from "../../api/catalog";
import { PressingList } from "../../features/add/PressingList";
import { searchFrom } from "../../features/add/textSearch";
import { PageHeader } from "../../ui/PageHeader";
import { Failure, Loading } from "../../ui/Status";
import { NotFoundPage } from "../NotFoundPage";

/** All pressings of an album. */
export function AlbumPage() {
  const masterId = Number(useParams()["masterId"]);
  if (!Number.isSafeInteger(masterId) || masterId <= 0) {
    return <NotFoundPage />;
  }
  return <Pressings masterId={masterId} />;
}

function Pressings({ masterId }: { masterId: number }) {
  const [params] = useSearchParams();
  const { artist, title, catalogNumber } = searchFrom(params);
  const result = usePressings(masterId, catalogNumber);
  const pressings = result.data?.pressings ?? [];
  return (
    <div className="stack">
      <PageHeader title="Pressung wählen" parent="/hinzufuegen/suche" />
      {title && (
        <p>
          <span className="strong">{title}</span>
          {artist && ` von ${artist}`}
        </p>
      )}
      {result.isPending && <Loading label="Pressungen werden geladen …" />}
      {result.isError && <Failure error={result.error} onRetry={() => void result.refetch()} />}
      {result.isSuccess && pressings.length === 0 && (
        <>
          <p>Discogs kennt von diesem Album keine Schallplatte.</p>
          <Link className="button" to={`/hinzufuegen/manuell?${params}`}>
            Manuell erfassen
          </Link>
        </>
      )}
      <PressingList pressings={pressings} hideTitle />
      {result.data?.truncated && (
        <p className="soft">
          Von diesem Album gibt es noch mehr Pressungen. Findest du deine nicht, dann suche nach der
          Katalognummer auf dem Rücken der Hülle.
        </p>
      )}
    </div>
  );
}
