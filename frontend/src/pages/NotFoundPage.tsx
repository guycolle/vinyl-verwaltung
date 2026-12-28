import { Link } from "react-router";

export function NotFoundPage() {
  return (
    <div className="empty">
      <h1>Seite nicht gefunden</h1>
      <p>Diese Adresse gibt es nicht. Vielleicht wurde der Eintrag gelöscht.</p>
      <Link to="/">Zur Bibliothek</Link>
    </div>
  );
}
