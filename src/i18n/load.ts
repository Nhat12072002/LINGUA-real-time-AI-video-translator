/** Fetches the translation of a language and shows it. */
import { interfaceLanguage, setWords, type Words } from ".";
import { setBackendTexts } from "./backend";
import type { InterfaceLanguage } from "./languages";

/** Each file becomes a part of its own, so that a window loads one language and not all of them. */
const files = import.meta.glob<Words>("./locales/*.json", { import: "default" });

let latest = 0;

/** Resolves when the language is on screen. A file that cannot be read leaves the language as it is. */
export async function showLanguage(language: InterfaceLanguage): Promise<void> {
  const request = ++latest;
  if (language === interfaceLanguage()) return;
  try {
    const load = files[`./locales/${language}.json`];
    const [words, { default: sentences }] = await Promise.all([load?.() ?? {}, import("./backend.json")]);
    // The user may have chosen another one meanwhile.
    if (request !== latest) return;
    setBackendTexts(sentences, words);
    setWords(language, words);
  } catch (error) {
    console.error(`The translation "${language}" could not be loaded.`, error);
  }
}
