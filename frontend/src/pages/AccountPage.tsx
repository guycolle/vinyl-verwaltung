import { errorMessage } from "../api/messages";
import { useLogout, useMe } from "../api/session";
import { revision, version } from "../lib/version";
import { Notice } from "../ui/Notice";
import { PageHeader } from "../ui/PageHeader";

export function AccountPage() {
  const { data: me } = useMe();
  const logout = useLogout();
  if (!me) {
    return null;
  }
  return (
    <div className="stack narrow">
      <PageHeader title="Konto" parent="/" />
      <div>
        <p className="strong">{me.display_name}</p>
        <p className="soft">{me.email}</p>
      </div>
      {logout.isError && <Notice tone="error">{errorMessage(logout.error)}</Notice>}
      <button
        type="button"
        className="button"
        disabled={logout.isPending}
        onClick={() => {
          logout.mutate();
        }}
      >
        Abmelden
      </button>
      <section className="stack small soft" aria-labelledby="sources-title">
        <h2 id="sources-title">Quellen</h2>
        <p>
          Diese App verwendet die Schnittstelle von Discogs, gehört aber nicht zu Discogs und wird von Discogs weder
          unterstützt noch empfohlen. «Discogs» ist eine Marke der Zink Media, LLC.
        </p>
        <p>
          Weitere Daten stammen von MusicBrainz und dem Cover Art Archive, Beschreibungen von Wikipedia und Last.fm.
          Mit KI geschriebene Texte sind gekennzeichnet.
        </p>
        {/* The terms of Discogs ask for this sentence, so the original stays next to our translation. */}
        <details>
          <summary>Hinweis zu Discogs im Original</summary>
          <p lang="en">
            This application uses Discogs’ API but is not affiliated with, sponsored or endorsed by Discogs. ‘Discogs’
            is a trademark of Zink Media, LLC.
          </p>
        </details>
      </section>
      <p className="small soft">
        Version {version}
        {revision && ` (${revision})`}
      </p>
    </div>
  );
}
