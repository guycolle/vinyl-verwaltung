import { NotebookPen, ShoppingBag, Store, Trash2 } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate } from "react-router";

import type { WishlistEntry } from "../api/generated/WishlistEntry";
import { errorMessage } from "../api/messages";
import { useDeleteWish, usePurchaseWish, useUpdateWish, useWishlist } from "../api/wishlist";
import { BuyDialog } from "../features/purchase/BuyDialog";
import { PurchaseForm } from "../features/purchase/PurchaseForm";
import { count } from "../lib/format";
import { joinParts } from "../lib/text";
import { Cover } from "../ui/Cover";
import { Dialog } from "../ui/Dialog";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { PageHeader } from "../ui/PageHeader";
import { Failure, Loading } from "../ui/Status";

export function WishlistPage() {
  const wishlist = useWishlist();
  const entries = wishlist.data ?? [];
  return (
    <div className="stack full">
      <PageHeader title="Wunschliste" />
      {wishlist.isPending && <Loading label="Wunschliste wird geladen …" />}
      {wishlist.isError && <Failure error={wishlist.error} onRetry={() => void wishlist.refetch()} />}
      {wishlist.isSuccess && entries.length === 0 && (
        <div className="empty">
          <h2>Noch keine Wünsche</h2>
          <p>Suche eine Platte und wähle «Auf die Wunschliste». Hast du sie gekauft, wandert sie in die Bibliothek.</p>
          <Link className="button button-primary" to="/hinzufuegen">
            Platte suchen
          </Link>
        </div>
      )}
      {entries.length > 0 && (
        <>
          <p className="soft">{count(entries.length, "Platte", "Platten")}</p>
          <ul className="wishes">
            {entries.map((entry) => (
              <li key={entry.id} className="wish">
                <Wish entry={entry} />
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

function Wish({ entry }: { entry: WishlistEntry }) {
  const [open, setOpen] = useState<"buy" | "purchase" | "notes" | "delete" | null>(null);
  const close = () => {
    setOpen(null);
  };
  return (
    <>
      <Link to={`/pressung/${entry.release_id}`} className="wish-cover" tabIndex={-1} aria-hidden>
        <Cover url={entry.cover_url} title={entry.title} />
      </Link>
      <div className="wish-text">
        <h2>
          <Link to={`/pressung/${entry.release_id}`}>{entry.title}</Link>
        </h2>
        <p>{entry.artist}</p>
        <p className="soft small">{joinParts([entry.year, entry.label, entry.catalog_number])}</p>
        {entry.notes && <p className="wish-notes">{entry.notes}</p>}
      </div>
      <div className="wish-actions">
        <button
          type="button"
          className="button wish-buy"
          onClick={() => {
            setOpen("buy");
          }}
        >
          <Store aria-hidden size={18} />
          Jetzt kaufen<span className="visually-hidden">: {entry.title}</span>
        </button>
        <button
          type="button"
          className="button"
          onClick={() => {
            setOpen("purchase");
          }}
        >
          <ShoppingBag aria-hidden size={18} />
          Gekauft<span className="visually-hidden">: {entry.title}</span>
        </button>
        <button
          type="button"
          className="icon-button"
          aria-label={`Notiz zu ${entry.title} bearbeiten`}
          onClick={() => {
            setOpen("notes");
          }}
        >
          <NotebookPen aria-hidden size={18} />
        </button>
        <button
          type="button"
          className="icon-button"
          aria-label={`${entry.title} von der Wunschliste löschen`}
          onClick={() => {
            setOpen("delete");
          }}
        >
          <Trash2 aria-hidden size={18} />
        </button>
      </div>
      {open === "buy" && <BuyDialog entry={entry} onClose={close} />}
      {open === "purchase" && <PurchaseDialog entry={entry} onClose={close} />}
      {open === "notes" && <NotesDialog entry={entry} onClose={close} />}
      {open === "delete" && <DeleteDialog entry={entry} onClose={close} />}
    </>
  );
}

type DialogProps = { entry: WishlistEntry; onClose: () => void };

function PurchaseDialog({ entry, onClose }: DialogProps) {
  const navigate = useNavigate();
  const purchase = usePurchaseWish(entry.id);
  return (
    <Dialog title={`«${entry.title}» gekauft`} onClose={onClose}>
      <PurchaseForm
        notes={entry.notes}
        submitLabel="In die Sammlung"
        isPending={purchase.isPending}
        error={purchase.error}
        onSubmit={(input) => {
          purchase.mutate(input, { onSuccess: ({ id }) => void navigate(`/sammlung/${id}`) });
        }}
      />
    </Dialog>
  );
}

function NotesDialog({ entry, onClose }: DialogProps) {
  const [notes, setNotes] = useState(entry.notes ?? "");
  const update = useUpdateWish(entry.id);
  return (
    <Dialog title="Notiz" onClose={onClose}>
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          update.mutate(notes, { onSuccess: onClose });
        }}
      >
        <Field label={`Notiz zu «${entry.title}»`}>
          {(control) => (
            <textarea
              {...control}
              rows={4}
              maxLength={5000}
              value={notes}
              onChange={(event) => {
                setNotes(event.target.value);
              }}
            />
          )}
        </Field>
        {update.isError && <Notice tone="error">{errorMessage(update.error)}</Notice>}
        <button type="submit" className="button button-primary" disabled={update.isPending}>
          Speichern
        </button>
      </form>
    </Dialog>
  );
}

function DeleteDialog({ entry, onClose }: DialogProps) {
  const remove = useDeleteWish(entry.id);
  return (
    <Dialog title="Von der Wunschliste löschen?" onClose={onClose}>
      <div className="form">
        <p>
          «{entry.title}» von {entry.artist} wird mit der Notiz gelöscht.
        </p>
        {remove.isError && <Notice tone="error">{errorMessage(remove.error)}</Notice>}
        <div className="button-row">
          <button
            type="button"
            className="button button-danger"
            disabled={remove.isPending}
            onClick={() => {
              // The entry disappears together with this dialog.
              remove.mutate();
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
