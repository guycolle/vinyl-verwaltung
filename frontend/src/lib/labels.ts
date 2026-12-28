/** German names for values that come from Discogs and MusicBrainz in English. */

const genres: Record<string, string> = {
  "Brass & Military": "Blas- und Militärmusik",
  "Children's": "Kinder",
  Classical: "Klassik",
  Electronic: "Elektronisch",
  "Folk, World, & Country": "Folk, World, Country",
  "Funk / Soul": "Funk, Soul",
  "Hip Hop": "Hip-Hop",
  "Non-Music": "Hörspiel, Wort, Geräusch",
  "Stage & Screen": "Bühne und Film",
};

export function genreName(genre: string): string {
  return genres[genre] ?? genre;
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

export const conditions = [
  { grade: "M", name: "neu, ungespielt" },
  { grade: "NM", name: "fast neu" },
  { grade: "VG+", name: "sehr gut, leichte Spuren" },
  { grade: "VG", name: "gut, hörbare Spuren" },
  { grade: "G+", name: "deutliche Spuren" },
  { grade: "G", name: "stark gebraucht" },
  { grade: "F", name: "schlecht" },
  { grade: "P", name: "defekt" },
] as const;
