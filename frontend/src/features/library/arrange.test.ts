import type { CollectionEntry } from "../../api/generated/CollectionEntry";
import { arrange, noGenre, type View } from "./arrange";

function entry(id: number, artist: string, title: string, values: Partial<CollectionEntry> = {}): CollectionEntry {
  return {
    id,
    artist,
    title,
    year: null,
    label: null,
    catalog_number: null,
    format: null,
    genres: [],
    cover_url: null,
    purchase_date: null,
    media_condition: null,
    created_at: 0,
    ...values,
  };
}

const entries = [
  entry(1, "Züri West", "Haubi Songs", { year: 1990, genres: ["Rock"], purchase_date: "2024-05-01" }),
  entry(2, "The Beatles", "Revolver", { year: 1966, genres: ["Rock", "Pop"] }),
  entry(3, "Björk", "Post", { year: 1995, genres: ["Electronic"], purchase_date: "2026-01-02" }),
  entry(4, "The Beatles", "Help!", { year: 1965, genres: ["Rock"], purchase_date: "2026-01-02" }),
  entry(5, "Äl Jawala", "Lost in Manele", { label: "Jawa" }),
];
const all: View = { search: "", genre: "", order: "interpret" };
const ids = (view: Partial<View>) => arrange(entries, { ...all, ...view }).map(({ id }) => id);

test("sorts by artist without «The», then by year", () => {
  expect(ids({})).toEqual([5, 4, 2, 3, 1]);
});

test("sorts by purchase date, newest first and unknown last", () => {
  expect(ids({ order: "kaufdatum" })).toEqual([4, 3, 1, 5, 2]);
});

test("sorts by year, oldest first and unknown last", () => {
  expect(ids({ order: "jahr" })).toEqual([4, 2, 1, 3, 5]);
});

test("filters by genre", () => {
  expect(ids({ genre: "Rock" })).toEqual([4, 2, 1]);
  expect(ids({ genre: noGenre })).toEqual([5]);
});

test("searches in several fields at once", () => {
  expect(ids({ search: "bjork" })).toEqual([3]);
  expect(ids({ search: "beatles 1966" })).toEqual([2]);
  expect(ids({ search: "jawa" })).toEqual([5]);
  // The German name of the genre.
  expect(ids({ search: "elektronisch" })).toEqual([3]);
  expect(ids({ search: "beatles", genre: "Pop" })).toEqual([2]);
});

test("does not change the original list", () => {
  arrange(entries, all);
  expect(entries[0]?.id).toBe(1);
});
