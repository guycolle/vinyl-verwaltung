import { onlineManager } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { Album } from "../../api/generated/Album";
import type { Pressing } from "../../api/generated/Pressing";
import type { ReleaseView } from "../../api/generated/ReleaseView";
import { parseTracks } from "../../features/add/parseTracks";
import { today } from "../../lib/format";
import { anna, bodies, mockBackend } from "../../test/backend";
import { renderApp } from "../../test/render";

const pressing: Pressing = {
  source: "discogs",
  id: "7445961",
  master_id: 42476,
  artist: "Nirvana",
  title: "Nirvana",
  year: 2015,
  country: "Europe",
  label: "DGC",
  catalog_number: "0602547378781",
  format: "Vinyl, LP",
  thumbnail_url: null,
  is_vinyl: true,
  matches_catalog_number: false,
  in_collection: false,
};

const release: ReleaseView = {
  id: 7,
  source: "discogs",
  source_url: "https://www.discogs.com/release/7445961",
  artist: "Nirvana",
  title: "Nirvana",
  year: 2015,
  country: "Europe",
  label: "DGC",
  catalog_number: "0602547378781",
  barcode: "602547378781",
  format: "Vinyl, LP",
  genres: ["Rock"],
  styles: ["Grunge"],
  cover_url: null,
  description: null,
  tracks: [
    { position: "A1", title: "You Know You're Right", duration: "3:38" },
    { position: "B1", title: "In Bloom", duration: null },
  ],
  copies: 0,
  other_pressings: 0,
  wishlist_item_id: null,
  wishlist_notes: null,
};

const base = {
  "GET /api/me": { json: anna },
  "GET /api/collection/shops": { json: ["Rillenladen"] },
  "POST /api/releases/import": { json: release },
  "GET /api/releases/7": { json: release },
  "POST /api/releases/7/description": {
    json: {
      ...release,
      description: { text: "Ein Album.", source: "wikipedia", url: "https://de.wikipedia.org/wiki/X", language: "de" },
    },
  },
};

test("adds a record from the typed barcode to the collection", async () => {
  const backend = mockBackend({
    ...base,
    "GET /api/search/barcode": {
      json: { pressings: [pressing, { ...pressing, id: "2", country: "US", is_vinyl: false, in_collection: true }] },
    },
    "POST /api/collection": { json: { id: 3 } },
    "GET /api/collection/3": {
      json: {
        id: 3,
        release: { ...release, copies: 1 },
        purchase: {
          purchase_date: "2026-11-28",
          shop: "Rillenladen",
          price_cents: 3850,
          currency: "CHF",
          media_condition: "VG+",
          sleeve_condition: null,
          notes: null,
        },
      },
    },
  });
  const user = userEvent.setup();
  renderApp("/hinzufuegen/barcode");

  // The test environment has no camera.
  expect(await screen.findByText(/Kamera lässt sich nicht öffnen/)).toBeVisible();
  const input = screen.getByLabelText("Oder Nummer eintippen");
  await user.type(input, "123{Enter}");
  expect(screen.getByText("Ein Barcode hat 8 bis 14 Ziffern.")).toBeVisible();
  await user.clear(input);
  await user.type(input, "6 02547 37878 1{Enter}");

  const european = await screen.findByRole("link", { name: /2015 · Europa/ });
  const american = screen.getByRole("link", { name: /2015 · USA/ });
  expect(european).not.toHaveTextContent("Keine Schallplatte");
  expect(american).toHaveTextContent("Keine Schallplatte");
  expect(american).toHaveTextContent("In deiner Sammlung");
  await user.click(european);

  expect(await screen.findByRole("heading", { level: 1, name: "Nirvana" })).toBeVisible();
  expect(await screen.findByText("Ein Album.")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Seite B" })).toBeVisible();

  await user.click(screen.getByRole("button", { name: "In die Sammlung" }));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByLabelText("Kaufdatum")).toHaveValue(today());
  await user.type(dialog.getByLabelText("Preis"), "viel");
  await user.click(dialog.getByRole("button", { name: "Aufnehmen" }));
  expect(dialog.getByText(/^Gib einen Betrag wie 38.50 ein/)).toBeVisible();
  expect(dialog.getByLabelText("Preis")).toHaveFocus();
  expect(bodies(backend, "POST /api/collection")).toHaveLength(0);

  await user.clear(dialog.getByLabelText("Preis"));
  await user.type(dialog.getByLabelText("Preis"), "38.50");
  await user.selectOptions(dialog.getByLabelText("Shop"), "Rillenladen");
  const media = within(dialog.getByRole("group", { name: /Zustand der Platte/ }));
  await user.click(media.getByRole("radio", { name: /VG\+/ }));
  await user.click(dialog.getByRole("button", { name: "Aufnehmen" }));

  expect(await screen.findByText(/am 28.11.2026 bei Rillenladen für CHF 38.50/)).toBeVisible();
  expect(bodies(backend, "POST /api/collection")[0]).toMatchObject({
    release_id: 7,
    price_cents: 3850,
    currency: "CHF",
    shop: "Rillenladen",
    media_condition: "VG+",
    sleeve_condition: null,
  });
});

test("offers other ways when the barcode is unknown", async () => {
  mockBackend({ ...base, "GET /api/search/barcode": { json: { pressings: [] } } });
  renderApp("/hinzufuegen/barcode?nr=5012394144777");
  const link = await screen.findByRole("link", { name: "Manuell erfassen" });
  expect(link).toHaveAttribute("href", "/hinzufuegen/manuell?barcode=5012394144777");
  expect(screen.getByRole("link", { name: "Nach Titel suchen" })).toBeVisible();
});

test("filters many pressings by country and text", async () => {
  const pressings = ["Germany", "Germany", "UK", "UK", "US", "Japan"].map((country, index) => ({
    ...pressing,
    id: String(index),
    country,
    label: index === 1 ? "Geffen" : "DGC",
  }));
  mockBackend({ ...base, "GET /api/masters/42476/pressings": { json: { pressings, truncated: false } } });
  const user = userEvent.setup();
  renderApp("/hinzufuegen/album/42476?titel=Nirvana");
  await user.selectOptions(await screen.findByLabelText("Land"), "Deutschland");
  expect(screen.getByText("2 Pressungen")).toBeVisible();
  await user.type(screen.getByLabelText("Filtern"), "geffen");
  expect(screen.getByText("1 Pressung")).toBeVisible();

  await user.click(screen.getByRole("link", { name: /Geffen/ }));
  await user.click(await screen.findByRole("button", { name: "Zurück" }));
  expect(await screen.findByLabelText("Filtern")).toHaveValue("geffen");
  expect(screen.getByLabelText("Land")).toHaveValue("Deutschland");
});

test("says at once that there is no connection", async () => {
  mockBackend({
    ...base,
    "POST /api/collection": () => {
      throw new TypeError("Failed to fetch");
    },
  });
  const user = userEvent.setup();
  renderApp("/pressung/7");
  await user.click(await screen.findByRole("button", { name: "In die Sammlung" }));
  onlineManager.setOnline(false);
  try {
    await user.click(screen.getByRole("button", { name: "Aufnehmen" }));
    expect(await screen.findByText(/^Keine Verbindung zum Server/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Aufnehmen" })).toBeEnabled();
  } finally {
    onlineManager.setOnline(true);
  }
});

test("offers a new shop at the next purchase", async () => {
  const shops: string[] = [];
  const backend = mockBackend({
    ...base,
    "GET /api/collection/shops": () => ({ json: shops }),
    "POST /api/collection": ({ body }) => {
      const { shop } = body as { shop: string };
      if (shop && !shops.includes(shop)) {
        shops.push(shop);
      }
      return { json: { id: 3 } };
    },
    "GET /api/collection/3": { status: 404, json: { code: "not_found" } },
  });
  const user = userEvent.setup();
  const buy = async (choose: () => Promise<void>) => {
    const page = renderApp("/pressung/7");
    await user.click(await screen.findByRole("button", { name: "In die Sammlung" }));
    await choose();
    const purchases = bodies(backend, "POST /api/collection").length;
    await user.click(screen.getByRole("button", { name: "Aufnehmen" }));
    await waitFor(() => {
      expect(bodies(backend, "POST /api/collection")).toHaveLength(purchases + 1);
    });
    page.unmount();
  };

  // Without a list there is only the text field.
  await buy(async () => {
    await user.type(await screen.findByRole("textbox", { name: "Shop" }), "Rillenladen");
  });
  await buy(async () => {
    await screen.findByRole("option", { name: "Rillenladen" });
    await user.selectOptions(screen.getByLabelText("Shop"), "Neuer Shop …");
    expect(screen.getByLabelText("Name des neuen Shops")).toHaveFocus();
    await user.keyboard("Plattenkiste");
  });
  await buy(async () => {
    await screen.findByRole("option", { name: "Plattenkiste" });
    await user.selectOptions(screen.getByLabelText("Shop"), "Neuer Shop …");
    await user.keyboard("Tippfehler");
    await user.selectOptions(screen.getByLabelText("Shop"), "Plattenkiste");
    expect(screen.queryByLabelText("Name des neuen Shops")).not.toBeInTheDocument();
  });
  await buy(async () => {
    await screen.findByRole("option", { name: "Plattenkiste" });
  });
  expect(bodies(backend, "POST /api/collection")).toMatchObject([
    { shop: "Rillenladen" },
    { shop: "Plattenkiste" },
    { shop: "Plattenkiste" },
    { shop: "" },
  ]);
});

test("puts a release on the wishlist", async () => {
  let isOnWishlist = false;
  const backend = mockBackend({
    ...base,
    "GET /api/releases/7": () => ({ json: { ...release, wishlist_item_id: isOnWishlist ? 4 : null } }),
    "POST /api/wishlist": () => {
      isOnWishlist = true;
      return { json: { id: 4 } };
    },
  });
  const user = userEvent.setup();
  renderApp("/pressung/7");
  await user.click(await screen.findByRole("button", { name: "Auf die Wunschliste" }));
  expect(await screen.findByRole("link", { name: "Auf der Wunschliste" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Gekauft" })).toBeVisible();
  expect(bodies(backend, "POST /api/wishlist")).toEqual([{ release_id: 7 }]);
});

test("saves a manual entry", async () => {
  const backend = mockBackend({
    ...base,
    "POST /api/releases/manual": { json: { id: 7 } },
    "GET /api/releases/7": { json: { ...release, source: null, source_url: null } },
  });
  const user = userEvent.setup();
  renderApp("/hinzufuegen/manuell?titel=Demo");
  await user.click(await screen.findByRole("button", { name: "Speichern und weiter" }));
  expect(screen.getByText("Gib den Interpreten an.")).toBeVisible();
  expect(screen.getByLabelText("Interpret")).toHaveFocus();
  await user.type(screen.getByLabelText("Interpret"), "Schülerband");
  await user.type(screen.getByLabelText("Titelliste"), "A1 Intro 1:02{Enter}Zugabe");
  await user.click(screen.getByRole("button", { name: "Speichern und weiter" }));
  await waitFor(() => {
    expect(bodies(backend, "POST /api/releases/manual")).toHaveLength(1);
  });
  const form = bodies(backend, "POST /api/releases/manual")[0] as FormData;
  expect(JSON.parse(form.get("release") as string)).toMatchObject({
    artist: "Schülerband",
    title: "Demo",
    year: null,
    tracks: [{ position: "A1", title: "Intro", duration: "1:02" }, { title: "Zugabe" }],
  });
  expect(await screen.findByText(/noch in keiner Liste/)).toBeVisible();
});

test.each([
  ["A1 Intro 1:02", { position: "A1", title: "Intro", duration: "1:02" }],
  ["1. Intro", { position: "1", title: "Intro", duration: null }],
  ["B. Lange Seite 22:43", { position: "B", title: "Lange Seite", duration: "22:43" }],
  ["99 Luftballons", { position: null, title: "99 Luftballons", duration: null }],
  ["A Day in the Life", { position: null, title: "A Day in the Life", duration: null }],
  ["Zugabe", { position: null, title: "Zugabe", duration: null }],
  ["ABC", { position: null, title: "ABC", duration: null }],
])("reads the track «%s»", (line, track) => {
  expect(parseTracks(line)).toEqual([track]);
});

const album = (master_id: number, title: string): Album => ({
  master_id,
  artist: "Marta Quell",
  title,
  year: 2026,
  thumbnail_url: null,
  in_collection: false,
  pressings: [],
});

test("finds albums by genre and year without a name", async () => {
  const user = userEvent.setup();
  const backend = mockBackend({
    ...base,
    "GET /api/search/text": ({ path }) => ({
      // The second page repeats an album that has moved.
      json: path.includes("page=1")
        ? {
            albums: [album(1, "Eis"), { ...album(2, "Schnee"), in_collection: true }],
            next_page: 2,
          }
        : { albums: [album(2, "Schnee"), album(3, "Regen")], next_page: null },
    }),
  });
  renderApp("/hinzufuegen/suche");
  const button = await screen.findByRole("button", { name: "Suchen" });
  expect(button).toBeDisabled();
  await user.selectOptions(screen.getByLabelText("Genre"), "Folk / World / Country");
  await user.selectOptions(screen.getByLabelText("Jahr"), "2026");
  await user.click(button);

  expect(await screen.findByRole("heading", { name: "Die ersten 2 Alben" })).toBeVisible();
  const request = new URLSearchParams(backend.at(-1)?.path.split("?")[1]);
  expect(Object.fromEntries(request)).toEqual({
    genre: "Folk, World, & Country",
    year: "2026",
    page: "1",
  });
  expect(screen.getByRole("link", { name: /Schnee/ })).toHaveTextContent("In deiner Sammlung");
  expect(screen.getByRole("link", { name: /Eis/ })).not.toHaveTextContent("In deiner Sammlung");

  await user.click(screen.getByRole("button", { name: "Mehr Alben laden" }));
  expect(await screen.findByRole("heading", { name: "3 Alben" })).toBeVisible();
  expect(screen.getAllByRole("link", { name: /Schnee/ })).toHaveLength(1);
  expect(screen.queryByRole("button", { name: "Mehr Alben laden" })).not.toBeInTheDocument();
});

test("keeps the first albums when loading more fails", async () => {
  const user = userEvent.setup();
  mockBackend({
    ...base,
    "GET /api/search/text": ({ path }) =>
      path.includes("page=1")
        ? { json: { albums: [album(1, "Eis")], next_page: 2 } }
        : { status: 502, json: { error: "source_unavailable" } },
  });
  renderApp("/hinzufuegen/suche?genre=Jazz");
  await user.click(await screen.findByRole("button", { name: "Mehr Alben laden" }));
  expect(await screen.findByRole("alert")).toBeVisible();
  expect(screen.getByRole("link", { name: /Eis/ })).toBeVisible();
  expect(screen.getByRole("button", { name: "Mehr Alben laden" })).toBeEnabled();
});

test("suggests another genre when there is no album", async () => {
  mockBackend({
    ...base,
    "GET /api/search/text": { json: { albums: [], next_page: null } },
  });
  renderApp("/hinzufuegen/suche?genre=Jazz&jahr=1950");
  expect(await screen.findByText(/Wähle ein anderes Genre oder Jahr/)).toBeVisible();
  expect(screen.queryByRole("link", { name: "Manuell erfassen" })).not.toBeInTheDocument();
});
