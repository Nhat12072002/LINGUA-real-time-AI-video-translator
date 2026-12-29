/** Which entries the table shows, and in which order. */
import { kindLabel } from "@/components/glossary/glossary-dialog";
import { onLanguage } from "@/i18n";
import { englishName } from "@/i18n/names";
import { fold } from "@/lib/text";
import type { GlossaryEntry, GlossaryKind } from "@/types";

export type SortKey = "term" | "translation" | "kind" | "languages" | "added";

export interface Sorting {
  key: SortKey;
  descending: boolean;
}

/** The name of a language code. */
export type NameOf = (code: string) => string;

interface Texts extends Record<Exclude<SortKey, "added">, string> {
  /** Everything that the search looks at. */
  all: string;
}

/** Folding is the slow part. An entry never changes, a new version is another object. */
let known = new WeakMap<GlossaryEntry, Texts>();
// The names of the kinds and the languages do change.
onLanguage(() => {
  known = new WeakMap();
});

function textsOf(entry: GlossaryEntry, nameOf: NameOf): Texts {
  const found = known.get(entry);
  if (found) return found;
  const codes = [entry.sourceLanguage, entry.targetLanguage];
  const term = fold(entry.sourceTerm);
  const translation = fold(entry.targetTerm);
  const kind = fold(kindLabel(entry.kind));
  // Entries for every language come first.
  const languages = codes.map((code) => (code ? fold(nameOf(code)) : "")).join(" ");
  const english = codes.map((code) => (code ? fold(englishName(code) ?? "") : "")).join(" ");
  const all = [term, translation, fold(entry.note ?? ""), kind, languages, english].join("\n");
  const texts = { term, translation, kind, languages, all };
  known.set(entry, texts);
  return texts;
}

/** Every word has to occur somewhere. Accents and case do not matter. */
export function findEntries(entries: readonly GlossaryEntry[], query: string, kind: GlossaryKind | null, nameOf: NameOf) {
  const words = fold(query).split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    if (kind !== null && entry.kind !== kind) return false;
    const { all } = textsOf(entry, nameOf);
    return words.every((word) => all.includes(word));
  });
}

const compare = (a: string | number, b: string | number) => (a < b ? -1 : a > b ? 1 : 0);

/** Entries that are equal in the wanted column follow the alphabet. */
export function sortEntries(entries: readonly GlossaryEntry[], { key, descending }: Sorting, nameOf: NameOf): GlossaryEntry[] {
  const direction = descending ? -1 : 1;
  const valueOf = (entry: GlossaryEntry) => (key === "added" ? entry.createdAt : textsOf(entry, nameOf)[key]);
  return entries.toSorted(
    (a, b) =>
      direction * compare(valueOf(a), valueOf(b)) ||
      compare(textsOf(a, nameOf).term, textsOf(b, nameOf).term) ||
      compare(a.id, b.id),
  );
}
