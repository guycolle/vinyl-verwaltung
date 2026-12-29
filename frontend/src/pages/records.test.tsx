import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { CollectionEntry } from "../api/generated/CollectionEntry";
import type { CollectionItem } from "../api/generated/CollectionItem";
import type { WishlistEntry } from "../api/generated/WishlistEntry";
import { anna, bodies, mockBackend } from "../test/backend";
import { renderApp } from "../test/render";

const record: CollectionEntry = {
  id: 1,
  artist: "Marta Quell",
  title: "Unter dem Eis",
  year: 1974,
  label: "Nordton",
  catalog_number: "NO 1",
  format: "Vinyl, LP",
  genres: ["Jazz"],
  cover_url: null,
  purchase_date: "2026-01-02",
  media_condition: "NM",
  created_at: 0,
};
const collection = [
  record,
  { ...record, id: 2, artist: "Die Nachtfalter", title: "Licht aus", genres: ["Rock"], media_condition: null },
];

const item: CollectionItem = {
  id: 1,
  created_at: 0,
  release: {
    id: 9,
    source: null,
    source_url: null,
    artist: "Marta Quell",
    title: "Unter dem Eis",
    year: 1974,
    country: "Germany",
    label: "Nordton",
    catalog_number: "NO 1",
    barcode: null,
    format: "Vinyl, LP",
    genres: ["Jazz"],
    styles: [],
    cover_url: null,
    description: { text: "Kurzer Text.", source: "ai", url: null, language: "de" },
    tracks: [],
    copies: 1,
    other_pressings: 0,
    wishlist_item_id: null,
    wishlist_notes: null,
  },
  purchase: {
    purchase_date: "2026-01-02",
    shop: "Rillenladen",
    price_cents: 120000,
    currency: "CHF",
    media_condition: "NM",
    sleeve_condition: "VG",
    notes: "Beilage fehlt",
  },
};

const wish: WishlistEntry = {
  id: 4,
  release_id: 9,
  artist: "Marta Quell",
  title: "Unter dem Eis",
  year: 1974,
  label: "Nordton",
  catalog_number: "NO 1",
  format: null,
  genres: [],
  cover_url: null,
  notes: "Max. 40 Franken",
  created_at: 0,
};

const base = {
  "GET /api/me": { json: anna },
  "GET /api/collection/shops": { json: [] },
  "GET /api/collection": { json: collection },
  "GET /api/collection/1": { json: item },
};

const titles = () => screen.getAllByRole("link", { name: /Unter dem Eis|Licht aus/ }).map((link) => link.textContent);

test("searches, filters and remembers it after a visit to a record", async () => {
  mockBackend(base);
  const user = userEvent.setup();
  renderApp("/");
  expect(await screen.findByText("2 Platten")).toBeVisible();
  expect(titles()).toEqual([expect.stringContaining("Licht aus"), expect.stringContaining("Unter dem Eis")]);

  await user.selectOptions(screen.getByLabelText("Genre"), "Jazz");
  expect(screen.getByText("1 von 2 Platten")).toBeVisible();
  await user.type(screen.getByLabelText("Suche"), "xyz");
  expect(screen.getByText("Keine Platte passt zu dieser Auswahl.")).toBeVisible();
  await user.clear(screen.getByLabelText("Suche"));
  await user.click(screen.getByRole("link", { name: /Unter dem Eis/ }));

  expect(await screen.findByText(/am 2.1.2026 bei Rillenladen für CHF 1'200.00/)).toBeVisible();
  expect(screen.getByText(/Von einer KI/)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Zurück" }));
  expect(await screen.findByText("1 von 2 Platten")).toBeVisible();
  expect(screen.getByLabelText("Genre")).toHaveValue("Jazz");
});

test("keeps the cursor in the middle of the search text", async () => {
  mockBackend(base);
  const user = userEvent.setup();
  renderApp("/?suche=Unter+dm");
  const search = await screen.findByLabelText<HTMLInputElement>("Suche");
  await user.type(search, "e", { initialSelectionStart: 7, initialSelectionEnd: 7 });
  expect(search).toHaveValue("Unter dem");
  expect(search.selectionStart).toBe(8);
});

test("invites to add the first record", async () => {
  mockBackend({ ...base, "GET /api/collection": { json: [] } });
  renderApp("/");
  expect(await screen.findByRole("link", { name: "Erste Platte hinzufügen" })).toHaveAttribute("href", "/hinzufuegen");
});

test("edits the purchase", async () => {
  const backend = mockBackend({ ...base, "PUT /api/collection/1": { status: 204 } });
  const user = userEvent.setup();
  renderApp("/sammlung/1");
  await user.click(await screen.findByRole("button", { name: "Kaufangaben bearbeiten" }));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByLabelText("Preis")).toHaveValue("1200.00");
  const sleeve = within(dialog.getByRole("group", { name: /Zustand der Hülle/ }));
  // Only a record has a sound.
  const media = within(dialog.getByRole("group", { name: /Zustand der Platte/ }));
  expect(media.getByRole("radio", { name: "VG gut, hörbare Spuren" })).toBeInTheDocument();
  expect(sleeve.getByRole("radio", { name: "VG gut, sichtbar abgenutzt" })).toBeChecked();
  expect(sleeve.queryByRole("radio", { name: /hörbar|gespielt/ })).not.toBeInTheDocument();
  // A second click removes the grade.
  await user.click(sleeve.getByRole("radio", { name: /^VG gut/ }));
  expect(dialog.getByLabelText("Shop")).toHaveDisplayValue("Rillenladen");
  await user.selectOptions(dialog.getByLabelText("Shop"), "Keine Angabe");
  await user.click(dialog.getByRole("button", { name: "Speichern" }));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
  expect(bodies(backend, "PUT /api/collection/1")).toEqual([
    { ...item.purchase, shop: "", sleeve_condition: null },
  ]);
});

test("deletes only after a confirmation", async () => {
  const backend = mockBackend({ ...base, "DELETE /api/collection/1": { status: 204 } });
  const user = userEvent.setup();
  renderApp("/sammlung/1");
  const open = await screen.findByRole("button", { name: "Aus der Sammlung löschen" });
  await user.click(open);
  await user.click(screen.getByRole("button", { name: "Behalten" }));
  expect(bodies(backend, "DELETE /api/collection/1")).toHaveLength(0);
  await user.click(open);
  await user.click(screen.getByRole("button", { name: "Löschen" }));
  expect(await screen.findByRole("heading", { name: "Bibliothek" })).toBeVisible();
  expect(bodies(backend, "DELETE /api/collection/1")).toHaveLength(1);
});

test("moves a wish into the collection", async () => {
  let entries = [wish];
  const backend = mockBackend({
    ...base,
    "GET /api/wishlist": () => ({ json: entries }),
    // Slower than the wishlist, so the wish disappears first.
    "GET /api/collection/shops": async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
      return { json: [] };
    },
    "POST /api/wishlist/4/purchase": () => {
      entries = [];
      return { json: { id: 1 } };
    },
  });
  const user = userEvent.setup();
  renderApp("/wunschliste");
  expect(await screen.findByText("Max. 40 Franken")).toBeVisible();
  await user.click(screen.getByRole("button", { name: /Gekauft/ }));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByLabelText("Notiz")).toHaveValue("Max. 40 Franken");
  await user.type(dialog.getByLabelText("Preis"), "40");
  await user.click(dialog.getByRole("button", { name: "In die Sammlung" }));
  expect(await screen.findByRole("heading", { name: "Dein Exemplar" })).toBeVisible();
  expect(bodies(backend, "POST /api/wishlist/4/purchase")).toMatchObject([{ price_cents: 4000, currency: "CHF" }]);
});

test("changes the note of a wish and deletes it", async () => {
  let entries = [wish];
  const backend = mockBackend({
    ...base,
    "GET /api/wishlist": () => ({ json: entries }),
    "PUT /api/wishlist/4": () => {
      entries = [{ ...wish, notes: "Neu" }];
      return { status: 204 };
    },
    "DELETE /api/wishlist/4": () => {
      entries = [];
      return { status: 204 };
    },
  });
  const user = userEvent.setup();
  renderApp("/wunschliste");
  await user.click(await screen.findByRole("button", { name: /Notiz zu/ }));
  const input = screen.getByLabelText(/Notiz zu «/);
  await user.clear(input);
  await user.type(input, "Neu");
  await user.click(screen.getByRole("button", { name: "Speichern" }));
  expect(await screen.findByText("Neu")).toBeVisible();
  expect(bodies(backend, "PUT /api/wishlist/4")).toEqual([{ notes: "Neu" }]);

  await user.click(screen.getByRole("button", { name: /von der Wunschliste löschen/ }));
  await user.click(screen.getByRole("button", { name: "Löschen" }));
  expect(await screen.findByText("Noch keine Wünsche")).toBeVisible();
});

test("shows statistics that lead to the filtered library", async () => {
  mockBackend({
    ...base,
    "GET /api/statistics": {
      json: {
        records: 1200,
        records_without_price: 1,
        spent: [
          { currency: "CHF", cents: 4567890, records: 1100 },
          { currency: "EUR", cents: 990, records: 99 },
        ],
        genres: [
          { genre: "Classical", records: 900 },
          { genre: null, records: 300 },
        ],
      },
    },
  });
  renderApp("/statistik");
  expect(await screen.findByText("1'200")).toBeVisible();
  expect(screen.getByText("CHF 45'678.90")).toBeVisible();
  expect(screen.getByText("1 Platte hat keinen Preis")).toBeVisible();
  const classical = screen.getByRole("link", { name: /Klassik/ });
  expect(classical).toHaveTextContent("900 Platten, 75 % der Sammlung");
  expect(classical).toHaveAttribute("href", "/?genre=Classical");
  expect(screen.getByRole("link", { name: /Ohne Genre/ })).toHaveAttribute("href", "/?genre=ohne");
});
