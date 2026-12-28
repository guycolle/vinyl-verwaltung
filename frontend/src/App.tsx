import { Route, Routes } from "react-router";

import { errorMessage } from "./api/messages";
import { useMe } from "./api/session";
import { AccountPage } from "./pages/AccountPage";
import { LoginPage } from "./pages/LoginPage";
import { NotFoundPage } from "./pages/NotFoundPage";
import { PlaceholderPage } from "./pages/PlaceholderPage";
import { AppShell } from "./ui/AppShell";
import { Notice } from "./ui/Notice";

export function App() {
  const me = useMe();

  if (me.isPending) {
    return <div className="loading" aria-busy="true" />;
  }
  if (me.isError) {
    return (
      <main className="login">
        <Notice tone="error">{errorMessage(me.error)}</Notice>
        <button type="button" className="button" onClick={() => void me.refetch()}>
          Noch einmal versuchen
        </button>
      </main>
    );
  }
  if (!me.data) {
    return <LoginPage />;
  }
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<PlaceholderPage title="Bibliothek" />} />
        <Route path="hinzufuegen" element={<PlaceholderPage title="Platte hinzufügen" />} />
        <Route path="wunschliste" element={<PlaceholderPage title="Wunschliste" />} />
        <Route path="statistik" element={<PlaceholderPage title="Statistik" />} />
        <Route path="konto" element={<AccountPage />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
