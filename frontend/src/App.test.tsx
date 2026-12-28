import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";

import { App } from "./App";

function renderAt(path: string) {
  render(
    <MemoryRouter initialEntries={[path]}>
      <App />
    </MemoryRouter>,
  );
}

test("navigates between the main sections", async () => {
  renderAt("/");
  expect(screen.getByRole("heading", { name: "Bibliothek" })).toBeInTheDocument();

  await userEvent.click(screen.getByRole("link", { name: "Wunschliste" }));

  expect(screen.getByRole("heading", { name: "Wunschliste" })).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Wunschliste" })).toHaveAttribute("aria-current", "page");
});

test("explains unknown addresses", () => {
  renderAt("/gibt-es-nicht");
  expect(screen.getByRole("heading", { name: "Seite nicht gefunden" })).toBeInTheDocument();
});
