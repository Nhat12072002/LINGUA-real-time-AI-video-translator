import { expect, it } from "vitest";
import type { GlossaryEntry } from "@/types";
import { findEntries, sortEntries } from "./order";

const entry = (sourceTerm: string, change: Partial<GlossaryEntry> = {}): GlossaryEntry => ({
  id: sourceTerm,
  sourceTerm,
  targetTerm: "",
  sourceLanguage: null,
  targetLanguage: null,
  kind: "term",
  caseSensitive: false,
  note: null,
  enabled: true,
  createdAt: 0,
  updatedAt: 0,
  ...change,
});
const nameOf = (code: string) => ({ fr: "French", vi: "Vietnamese" })[code] ?? code;
const terms = (entries: GlossaryEntry[]) => entries.map(({ sourceTerm }) => sourceTerm);

const ENTRIES = [
  entry("harbour", { targetTerm: "bến cảng", targetLanguage: "vi", note: "Not the airport", createdAt: 2 }),
  entry("Élise", { sourceLanguage: "fr", kind: "character_name", createdAt: 1 }),
  entry("LINGUA", { kind: "keep_original", createdAt: 2 }),
];

it("finds an entry by its word, translation, note or language, without accents", () => {
  const find = (query: string) => terms(findEntries(ENTRIES, query, null, nameOf));
  expect(find("elise")).toEqual(["Élise"]);
  expect(find("ben cang")).toEqual(["harbour"]);
  expect(find("vietnam airport")).toEqual(["harbour"]);
  expect(find("french airport")).toEqual([]);
  expect(find("  ")).toHaveLength(3);
  expect(terms(findEntries(ENTRIES, "", "keep_original", nameOf))).toEqual(["LINGUA"]);
});

it("sorts letters with accents where a reader looks for them, and equal entries by the alphabet", () => {
  expect(terms(sortEntries(ENTRIES, { key: "term", descending: false }, nameOf))).toEqual(["Élise", "harbour", "LINGUA"]);
  expect(terms(sortEntries(ENTRIES, { key: "added", descending: true }, nameOf))).toEqual(["harbour", "LINGUA", "Élise"]);
  expect(terms(sortEntries(ENTRIES, { key: "languages", descending: false }, nameOf))).toEqual(["LINGUA", "harbour", "Élise"]);
});
