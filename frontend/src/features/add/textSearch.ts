import type { TextSearch } from "../../api/catalog";

/** The search is part of the address, so «back» shows the same results again. */
export function searchFrom(params: URLSearchParams): TextSearch {
  return {
    artist: params.get("interpret") ?? "",
    title: params.get("titel") ?? "",
    catalogNumber: params.get("katalognummer") ?? "",
  };
}

export function searchParams({ artist, title, catalogNumber }: TextSearch): URLSearchParams {
  const all = { interpret: artist, titel: title, katalognummer: catalogNumber };
  return new URLSearchParams(Object.entries(all).filter(([, value]) => value !== ""));
}
