import { interfaceLanguage } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { fold, matches } from "@/lib/text";
import { speaks } from "@/stores/voices";
import type { Connection, Gender, Voice } from "@/types";
import { ageName, genderName, toWords } from "./describe";

export interface VoiceFilter {
  /** Words that occur in the name, provider, gender, age, accent, description or traits. */
  query: string;
  language: string | null;
  connectionId: string | null;
  gender: Gender | null;
  age: string | null;
  accent: string | null;
  /** The voice must have all of them. */
  traits: readonly string[];
  favorites: boolean;
  /** Leaves out voices whose model has to be downloaded first. */
  available: boolean;
}

export const NO_FILTER: VoiceFilter = {
  query: "",
  language: null,
  connectionId: null,
  gender: null,
  age: null,
  accent: null,
  traits: [],
  favorites: false,
  available: false,
};

/**
 * Keeps the order. A fact that the provider does not document never matches a filter for that fact.
 * A query needs the connections, because the rows and cards show their names.
 */
export function filterVoices(
  voices: readonly Voice[],
  filter: Partial<VoiceFilter>,
  connections: readonly Pick<Connection, "id" | "name">[] = [],
): Voice[] {
  const { query, language, connectionId, gender, age, accent, traits, favorites, available } = { ...NO_FILTER, ...filter };
  const providers = new Map(connections.map(({ id, name }) => [id, name]));
  return voices.filter(
    (voice) =>
      (language === null || speaks(voice, language)) &&
      (connectionId === null || voice.connectionId === connectionId) &&
      (gender === null || voice.gender === gender) &&
      (age === null || voice.age === age) &&
      (accent === null || voice.accent === accent) &&
      (!favorites || voice.favorite) &&
      (!available || voice.installed) &&
      traits.every((trait) => voice.tags.includes(trait)) &&
      isFound(voice, query, providers.get(voice.connectionId)),
  );
}

function isFound(voice: Voice, query: string, provider: string | undefined): boolean {
  const { name, providerName, description, accent, gender, age, tags } = voice;
  // "male" is the end of "female", so the gender counts from its start, and a description cannot contradict it.
  const genders = gender === "unknown" ? [] : fold(`${genderName(gender)} ${gender}`).split(/\s+/);
  const words = fold(query).split(/\s+/).filter((word) => !genders.some((part) => part.startsWith(word)));
  if (gender === "female" && words.includes("male")) return false;
  // The words of the backend also count in English.
  const facts = [provider, description, accent, age, ...tags];
  const texts = [name, providerName, age && ageName(age), ...facts, ...facts.map((fact) => fromBackend(fact))];
  return !asksForOther(gender, words, texts) && matches(words.join(" "), ...texts);
}

/**
 * Whether the query names the other gender in the language of LINGUA. In Vietnamese that is "nam", which without its
 * accents is also in "nằm" and "Vietnamese". A female voice "miền Nam", from the south, has it as a word of its own.
 */
function asksForOther(gender: Gender, words: readonly string[], texts: readonly (string | null | undefined)[]): boolean {
  const other = gender === "female" ? genderName("male") : gender === "male" ? genderName("female") : null;
  if (!other || !words.includes(fold(other))) return false;
  const written = (text: string) => text.normalize("NFC").toLowerCase();
  return !texts.some((text) => text && written(text).split(/[^\p{L}\p{M}]+/u).includes(written(other)));
}

export interface VoiceChoices {
  connectionIds: string[];
  genders: Gender[];
  ages: string[];
  accents: string[];
  /** The most common ones first. */
  traits: string[];
}

const AGES = ["young", "middle-aged", "old"];
const GENDERS: Gender[] = ["female", "male", "neutral"];
/** Owners of cloud voices write free text into the traits, so the rare ones stay out. The search finds them. */
const TRAIT_LIMIT = 18;

/** The values that occur in these voices. A filter offers nothing that finds nothing. */
export function choicesOf(voices: readonly Voice[]): VoiceChoices {
  const distinct = (values: (string | null)[]) => [...new Set(values.filter((value) => value !== null))];
  const rank = (age: string) => (AGES.includes(age) ? AGES.indexOf(age) : AGES.length);
  const byName = (a: string, b: string) => toWords(a).localeCompare(toWords(b), interfaceLanguage());
  const counts = new Map<string, number>();
  for (const tag of voices.flatMap((voice) => voice.tags)) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  return {
    connectionIds: distinct(voices.map((voice) => voice.connectionId)),
    genders: GENDERS.filter((gender) => voices.some((voice) => voice.gender === gender)),
    ages: distinct(voices.map((voice) => voice.age)).toSorted((a, b) => rank(a) - rank(b)),
    accents: distinct(voices.map((voice) => voice.accent)).toSorted(byName),
    traits: [...counts]
      .toSorted(([a, many], [b, few]) => few - many || byName(a, b))
      .slice(0, TRAIT_LIMIT)
      .map(([tag]) => tag),
  };
}
