import { Navigate, useParams } from "react-router";

import { useImport } from "../../api/catalog";
import type { Source } from "../../api/generated/Source";
import { PageHeader } from "../../ui/PageHeader";
import { Failure, Loading } from "../../ui/Status";

/** Loads a pressing into our catalog and moves on to its page. */
export function ImportPage({ source }: { source: Source }) {
  const id = useParams()["id"] ?? "";
  const release = useImport(source, id);
  if (release.isSuccess) {
    return <Navigate to={`/pressung/${release.data.id}`} replace />;
  }
  return (
    <div className="stack">
      <PageHeader title="Pressung" parent="/hinzufuegen" />
      {release.isPending && <Loading label="Titelliste und Cover werden geladen …" />}
      {release.isError && <Failure error={release.error} onRetry={() => void release.refetch()} />}
    </div>
  );
}
