const locale = "de-CH";

/** Swiss keyboards type the straight apostrophe, so we show the same one: 1'200. */
function straightApostrophe(text: string): string {
  return text.replaceAll("’", "'");
}

const numbers = new Intl.NumberFormat(locale);

export function formatNumber(value: number): string {
  return straightApostrophe(numbers.format(value));
}

/** `CHF 1'200.50` */
export function formatPrice(cents: number, currency: string): string {
  const amount = new Intl.NumberFormat(locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  return `${currency} ${straightApostrophe(amount.format(cents / 100))}`;
}

/** Text for the input field, without the currency. */
export function priceToInput(cents: number | null): string {
  return cents === null ? "" : (cents / 100).toFixed(2);
}

/**
 * Cents from an amount as people write it: `38.50`, `38,5`, `1'200.-`, `CHF 40`.
 * Empty input gives `null`, everything else `undefined`. That includes an amount with a currency
 * other than the selected one.
 */
export function parsePrice(input: string, currency: string): number | null | undefined {
  const text = input.trim();
  if (text === "") {
    return null;
  }
  const [prefix = ""] = /^\p{L}*\.?/u.exec(text) ?? [];
  const names = currency === "CHF" ? ["CHF", "FR", "FR.", "SFR", "SFR."] : [currency];
  if (prefix !== "" && !names.includes(prefix.toUpperCase())) {
    return undefined;
  }
  const plain = text
    .slice(prefix.length)
    .replace(/[.,][-–—]+$/, "")
    .replace(/['’\s]/g, "");
  const match = /^(\d{1,6})(?:[.,](\d{1,2}))?$/.exec(plain);
  if (!match) {
    return undefined;
  }
  return Number(match[1]) * 100 + Number((match[2] ?? "").padEnd(2, "0"));
}

/** `28.11.2026` from `2026-11-28` */
export function formatDate(date: string): string {
  const [year, month, day] = date.split("-");
  return `${Number(day)}.${Number(month)}.${year}`;
}

/** Today in the time zone of the device as `YYYY-MM-DD`. */
export function today(now = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** `2 Pressungen`, `1 Pressung` */
export function count(value: number, singular: string, plural: string): string {
  return `${formatNumber(value)} ${value === 1 ? singular : plural}`;
}
