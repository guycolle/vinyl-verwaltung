import type { TextSearch } from "../../api/catalog";

/** The search is part of the address, so «back» shows the same results again. */
export function searchFrom(params: URLSearchParams): TextSearch {
  return {
    artist: params.get("interpret") ?? "",
    title: params.get("titel") ?? "",
    catalogNumber: params.get("katalognummer") ?? "",
    genre: params.get("genre") ?? "",
    year: params.get("jahr") ?? "",
  };
}

export function searchParams(search: Partial<TextSearch>): URLSearchParams {
  const { artist = "", title = "", catalogNumber = "", genre = "", year = "" } = search;
  const all = {
    interpret: artist,
    titel: title,
    katalognummer: catalogNumber,
    genre,
    jahr: year,
  };
  return new URLSearchParams(Object.entries(all).filter(([, value]) => value !== ""));
}
