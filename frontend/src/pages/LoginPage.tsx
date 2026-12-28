import { useLocation, useSearchParams } from "react-router";

import { loginUrl } from "../api/session";
import { Notice } from "../ui/Notice";

const problems: Record<string, string> = {
  cancelled: "Du hast die Anmeldung abgebrochen.",
  expired: "Die Anmeldung hat zu lange gedauert oder wurde schon verwendet. Versuche es noch einmal.",
  failed: "Die Anmeldung bei Microsoft hat nicht funktioniert. Versuche es noch einmal.",
  not_allowed: "Dieses Konto hat keinen Zugriff. Die Person, die den Server betreibt, kann dich freischalten.",
};

export function LoginPage() {
  const location = useLocation();
  const [params] = useSearchParams();
  const problem = problems[params.get("fehler") ?? ""];
  const returnTo = location.pathname === "/anmelden" ? "/" : location.pathname + location.search;

  return (
    <main className="login">
      <img src="/icon.svg" alt="" width={96} height={96} />
      <h1>Vinyl-Verwaltung</h1>
      <p>Barcode scannen, Pressung finden, einsortieren.</p>
      {problem && <Notice tone="error">{problem}</Notice>}
      <a className="button button-primary" href={loginUrl(returnTo)}>
        Mit Microsoft anmelden
      </a>
    </main>
  );
}
