/** Lower case without accents, for searching. */
export function fold(text: string): string {
  return text
    .normalize("NFKD")
    .replace(/\p{Mark}/gu, "")
    .toLowerCase();
}

/** Whether every word of the search appears somewhere in the texts. */
export function matches(search: string, texts: (string | number | null)[]): boolean {
  const content = fold(texts.filter((text) => text !== null).join(" "));
  return fold(search)
    .split(/\s+/)
    .every((word) => content.includes(word));
}

/** Leaves out missing parts: `2015 · Europa`. */
export function joinParts(parts: (string | number | null | undefined)[]): string {
  return parts.filter((part) => part !== null && part !== undefined && part !== "").join(" · ");
}
