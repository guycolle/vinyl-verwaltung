import { ApiError } from "./client";

const messages: Record<string, string> = {
  offline: "Keine Verbindung zum Server. Prüfe dein Netzwerk und versuche es noch einmal.",
  unauthorized: "Deine Anmeldung ist abgelaufen. Melde dich noch einmal an.",
  csrf_rejected: "Die Seite ist veraltet. Lade sie neu und versuche es noch einmal.",
  not_found: "Diesen Eintrag gibt es nicht mehr.",
  too_many_requests: "Das waren viele Anfragen in kurzer Zeit. Warte eine Minute und versuche es noch einmal.",
};

const fallback = "Auf dem Server ist ein Fehler aufgetreten. Versuche es noch einmal.";

export function errorMessage(error: unknown): string {
  return error instanceof ApiError ? (messages[error.code] ?? fallback) : fallback;
}
