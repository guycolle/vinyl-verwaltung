import { Route, Routes } from "react-router";

import { NotFoundPage } from "./pages/NotFoundPage";
import { PlaceholderPage } from "./pages/PlaceholderPage";
import { AppShell } from "./ui/AppShell";

export function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<PlaceholderPage title="Bibliothek" />} />
        <Route path="hinzufuegen" element={<PlaceholderPage title="Platte hinzufügen" />} />
        <Route path="wunschliste" element={<PlaceholderPage title="Wunschliste" />} />
        <Route path="statistik" element={<PlaceholderPage title="Statistik" />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
