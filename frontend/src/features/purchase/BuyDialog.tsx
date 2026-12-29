import type { OffersView } from "../../api/generated/OffersView";
import type { Shop } from "../../api/generated/Shop";
import type { WishlistEntry } from "../../api/generated/WishlistEntry";
import { errorMessage } from "../../api/messages";
import { useOffers, useShops } from "../../api/wishlist";
import { count, formatPrice } from "../../lib/format";
import { Dialog } from "../../ui/Dialog";
import { OutsideLink } from "../../ui/OutsideLink";
import { Failure, Loading } from "../../ui/Status";

type Props = { entry: WishlistEntry; onClose: () => void };

/** Where a wanted record is for sale. The search starts when the dialog opens. */
export function BuyDialog({ entry, onClose }: Props) {
  const offers = useOffers(entry.id);
  return (
    <Dialog title={`«${entry.title}» kaufen`} onClose={onClose}>
      <div className="stack">
        <Shops entry={entry} />
        {/* Discogs does not know records that were entered by hand. */}
        {offers.data !== null && (
          <section className="buy-section">
            <h3>Discogs</h3>
            {offers.isPending && <p className="soft">Angebote werden geladen …</p>}
            {offers.isError && <p>{errorMessage(offers.error)}</p>}
            {offers.data && <Offers offers={offers.data} />}
          </section>
        )}
      </div>
    </Dialog>
  );
}

function Shops({ entry }: { entry: WishlistEntry }) {
  const search = useShops(entry.id);
  const shops = search.data?.shops ?? [];
  const isUnconfirmed = shops.some((shop) => !shop.is_confirmed);
  const query = new URLSearchParams({ q: `${entry.artist} ${entry.title} Vinyl kaufen Schweiz` });
  return (
    <section className="buy-section">
      <h3>Shops</h3>
      {search.isFetching ? (
        <Loading label="Shops werden gesucht. Das dauert bis zu einer Minute." />
      ) : (
        <>
          {search.isError && <Failure error={search.error} onRetry={() => void search.refetch()} />}
          {search.isSuccess && shops.length === 0 && <p>Die Suche hat keinen Shop mit diesem Album gefunden.</p>}
          {shops.length > 0 && (
            <>
              <ul className="shops">
                {shops.map((shop) => (
                  <li key={shop.url}>
                    <ShopLink shop={shop} />
                  </li>
                ))}
              </ul>
              <p className="soft small">
                Gefunden von einer KI mit Websuche. Preis und Verfügbarkeit siehst du erst im Shop.
                {isUnconfirmed && " Die Adressen sind nicht geprüft, einzelne können ins Leere führen."}
              </p>
            </>
          )}
          {shops.length === 0 && (
            <p>
              <OutsideLink href={`https://www.google.com/search?${query}`}>Selbst bei Google suchen</OutsideLink>
            </p>
          )}
        </>
      )}
    </section>
  );
}

function ShopLink({ shop }: { shop: Shop }) {
  const host = new URL(shop.url).hostname.replace(/^www\./, "");
  return (
    <>
      <OutsideLink href={shop.url}>{shop.name}</OutsideLink>
      {host !== shop.name && <span className="soft small">{host}</span>}
    </>
  );
}

function Offers({ offers }: { offers: OffersView }) {
  const { lowest_price_cents: cents, currency } = offers;
  return (
    <>
      <p>
        {offers.count === 0
          ? "Diese Pressung bietet dort gerade niemand an."
          : `${count(offers.count, "Angebot", "Angebote")} für diese Pressung`}
        {offers.count > 0 && cents !== null && currency !== null && `, ab ${formatPrice(cents, currency)}`}
      </p>
      <ul className="shops">
        {offers.count > 0 && (
          <li>
            <OutsideLink href={offers.url}>Angebote für diese Pressung</OutsideLink>
          </li>
        )}
        {offers.all_pressings_url && (
          <li>
            <OutsideLink href={offers.all_pressings_url}>Angebote für alle Pressungen</OutsideLink>
          </li>
        )}
      </ul>
    </>
  );
}
