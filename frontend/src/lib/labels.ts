/** German names for values that come from Discogs and MusicBrainz in English. */

/** All genres of Discogs. The German names have no comma, because it separates the genres of a record. */
const genres: Record<string, string> = {
  Blues: "Blues",
  "Brass & Military": "Blas- und Militärmusik",
  "Children's": "Kinder",
  Classical: "Klassik",
  Electronic: "Elektronisch",
  "Folk, World, & Country": "Folk / World / Country",
  "Funk / Soul": "Funk / Soul",
  "Hip Hop": "Hip-Hop",
  Jazz: "Jazz",
  Latin: "Latin",
  "Non-Music": "Hörspiel und Gesprochenes",
  Pop: "Pop",
  Reggae: "Reggae",
  Rock: "Rock",
  "Stage & Screen": "Bühne und Film",
};

/** Discogs names and German names, in the order of the German ones. */
export const genreOptions = Object.entries(genres)
  .map(([value, name]) => ({ value, name }))
  .sort((a, b) => a.name.localeCompare(b.name, "de-CH"));

export function genreName(genre: string): string {
  return genres[genre] ?? genre;
}

/**
 * Genres that somebody has typed, with commas in between. Known ones get the name of Discogs, so
 * «klassik» and «Classical» are the same genre in the library.
 */
export function parseGenres(input: string): string[] {
  const names = input
    .split(",")
    .map((name) => name.trim())
    .filter((name) => name !== "")
    .map((name) => {
      const wanted = name.toLowerCase();
      const known = Object.entries(genres).find((pair) => pair.some((other) => other.toLowerCase() === wanted));
      return known?.[0] ?? name.charAt(0).toUpperCase() + name.slice(1);
    });
  return [...new Set(names)];
}

const specialCountries: Record<string, string> = {
  UK: "Grossbritannien",
  USA: "USA",
  US: "USA",
  Europe: "Europa",
  XE: "Europa",
  Worldwide: "Weltweit",
  XW: "Weltweit",
  Unknown: "Land unbekannt",
  Scandinavia: "Skandinavien",
  Benelux: "Benelux",
  Australasia: "Australasien",
  "German Democratic Republic (GDR)": "DDR",
  USSR: "Sowjetunion",
  Czechoslovakia: "Tschechoslowakei",
  XC: "Tschechoslowakei",
  Yugoslavia: "Jugoslawien",
  YU: "Jugoslawien",
  "Czech Republic": "Tschechien",
  Turkey: "Türkei",
  "Hong Kong": "Hongkong",
  Macedonia: "Nordmazedonien",
};

const german = new Intl.DisplayNames("de-CH", { type: "region", fallback: "none" });
const english = new Intl.DisplayNames("en", { type: "region", fallback: "none" });

let codes: Map<string, string> | undefined;

/** Two-letter codes by English name. */
function countryCodes(): Map<string, string> {
  if (!codes) {
    codes = new Map();
    const letters = Array.from("ABCDEFGHIJKLMNOPQRSTUVWXYZ");
    for (const code of letters.flatMap((a) => letters.map((b) => a + b))) {
      const name = english.of(code);
      if (name && !codes.has(name)) {
        codes.set(name, code);
      }
    }
  }
  return codes;
}

/** `Deutschland` from `Germany` or `DE`, `Grossbritannien, Europa` from `UK & Europe`. */
export function countryName(country: string): string {
  const special = specialCountries[country];
  if (special) {
    return special;
  }
  const code = /^[A-Z]{2}$/.test(country) ? country : countryCodes().get(country);
  const name = code && german.of(code);
  if (name) {
    return name;
  }
  const parts = country.split(/,? & |, /);
  return parts.length > 1 ? parts.map(countryName).join(", ") : country;
}

/** The Goldmine scale has the same grades for the record and its sleeve, but they mean different damage. */
export const conditions = [
  { grade: "M", record: "neu, ungespielt", sleeve: "neu" },
  { grade: "NM", record: "fast neu", sleeve: "fast neu" },
  { grade: "VG+", record: "sehr gut, leichte Spuren", sleeve: "sehr gut, leicht abgenutzt" },
  { grade: "VG", record: "gut, hörbare Spuren", sleeve: "gut, sichtbar abgenutzt" },
  { grade: "G+", record: "deutliche Spuren", sleeve: "abgenutzt, Nähte eingerissen" },
  { grade: "G", record: "stark gebraucht", sleeve: "stark abgenutzt" },
  { grade: "F", record: "schlecht", sleeve: "schlecht" },
  { grade: "P", record: "defekt", sleeve: "defekt" },
] as const;
