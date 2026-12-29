import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { anna, mockBackend } from "./test/backend";
import { renderApp } from "./test/render";

test("navigates between the main sections", async () => {
  mockBackend({ "GET /api/me": { json: anna } });
  renderApp("/statistik");
  expect(await screen.findByRole("heading", { name: "Statistik" })).toBeInTheDocument();

  await userEvent.click(screen.getByRole("link", { name: "Wunschliste" }));

  expect(screen.getByRole("heading", { name: "Wunschliste" })).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Wunschliste" })).toHaveAttribute("aria-current", "page");
});

test("starts a new page at the top and returns to the old position", async () => {
  mockBackend({ "GET /api/me": { json: anna } });
  const scrollTo = vi.spyOn(window, "scrollTo");
  renderApp("/hinzufuegen");
  const link = await screen.findByRole("link", { name: /Nach Titel oder Genre suchen/ });
  vi.stubGlobal("scrollY", 300);
  window.dispatchEvent(new Event("scroll"));
  await userEvent.click(link);
  expect(screen.getByRole("main")).toHaveFocus();
  expect(scrollTo).toHaveBeenCalledExactlyOnceWith(0, 0);

  await userEvent.click(screen.getByRole("button", { name: "Zurück" }));
  expect(await screen.findByRole("heading", { name: "Platte hinzufügen" })).toBeVisible();
  expect(scrollTo).toHaveBeenLastCalledWith(0, 300);
});

test("shows the version", async () => {
  mockBackend({ "GET /api/me": { json: anna } });
  renderApp("/konto");
  const versions = await screen.findAllByText(/^Version \d+\.\d+\.\d+/);
  expect(versions).toHaveLength(2);
});

test("names the sources in German, with the original notice of Discogs on request", async () => {
  mockBackend({ "GET /api/me": { json: anna } });
  renderApp("/konto");
  expect(await screen.findByText(/gehört aber nicht zu Discogs/)).toBeVisible();
  const original = screen.getByText(/^This application uses Discogs’ API/);
  expect(original).not.toBeVisible();
  await userEvent.click(screen.getByText("Hinweis zu Discogs im Original"));
  expect(original).toBeVisible();
});

test("leaves the login address when somebody is signed in", async () => {
  mockBackend({ "GET /api/me": { json: anna }, "GET /api/collection": { json: [] } });
  renderApp("/anmelden?fehler=expired");
  expect(await screen.findByRole("heading", { name: "Bibliothek" })).toBeVisible();
});

test("explains unknown addresses", async () => {
  mockBackend({ "GET /api/me": { json: anna } });
  renderApp("/gibt-es-nicht");
  expect(await screen.findByRole("heading", { name: "Seite nicht gefunden" })).toBeInTheDocument();
});

test("asks for a login and returns to the requested page afterwards", async () => {
  mockBackend({ "GET /api/me": { status: 401, json: { code: "unauthorized" } } });
  renderApp("/sammlung/5?von=liste");
  expect(await screen.findByRole("link", { name: "Mit Microsoft anmelden" })).toHaveAttribute(
    "href",
    "/auth/login?return_to=%2Fsammlung%2F5%3Fvon%3Dliste",
  );
});

test("explains why a login was rejected", async () => {
  mockBackend({ "GET /api/me": { status: 401, json: { code: "unauthorized" } } });
  renderApp("/anmelden?fehler=not_allowed");
  expect(await screen.findByRole("alert")).toHaveTextContent("Dieses Konto hat keinen Zugriff");
  expect(screen.getByRole("link", { name: "Mit Microsoft anmelden" })).toHaveAttribute(
    "href",
    "/auth/login?return_to=%2F",
  );
});

test("sends the CSRF token at logout and shows the login page", async () => {
  const calls = mockBackend({
    "GET /api/me": { json: anna },
    "POST /auth/logout": { status: 204 },
  });
  renderApp("/konto");
  await userEvent.click(await screen.findByRole("button", { name: "Abmelden" }));

  expect(await screen.findByRole("link", { name: "Mit Microsoft anmelden" })).toBeInTheDocument();
  expect(calls.at(-1)?.headers.get("X-CSRF-Token")).toBe("token-a");
});
