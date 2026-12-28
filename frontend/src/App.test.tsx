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
