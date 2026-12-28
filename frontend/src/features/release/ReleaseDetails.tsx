import { ExternalLink } from "lucide-react";
import type { ReactNode } from "react";

import { useDescription } from "../../api/catalog";
import type { DescriptionView } from "../../api/generated/DescriptionView";
import type { ReleaseView } from "../../api/generated/ReleaseView";
import type { TrackView } from "../../api/generated/TrackView";
import { countryName, genreName } from "../../lib/labels";
import { Cover } from "../../ui/Cover";

type Props = {
  release: ReleaseView;
  /** Buttons and personal data next to the cover. */
  children?: ReactNode;
};

/** Cover, pressing, description and tracks. */
export function ReleaseDetails({ release, children }: Props) {
  return (
    <article className="release">
      <div className="sleeve">
        <span className="record" aria-hidden />
        <Cover url={release.cover_url} title={release.title} alt={`Cover von ${release.title}`} eager />
      </div>
      <div className="release-main">
        <hgroup>
          <p className="release-artist">{release.artist}</p>
          <h1>{release.title}</h1>
        </hgroup>
        <Facts release={release} />
        {children}
      </div>
      <Description release={release} />
      <Tracks tracks={release.tracks} />
      <Origin release={release} />
    </article>
  );
}

function Facts({ release }: { release: ReleaseView }) {
  const facts: [string, string | number | null][] = [
    ["Jahr", release.year],
    ["Land", release.country && countryName(release.country)],
    ["Label", release.label],
    ["Katalognummer", release.catalog_number],
    ["Format", release.format],
    ["Barcode", release.barcode],
    ["Genre", release.genres.map(genreName).join(", ")],
    ["Stil", release.styles.join(", ")],
  ];
  return (
    <dl className="facts">
      {facts
        .filter(([, value]) => value !== null && value !== "")
        .map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
    </dl>
  );
}

function Description({ release }: { release: ReleaseView }) {
  const search = useDescription(release);
  const description = release.description ?? search.data;
  if (search.isFetching) {
    return (
      <section className="release-description" aria-busy="true">
        <h2>Beschreibung</h2>
        <p className="soft">Wird gesucht …</p>
      </section>
    );
  }
  if (!description) {
    return null;
  }
  return (
    <section className="release-description">
      <h2>Beschreibung</h2>
      <div lang={description.language ?? undefined}>
        {description.text.split("\n\n").map((paragraph, index) => (
          <p key={index}>{paragraph}</p>
        ))}
      </div>
      <DescriptionSource description={description} />
    </section>
  );
}

function DescriptionSource({ description }: { description: DescriptionView }) {
  if (description.source === "ai") {
    return (
      <p className="description-source">
        <span className="ai-mark">KI</span> Von einer KI aus den Pressungsdaten geschrieben
      </p>
    );
  }
  const name = { lastfm: "Last.fm", wikipedia: "Wikipedia" }[description.source];
  if (!name) {
    return null;
  }
  return (
    <p className="description-source">
      Quelle: {description.url ? <OutsideLink href={description.url}>{name}</OutsideLink> : name}, Lizenz{" "}
      <OutsideLink href="https://creativecommons.org/licenses/by-sa/4.0/deed.de">CC BY-SA</OutsideLink>
    </p>
  );
}

/** `A` from `A1`, empty for plain numbers. */
function side(track: TrackView): string {
  return /^[A-Z]+/i.exec(track.position)?.[0].toUpperCase() ?? "";
}

function Tracks({ tracks }: { tracks: TrackView[] }) {
  if (tracks.length === 0) {
    return null;
  }
  const sides: { name: string; tracks: TrackView[] }[] = [];
  for (const track of tracks) {
    const name = side(track);
    const last = sides.at(-1);
    if (last?.name === name) {
      last.tracks.push(track);
    } else {
      sides.push({ name, tracks: [track] });
    }
  }
  return (
    <section className="release-tracks">
      <h2>Titelliste</h2>
      <div className="sides">
        {sides.map(({ name, tracks: onSide }, sideIndex) => (
          <div key={sideIndex}>
            {name && <h3>Seite {name}</h3>}
            <ol>
              {onSide.map((track, index) => (
                <li key={index}>
                  <span className="track-position">{track.position || index + 1}</span>
                  <span>{track.title}</span>
                  {track.duration && <span className="track-duration">{track.duration}</span>}
                </li>
              ))}
            </ol>
          </div>
        ))}
      </div>
    </section>
  );
}

function Origin({ release }: { release: ReleaseView }) {
  if (!release.source_url) {
    return <p className="release-origin">Von Hand erfasst</p>;
  }
  return (
    <p className="release-origin">
      Daten von{" "}
      <OutsideLink href={release.source_url}>
        {release.source === "discogs" ? "Discogs" : "MusicBrainz"}
      </OutsideLink>
    </p>
  );
}

function OutsideLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a href={href} target="_blank" rel="noreferrer" className="outside">
      {children}
      <ExternalLink aria-hidden size={14} />
      <span className="visually-hidden"> (öffnet ein neues Fenster)</span>
    </a>
  );
}
