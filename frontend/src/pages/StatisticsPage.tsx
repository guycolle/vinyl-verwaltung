import { Link } from "react-router";

import { useStatistics } from "../api/collection";
import type { GenreCount } from "../api/generated/GenreCount";
import type { Statistics } from "../api/generated/Statistics";
import { noGenre } from "../features/library/arrange";
import { count, formatNumber, formatPrice } from "../lib/format";
import { genreName } from "../lib/labels";
import { PageHeader } from "../ui/PageHeader";
import { Failure, Loading } from "../ui/Status";

export function StatisticsPage() {
  const statistics = useStatistics();
  return (
    <div className="stack full">
      <PageHeader title="Statistik" />
      {statistics.isPending && <Loading label="Statistik wird berechnet …" />}
      {statistics.isError && <Failure error={statistics.error} onRetry={() => void statistics.refetch()} />}
      {statistics.data &&
        (statistics.data.records === 0 ? (
          <p className="soft">Sobald du Platten aufgenommen hast, erscheinen hier die Zahlen dazu.</p>
        ) : (
          <Numbers statistics={statistics.data} />
        ))}
    </div>
  );
}

function Numbers({ statistics }: { statistics: Statistics }) {
  const { records, records_without_price, spent, genres } = statistics;
  return (
    <>
      <dl className="figures">
        <div>
          <dt>Platten</dt>
          <dd className="figure">{formatNumber(records)}</dd>
        </div>
        <div>
          <dt>Summe der Kaufpreise</dt>
          {spent.length === 0 && <dd>Noch keine Preise erfasst</dd>}
          {spent.map(({ currency, cents }) => (
            <dd key={currency} className="figure">
              {formatPrice(cents, currency)}
            </dd>
          ))}
          {spent.length > 0 && records_without_price > 0 && (
            <dd className="soft small">{count(records_without_price, "Platte hat", "Platten haben")} keinen Preis</dd>
          )}
        </div>
      </dl>
      <Genres genres={genres} records={records} />
    </>
  );
}

/** Ranked bars. Every bar has its value next to it, so the list is also the table. */
function Genres({ genres, records }: { genres: GenreCount[]; records: number }) {
  const largest = Math.max(...genres.map((genre) => genre.records));
  return (
    <section className="stack full" aria-labelledby="genres-title">
      <div>
        <h2 id="genres-title">Platten nach Genre</h2>
        <p className="soft small">Eine Platte kann zu mehreren Genres gehören.</p>
      </div>
      <ul className="bars">
        {genres.map(({ genre, records: inGenre }) => {
          const share = `${Math.round((inGenre / records) * 100)} % der Sammlung`;
          return (
            <li key={genre ?? ""}>
              <Link to={`/?${new URLSearchParams({ genre: genre ?? noGenre })}`}>
                <span className="bar-label">{genre ? genreName(genre) : "Ohne Genre"}</span>
                <span className="bar-track">
                  <span className="bar" style={{ inlineSize: `${(inGenre / largest) * 100}%` }} aria-hidden />
                  <span className="bar-value">
                    {formatNumber(inGenre)}
                    <span className="visually-hidden"> Platten, {share}</span>
                  </span>
                  <span className="bar-tip" aria-hidden>
                    {share}
                  </span>
                </span>
              </Link>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
