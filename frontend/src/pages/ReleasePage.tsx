import { Heart, Plus } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";

import { useRelease } from "../api/catalog";
import { useAddToCollection } from "../api/collection";
import type { ReleaseView } from "../api/generated/ReleaseView";
import { errorMessage } from "../api/messages";
import { useAddToWishlist, usePurchaseWish } from "../api/wishlist";
import { PurchaseForm } from "../features/purchase/PurchaseForm";
import { ReleaseDetails } from "../features/release/ReleaseDetails";
import { count } from "../lib/format";
import { Dialog } from "../ui/Dialog";
import { Notice } from "../ui/Notice";
import { PageHeader } from "../ui/PageHeader";
import { Failure, Loading } from "../ui/Status";

/** A pressing that can be added to the collection or the wishlist. */
export function ReleasePage() {
  const release = useRelease(Number(useParams()["id"]));
  return (
    <div className="stack full">
      <PageHeader title={release.data?.title ?? "Pressung"} parent="/hinzufuegen" hideTitle />
      {release.isPending && <Loading label="Pressung wird geladen …" />}
      {release.isError && <Failure error={release.error} onRetry={() => void release.refetch()} />}
      {release.data && (
        <ReleaseDetails release={release.data}>
          <Actions release={release.data} />
        </ReleaseDetails>
      )}
    </div>
  );
}

function Actions({ release }: { release: ReleaseView }) {
  const navigate = useNavigate();
  const [isAdding, setIsAdding] = useState(false);
  const add = useAddToCollection(release.id);
  const purchase = usePurchaseWish(release.wishlist_item_id ?? 0);
  const wish = useAddToWishlist(release.id);
  // A record from the wishlist disappears there when it is added.
  const save = release.wishlist_item_id === null ? add : purchase;

  return (
    <div className="stack">
      <Owned release={release} />
      <div className="button-row">
        <button
          type="button"
          className="button button-primary"
          onClick={() => {
            setIsAdding(true);
          }}
        >
          <Plus aria-hidden size={18} />
          {release.wishlist_item_id === null ? "In die Sammlung" : "Gekauft"}
        </button>
        {release.wishlist_item_id === null ? (
          <button
            type="button"
            className="button"
            disabled={wish.isPending}
            onClick={() => {
              wish.mutate();
            }}
          >
            <Heart aria-hidden size={18} />
            Auf die Wunschliste
          </button>
        ) : (
          <Link className="button" to="/wunschliste">
            <Heart aria-hidden size={18} fill="currentColor" />
            Auf der Wunschliste
          </Link>
        )}
      </div>
      {wish.isError && <Notice tone="error">{errorMessage(wish.error)}</Notice>}
      {isAdding && (
        <Dialog
          title="In die Sammlung"
          onClose={() => {
            setIsAdding(false);
          }}
        >
          <PurchaseForm
            notes={release.wishlist_notes}
            submitLabel="Aufnehmen"
            isPending={save.isPending}
            error={save.error}
            onSubmit={(input) => {
              save.mutate(input, {
                onSuccess: ({ id }) => void navigate(`/sammlung/${id}`, { replace: true }),
              });
            }}
          />
        </Dialog>
      )}
    </div>
  );
}

function Owned({ release }: { release: ReleaseView }) {
  if (release.copies > 0) {
    return (
      <Notice tone="info">
        Diese Pressung hast du schon{release.copies > 1 && ` (${count(release.copies, "Exemplar", "Exemplare")})`}.
      </Notice>
    );
  }
  if (release.other_pressings > 0) {
    return (
      <Notice tone="info">
        Von diesem Album hast du schon {count(release.other_pressings, "andere Pressung", "andere Pressungen")}.
      </Notice>
    );
  }
  if (release.source === null && release.wishlist_item_id === null) {
    return (
      <Notice tone="info">
        Die Angaben sind gespeichert, aber die Platte ist noch in keiner Liste. Wähle, wohin sie gehört.
      </Notice>
    );
  }
  return null;
}
