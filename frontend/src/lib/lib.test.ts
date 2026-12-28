import { count, formatDate, formatNumber, formatPrice, parsePrice, priceToInput, today } from "./format";
import { countryName, genreName, parseGenres } from "./labels";
import { joinParts, matches } from "./text";

test("formats numbers, prices and dates the Swiss way", () => {
  expect(formatNumber(1200)).toBe("1'200");
  expect(formatPrice(123450, "CHF")).toBe("CHF 1'234.50");
  expect(formatPrice(2990, "EUR")).toBe("EUR 29.90");
  expect(formatDate("2026-11-03")).toBe("3.11.2026");
  expect(count(1, "Platte", "Platten")).toBe("1 Platte");
  expect(count(1200, "Platte", "Platten")).toBe("1'200 Platten");
});

test("knows today in the time zone of the device", () => {
  expect(today(new Date(2026, 0, 5, 0, 30))).toBe("2026-01-05");
});

test.each([
  ["38.50", 3850],
  ["38,5", 3850],
  ["40", 4000],
  [" 1'200.- ", 120000],
  ["1’200.–", 120000],
  ["CHF 40", 4000],
  ["Fr. 40.05", 4005],
  ["0", 0],
  ["", null],
  ["vierzig", undefined],
  ["-5", undefined],
  ["1.234", undefined],
  ["12.345", undefined],
])("reads the price «%s»", (input, cents) => {
  expect(parsePrice(input, "CHF")).toBe(cents);
});

test("does not turn one currency into another", () => {
  expect(parsePrice("EUR 25", "CHF")).toBeUndefined();
  expect(parsePrice("eur 25", "EUR")).toBe(2500);
  expect(parsePrice("Fr. 25", "EUR")).toBeUndefined();
  expect(parsePrice("CD 25", "CHF")).toBeUndefined();
});

test("puts a stored price back into the input", () => {
  expect(parsePrice(priceToInput(1999), "CHF")).toBe(1999);
  expect(priceToInput(null)).toBe("");
});

test.each([
  ["Germany", "Deutschland"],
  ["DE", "Deutschland"],
  ["UK & Europe", "Grossbritannien, Europa"],
  ["Germany, Austria, & Switzerland", "Deutschland, Österreich, Schweiz"],
  ["USA & Canada", "USA, Kanada"],
  ["XE", "Europa"],
  ["Atlantis", "Atlantis"],
])("translates the country «%s»", (country, name) => {
  expect(countryName(country)).toBe(name);
});

test("translates genres", () => {
  expect(genreName("Classical")).toBe("Klassik");
  expect(genreName("Rock")).toBe("Rock");
});

test("recognises typed genres", () => {
  expect(parseGenres("klassik, rock ,, Rock, Folk / World / Country")).toEqual([
    "Classical",
    "Rock",
    "Folk, World, & Country",
  ]);
  expect(parseGenres("krautrock")).toEqual(["Krautrock"]);
  expect(parseGenres(" ")).toEqual([]);
});

test("searches without accents and in any order", () => {
  expect(matches("debut bjork", ["Björk", "Debut", 1993])).toBe(true);
  expect(matches("1993", ["Björk", null, 1993])).toBe(true);
  expect(matches("post", ["Björk", "Debut"])).toBe(false);
  expect(matches("", ["Björk"])).toBe(true);
});

test("joins only existing parts", () => {
  expect(joinParts([2015, null, "Europa", ""])).toBe("2015 · Europa");
});
