import { Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { useNavigate, useParams } from "react-router";

import { useCollectionItem, useDeleteFromCollection, useUpdatePurchase } from "../api/collection";
import type { CollectionItem } from "../api/generated/CollectionItem";
import type { Purchase } from "../api/generated/Purchase";
import { errorMessage } from "../api/messages";
import { PurchaseForm } from "../features/purchase/PurchaseForm";
import { ReleaseDetails } from "../features/release/ReleaseDetails";
import { formatDate, formatPrice } from "../lib/format";
import { conditions } from "../lib/labels";
import { Dialog } from "../ui/Dialog";
import { Notice } from "../ui/Notice";
import { PageHeader } from "../ui/PageHeader";
import { Failure, Loading } from "../ui/Status";

/** A record of the collection. */
export function CollectionItemPage() {
  const item = useCollectionItem(Number(useParams()["id"]));
  return (
    <div className="stack full">
      <PageHeader title={item.data?.release.title ?? "Platte"} parent="/" hideTitle />
      {item.isPending && <Loading label="Platte wird geladen …" />}
      {item.isError && <Failure error={item.error} onRetry={() => void item.refetch()} />}
      {item.data && (
        <ReleaseDetails release={item.data.release}>
          <Copy item={item.data} />
        </ReleaseDetails>
      )}
    </div>
  );
}

function Copy({ item }: { item: CollectionItem }) {
  const [open, setOpen] = useState<"edit" | "delete" | null>(null);
  const close = () => {
    setOpen(null);
  };
  return (
    <section className="copy" aria-labelledby="copy-title">
      <header>
        <h2 id="copy-title">Dein Exemplar</h2>
        <button
          type="button"
          className="icon-button"
          aria-label="Kaufangaben bearbeiten"
          onClick={() => {
            setOpen("edit");
          }}
        >
          <Pencil aria-hidden size={18} />
        </button>
        <button
          type="button"
          className="icon-button"
          aria-label="Aus der Sammlung löschen"
          onClick={() => {
            setOpen("delete");
          }}
        >
          <Trash2 aria-hidden size={18} />
        </button>
      </header>
      <PurchaseFacts purchase={item.purchase} />
      {open === "edit" && <EditDialog item={item} onClose={close} />}
      {open === "delete" && <DeleteDialog item={item} onClose={close} />}
    </section>
  );
}

function PurchaseFacts({ purchase }: { purchase: Purchase }) {
  const { purchase_date, shop, price_cents, currency, media_condition, sleeve_condition, notes } = purchase;
  const bought = [
    purchase_date && `am ${formatDate(purchase_date)}`,
    shop && `bei ${shop}`,
    price_cents !== null && `für ${formatPrice(price_cents, currency)}`,
  ].filter(Boolean);
  const grades = [
    { label: "Platte", part: "record", grade: media_condition },
    { label: "Hülle", part: "sleeve", grade: sleeve_condition },
  ] as const;
  return (
    <>
      <p>{bought.length > 0 ? `Gekauft ${bought.join(" ")}` : "Noch keine Kaufangaben."}</p>
      {(media_condition ?? sleeve_condition) && (
        <dl className="copy-grades">
          {grades.map(
            ({ label, part, grade }) =>
              grade && (
                <div key={label}>
                  <dt>{label}</dt>
                  <dd>
                    <span className="grade grade-on">{grade}</span>{" "}
                    {conditions.find((condition) => condition.grade === grade)?.[part]}
                  </dd>
                </div>
              ),
          )}
        </dl>
      )}
      {notes && <p className="notes">{notes}</p>}
    </>
  );
}

function EditDialog({ item, onClose }: { item: CollectionItem; onClose: () => void }) {
  const update = useUpdatePurchase(item.id);
  return (
    <Dialog title="Kaufangaben" onClose={onClose}>
      <PurchaseForm
        initial={item.purchase}
        submitLabel="Speichern"
        isPending={update.isPending}
        error={update.error}
        onSubmit={(purchase) => {
          update.mutate(purchase, { onSuccess: onClose });
        }}
      />
    </Dialog>
  );
}

function DeleteDialog({ item, onClose }: { item: CollectionItem; onClose: () => void }) {
  const navigate = useNavigate();
  const remove = useDeleteFromCollection(item.id);
  return (
    <Dialog title="Platte löschen?" onClose={onClose}>
      <div className="form">
        <p>
          «{item.release.title}» von {item.release.artist} verschwindet mit allen Kaufangaben aus deiner
          Sammlung. Das lässt sich nicht rückgängig machen.
        </p>
        {remove.isError && <Notice tone="error">{errorMessage(remove.error)}</Notice>}
        <div className="button-row">
          <button
            type="button"
            className="button button-danger"
            disabled={remove.isPending}
            onClick={() => {
              remove.mutate(undefined, { onSuccess: () => void navigate("/", { replace: true }) });
            }}
          >
            Löschen
          </button>
          <button type="button" className="button" onClick={onClose}>
            Behalten
          </button>
        </div>
      </div>
    </Dialog>
  );
}
