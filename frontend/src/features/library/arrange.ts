import type { CollectionEntry } from "../../api/generated/CollectionEntry";
import { genreName } from "../../lib/labels";
import { matches } from "../../lib/text";

export const orders = [
  { key: "interpret", label: "Interpret" },
  { key: "kaufdatum", label: "Kaufdatum" },
  { key: "jahr", label: "Jahr" },
] as const;

export type Order = (typeof orders)[number]["key"];

/** Genre filter for records without a genre. */
export const noGenre = "ohne";

export type View = { search: string; genre: string; order: Order };

const collator = new Intl.Collator("de-CH", { sensitivity: "base", numeric: true });

/** «The Beatles» stand under B, like in a record shop. */
function shelfName(artist: string): string {
  return artist.replace(/^the\s+/i, "");
}

function byArtist(a: CollectionEntry, b: CollectionEntry): number {
  return (
    collator.compare(shelfName(a.artist), shelfName(b.artist)) ||
    (a.year ?? Infinity) - (b.year ?? Infinity) ||
    collator.compare(a.title, b.title) ||
    a.id - b.id
  );
}

const compare: Record<Order, (a: CollectionEntry, b: CollectionEntry) => number> = {
  interpret: byArtist,
  // Newest first, without a date at the end.
  kaufdatum: (a, b) => (b.purchase_date ?? "").localeCompare(a.purchase_date ?? "") || b.id - a.id,
  // Oldest first, without a year at the end.
  jahr: (a, b) => (a.year ?? 9999) - (b.year ?? 9999) || byArtist(a, b),
};

/** The records to show, in the chosen order. */
export function arrange(entries: CollectionEntry[], { search, genre, order }: View): CollectionEntry[] {
  return entries
    .filter(
      (entry) =>
        (genre === "" || (genre === noGenre ? entry.genres.length === 0 : entry.genres.includes(genre))) &&
        matches(search, [
          entry.artist,
          entry.title,
          entry.year,
          entry.label,
          entry.catalog_number,
          ...entry.genres.map(genreName),
        ]),
    )
    .sort(compare[order]);
}
