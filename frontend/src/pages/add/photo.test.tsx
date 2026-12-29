import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { anna, bodies, mockBackend } from "../../test/backend";
import { renderApp } from "../../test/render";

const recognition = {
  artist: "Nirvana",
  title: "Nevermind",
  label: "DGC",
  catalog_number: "GEF 24425",
  visible_text: "NIRVANA NEVERMIND",
  confidence: 0.94,
  remaining: 49,
};
const photo = new File(["jpeg"], "cover.jpg", { type: "image/jpeg" });

async function choosePhoto() {
  const user = userEvent.setup();
  renderApp("/hinzufuegen/foto");
  await user.upload(await screen.findByLabelText("Bild wählen"), photo);
}

test("searches for what was read on the photo", async () => {
  const album = {
    master_id: 13814,
    artist: "Nirvana",
    title: "Nevermind",
    year: 1991,
    thumbnail_url: null,
    in_collection: false,
    pressings: [],
  };
  const backend = mockBackend({
    "GET /api/me": { json: anna },
    "POST /api/recognize": { json: recognition },
    "GET /api/search/text": { json: { albums: [album], next_page: null } },
  });
  await choosePhoto();

  expect(await screen.findByText(/Vom Foto gelesen/)).not.toHaveTextContent("KI-Aufrufe");
  expect(screen.getByLabelText("Interpret")).toHaveValue("Nirvana");
  expect(screen.getByLabelText("Katalognummer")).toHaveValue("GEF 24425");
  const link = await screen.findByRole("link", { name: /Nevermind/ });
  // The catalog number puts the matching pressing first.
  expect(link).toHaveAttribute(
    "href",
    "/hinzufuegen/album/13814?interpret=Nirvana&titel=Nevermind&katalognummer=GEF+24425",
  );
  const form = bodies(backend, "POST /api/recognize")[0] as FormData;
  expect(form.get("photo")).toBeInstanceOf(File);
});

test("points out uncertain results and few remaining calls", async () => {
  mockBackend({
    "GET /api/me": { json: anna },
    "POST /api/recognize": { json: { ...recognition, confidence: 0.3, remaining: 2 } },
    "GET /api/search/text": { json: { albums: [], next_page: null } },
  });
  await choosePhoto();
  const notice = await screen.findByText(/schwer zu lesen/);
  expect(notice).toHaveTextContent("Heute sind noch 2 KI-Aufrufe möglich.");
});

test("explains when nothing was recognised", async () => {
  mockBackend({
    "GET /api/me": { json: anna },
    "POST /api/recognize": { json: { ...recognition, artist: null, title: null, catalog_number: null } },
  });
  await choosePhoto();
  expect(await screen.findByRole("alert")).toHaveTextContent("kein Album zu erkennen");
  expect(screen.getByRole("link", { name: "suche nach dem Titel" })).toBeVisible();
});

test("explains the daily limit", async () => {
  mockBackend({
    "GET /api/me": { json: anna },
    "POST /api/recognize": { status: 429, json: { code: "ai_limit_reached" } },
  });
  await choosePhoto();
  expect(await screen.findByRole("alert")).toHaveTextContent("Dein Tageslimit für die KI ist erreicht.");
});
