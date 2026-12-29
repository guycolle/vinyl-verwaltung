import { ApiError } from "./client";

const messages: Record<string, string> = {
  offline: "Keine Verbindung zum Server. Prüfe dein Netzwerk und versuche es noch einmal.",
  unauthorized: "Deine Anmeldung ist abgelaufen. Melde dich noch einmal an.",
  csrf_rejected: "Die Seite ist veraltet. Lade sie neu und versuche es noch einmal.",
  not_found: "Diesen Eintrag gibt es nicht mehr.",
  too_large: "Das Bild ist zu gross. Erlaubt sind 10 MB.",
  unsupported_image: "Dieses Bild lässt sich nicht lesen. Verwende JPEG, PNG, WebP oder HEIC.",
  source_busy: "Die Musikdatenbank ist überlastet. Versuche es in einer Minute noch einmal.",
  source_unavailable: "Die Musikdatenbank antwortet nicht. Versuche es später noch einmal.",
  ai_limit_reached:
    "Dein Tageslimit für die KI ist erreicht. Morgen geht es weiter. Barcode und Titelsuche funktionieren auch ohne KI.",
  ai_unavailable: "Die KI ist nicht erreichbar. Versuche es später noch einmal.",
  ai_unusable:
    "Die KI hat keine brauchbare Antwort gegeben. Versuche es noch einmal, bei einem Foto mit einer anderen Aufnahme.",
  too_many_requests: "Das waren viele Anfragen in kurzer Zeit. Warte eine Minute und versuche es noch einmal.",
};

const fields: Record<string, string> = {
  artist: "Interpret",
  barcode: "Barcode",
  catalog_number: "Katalognummer",
  country: "Land",
  currency: "Währung",
  description: "Beschreibung",
  format: "Format",
  genre: "Genre",
  genres: "Genre",
  label: "Label",
  notes: "Notiz",
  price_cents: "Preis",
  purchase_date: "Kaufdatum",
  shop: "Shop",
  title: "Titel",
  tracks: "Titelliste",
  year: "Jahr",
};

const fallback = "Auf dem Server ist ein Fehler aufgetreten. Versuche es noch einmal.";

export function errorMessage(error: unknown): string {
  if (!(error instanceof ApiError)) {
    return fallback;
  }
  if (error.code === "invalid") {
    const field = fields[error.field ?? ""];
    return field ? `Prüfe die Angabe bei «${field}».` : "Prüfe deine Angaben.";
  }
  return messages[error.code] ?? fallback;
}
