import { Check } from "lucide-react";
import { Link, useLocation, useSearchParams } from "react-router";

import type { Pressing } from "../../api/generated/Pressing";
import { count } from "../../lib/format";
import { countryName } from "../../lib/labels";
import { joinParts, matches } from "../../lib/text";
import { Cover } from "../../ui/Cover";
import { Field } from "../../ui/Field";

type Props = {
  pressings: Pressing[];
  /** The album is already shown above the list. */
  hideTitle?: boolean;
};

/** With fewer pressings, scrolling is quicker than filtering. */
const filterFrom = 6;

/** The filter is part of the address, so it is still there after a look at a pressing. */
function useFilter() {
  const [params, setParams] = useSearchParams();
  const { state } = useLocation() as { state: unknown };
  const set = (name: "filter" | "land", value: string) => {
    const next = new URLSearchParams(params);
    if (value === "") {
      next.delete(name);
    } else {
      next.set(name, value);
    }
    setParams(next, { replace: true, state });
  };
  return { text: params.get("filter") ?? "", country: params.get("land") ?? "", set };
}

export function PressingList({ pressings, hideTitle = false }: Props) {
  const { text, country, set } = useFilter();
  const countries = [...new Set(pressings.map((p) => (p.country ? countryName(p.country) : "")))]
    .filter((name) => name !== "")
    .sort((a, b) => a.localeCompare(b, "de"));
  const visible = pressings.filter((pressing) => {
    const land = pressing.country ? countryName(pressing.country) : "";
    return (
      (country === "" || land === country) &&
      matches(text, [pressing.year, land, pressing.label, pressing.catalog_number, pressing.format, pressing.title])
    );
  });

  return (
    <div className="stack full">
      {pressings.length >= filterFrom && (
        <div className="filters">
          <Field label="Filtern" className="grow">
            {(control) => (
              <input
                {...control}
                type="search"
                placeholder="Jahr, Label, Katalognummer"
                value={text}
                onChange={(event) => {
                  set("filter", event.target.value);
                }}
              />
            )}
          </Field>
          <Field label="Land">
            {(control) => (
              <select
                {...control}
                value={country}
                onChange={(event) => {
                  set("land", event.target.value);
                }}
              >
                <option value="">Alle Länder</option>
                {countries.map((name) => (
                  <option key={name}>{name}</option>
                ))}
              </select>
            )}
          </Field>
          <p className="soft" role="status">
            {count(visible.length, "Pressung", "Pressungen")}
          </p>
        </div>
      )}
      <ul className="pressings">
        {visible.map((pressing) => (
          <li key={`${pressing.source}-${pressing.id}`}>
            <PressingLink pressing={pressing} hideTitle={hideTitle} />
          </li>
        ))}
      </ul>
    </div>
  );
}

function PressingLink({ pressing, hideTitle }: { pressing: Pressing; hideTitle: boolean }) {
  return (
    <Link className="pressing" to={`/hinzufuegen/${pressing.source}/${pressing.id}`}>
      <Cover url={pressing.thumbnail_url} title={pressing.title} />
      <span className="pressing-text">
        {!hideTitle && (
          <span className="strong">
            {pressing.artist && `${pressing.artist}: `}
            {pressing.title}
          </span>
        )}
        <span className={hideTitle ? "strong" : ""}>
          {joinParts([pressing.year ?? "Jahr unbekannt", pressing.country && countryName(pressing.country)])}
        </span>
        <span>{joinParts([pressing.label, pressing.catalog_number])}</span>
        <span className="soft small">{pressing.format}</span>
        {(pressing.matches_catalog_number || pressing.in_collection || !pressing.is_vinyl) && (
          <span className="badges">
            {!pressing.is_vinyl && <span className="warning">Keine Schallplatte</span>}
            {pressing.matches_catalog_number && <span className="sticker">Katalognummer passt</span>}
            {pressing.in_collection && (
              <span className="owned">
                <Check aria-hidden size={14} /> In deiner Sammlung
              </span>
            )}
          </span>
        )}
      </span>
    </Link>
  );
}
