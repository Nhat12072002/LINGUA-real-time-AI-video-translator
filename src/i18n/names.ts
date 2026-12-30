/** The names of languages in the language of LINGUA. The browser engine knows them all. */
import type { Language } from "@/types";
import { interfaceLanguage, t } from ".";

/** As the backend sends them, with English names. */
let known: readonly Language[] = [];

/** Languages that write the name of a language with a small letter inside a sentence. */
const SMALL: ReadonlySet<string> = new Set(["vi", "fr", "es", "pt", "it", "ru"]);

const capital = (text: string) => text.charAt(0).toLocaleUpperCase(interfaceLanguage()) + text.slice(1);

function nameOf({ code, name }: Language): string {
  if (interfaceLanguage() === "en") return name;
  // "tl" and "no" are what LINGUA and its providers call Filipino and Norwegian. The engine knows both.
  const names = new Intl.DisplayNames(interfaceLanguage(), { type: "language", fallback: "none" });
  return capital(names.of(code) ?? name);
}

/** The languages of the backend with translated names. Without an argument the last ones, for a new language. */
export function nameLanguages(languages = known): Language[] {
  known = languages;
  return known.map((language) => ({ ...language, name: nameOf(language) }));
}

/** The English name, which people also search for. */
export const englishName = (code: string) => known.find((language) => language.code === code)?.name;

/** Turns an English name in a text of the backend into the name inside a sentence. */
export function translateName(english: string): string | undefined {
  const language = known.find(({ name }) => name === english);
  return language && inSentence(nameOf(language));
}

/** The name of a language, or another word that begins a line, in the middle of a sentence. */
export const inSentence = (name: string) =>
  SMALL.has(interfaceLanguage()) ? name.charAt(0).toLocaleLowerCase(interfaceLanguage()) + name.slice(1) : name;

/** "English to Vietnamese" as a line of its own. A source of `null` can be any language, which many languages inflect. */
export const languagePair = (source: string | null, target: string) =>
  source === null
    ? t("Any language to {target}", { target: inSentence(target) })
    : t("{source} to {target}", { source, target: inSentence(target) });
