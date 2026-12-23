import { matches } from "@/lib/text";
import { speaks } from "@/stores/voices";
import type { Gender, Voice } from "@/types";

export interface VoiceFilter {
  /** Words that occur in the name, provider, description, accent or traits. */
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

/** Keeps the order. A fact that the provider does not document never matches a filter for that fact. */
export function filterVoices(voices: readonly Voice[], filter: Partial<VoiceFilter>): Voice[] {
  const { query, language, connectionId, gender, age, accent, traits, favorites, available } = { ...NO_FILTER, ...filter };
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
      matches(query, voice.name, voice.providerName, voice.description, voice.accent, ...voice.tags),
  );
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
const TRAIT_LIMIT = 14;

/** The values that occur in these voices. A filter offers nothing that finds nothing. */
export function choicesOf(voices: readonly Voice[]): VoiceChoices {
  const distinct = (values: (string | null)[]) => [...new Set(values.filter((value) => value !== null))];
  const rank = (age: string) => (AGES.includes(age) ? AGES.indexOf(age) : AGES.length);
  const counts = new Map<string, number>();
  for (const tag of voices.flatMap((voice) => voice.tags)) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  return {
    connectionIds: distinct(voices.map((voice) => voice.connectionId)),
    genders: GENDERS.filter((gender) => voices.some((voice) => voice.gender === gender)),
    ages: distinct(voices.map((voice) => voice.age)).toSorted((a, b) => rank(a) - rank(b)),
    accents: distinct(voices.map((voice) => voice.accent)).toSorted((a, b) => a.localeCompare(b)),
    traits: [...counts]
      .toSorted(([a, many], [b, few]) => few - many || a.localeCompare(b))
      .slice(0, TRAIT_LIMIT)
      .map(([tag]) => tag),
  };
}
