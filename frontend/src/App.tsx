import { Navigate, Route, Routes } from "react-router";

import { errorMessage } from "./api/messages";
import { useMe } from "./api/session";
import { AccountPage } from "./pages/AccountPage";
import { AddPage } from "./pages/add/AddPage";
import { AlbumPage } from "./pages/add/AlbumPage";
import { BarcodePage } from "./pages/add/BarcodePage";
import { ImportPage } from "./pages/add/ImportPage";
import { ManualPage } from "./pages/add/ManualPage";
import { PhotoPage } from "./pages/add/PhotoPage";
import { SearchPage } from "./pages/add/SearchPage";
import { CollectionItemPage } from "./pages/CollectionItemPage";
import { LibraryPage } from "./pages/LibraryPage";
import { LoginPage } from "./pages/LoginPage";
import { NotFoundPage } from "./pages/NotFoundPage";
import { ReleasePage } from "./pages/ReleasePage";
import { StatisticsPage } from "./pages/StatisticsPage";
import { WishlistPage } from "./pages/WishlistPage";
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
        <Route index element={<LibraryPage />} />
        <Route path="sammlung/:id" element={<CollectionItemPage />} />
        <Route path="pressung/:id" element={<ReleasePage />} />
        <Route path="hinzufuegen">
          <Route index element={<AddPage />} />
          <Route path="barcode" element={<BarcodePage />} />
          <Route path="foto" element={<PhotoPage />} />
          <Route path="suche" element={<SearchPage />} />
          <Route path="album/:masterId" element={<AlbumPage />} />
          <Route path="manuell" element={<ManualPage />} />
          <Route path="discogs/:id" element={<ImportPage source="discogs" />} />
          <Route path="musicbrainz/:id" element={<ImportPage source="musicbrainz" />} />
        </Route>
        <Route path="wunschliste" element={<WishlistPage />} />
        <Route path="statistik" element={<StatisticsPage />} />
        <Route path="konto" element={<AccountPage />} />
        {/* A late error of a login that has worked in the meantime. */}
        <Route path="anmelden" element={<Navigate to="/" replace />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
