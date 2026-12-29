/**
 * Translates what the backend writes for people: errors, hints, and the descriptions of models and providers.
 *
 * The backend speaks English and puts names and numbers into its sentences. `backend.json` lists these sentences with
 * `{…}` where something is put in, and a test compares the list with the Rust source.
 */
import { interfaceLanguage, onLanguage, sentenceGap, type Words } from ".";
import { translateName } from "./names";

interface Pattern {
  key: string;
  names: string[];
  expression: RegExp;
}

const LIMIT = 500;
let words: Words = {};
let patterns: Pattern[] = [];
const done = new Map<string, string>();
onLanguage(() => done.clear());

const fixedLength = (key: string) => key.replace(/\{\w+\}/g, "").length;

function toPattern(key: string): Pattern {
  const parts = key.split(/\{(\w+)\}/);
  const source = parts.map((part, index) => (index % 2 === 0 ? part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") : "(.+?)"));
  return { key, names: parts.filter((_, index) => index % 2 === 1), expression: new RegExp(`^${source.join("")}$`, "s") };
}

/** Takes the translations of the sentences in `keys`. */
export function setBackendTexts(keys: readonly string[], translation: Words) {
  words = translation;
  // The sentence that fixes the most comes first: "{name}: {problem}" fits nearly everything.
  patterns = keys
    .filter((key) => key.includes("{") && typeof translation[key] === "string")
    .toSorted((a, b) => fixedLength(b) - fixedLength(a))
    .map(toPattern);
}

function exact(text: string): string | null {
  const found = words[text];
  return typeof found === "string" ? found : null;
}

function fromPattern(text: string): string | null {
  for (const { key, names, expression } of patterns) {
    const found = expression.exec(text);
    if (!found) continue;
    const values = new Map(names.map((name, index) => [name, translatePart(found[index + 1] ?? "")]));
    return String(words[key]).replace(/\{(\w+)\}/g, (all, name: string) => values.get(name) ?? all);
  }
  return null;
}

const known = (text: string) => exact(text) ?? fromPattern(text);

/** A message and its hint may arrive in one text. This finds the place where the hint begins. */
function inTwo(text: string, read: (message: string) => string | null): string | null {
  for (const { index } of text.matchAll(/[.!?] /g)) {
    const hint = known(text.slice(index + 2));
    const message = hint && read(text.slice(0, index + 1));
    if (message) return message + sentenceGap() + hint;
  }
  return null;
}

/** What comes from a server or from Windows is not in the list. It stays as it is, and the hint behind it is translated. */
const translate = (text: string): string =>
  exact(text) ?? inTwo(text, known) ?? fromPattern(text) ?? inTwo(text, (message) => message) ?? text;

/** What is put into a sentence may be a language, or a whole sentence of its own. */
const translatePart = (text: string): string => translateName(text) ?? translate(text);

export function fromBackend(text: string): string;
export function fromBackend(text: string | null | undefined): string | null;
export function fromBackend(text: string | null | undefined): string | null {
  if (text === null || text === undefined) return null;
  if (interfaceLanguage() === "en" || text === "") return text;
  const earlier = done.get(text);
  if (earlier !== undefined) return earlier;
  if (done.size >= LIMIT) done.clear();
  const translated = translate(text);
  done.set(text, translated);
  return translated;
}
