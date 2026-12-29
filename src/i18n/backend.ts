/**
 * Translates what the backend writes for people: errors, hints, and the descriptions of models and providers.
 *
 * The backend speaks English and puts names and numbers into its sentences. `backend.json` lists these sentences with
 * `{…}` where something is put in, and a test compares the list with the Rust source.
 */
import { interfaceLanguage, onLanguage, type Words } from ".";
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

function translate(text: string): string {
  const exact = words[text];
  if (typeof exact === "string") return exact;
  for (const { key, names, expression } of patterns) {
    const found = expression.exec(text);
    if (!found) continue;
    const values = new Map(names.map((name, index) => [name, translatePart(found[index + 1] ?? "")]));
    return String(words[key]).replace(/\{(\w+)\}/g, (all, name: string) => values.get(name) ?? all);
  }
  return text;
}

/** What is put into a sentence may be a language, or a whole sentence of its own. */
const translatePart = (text: string): string => translateName(text) ?? translate(text);

export function fromBackend(text: string): string;
export function fromBackend(text: string | null | undefined): string | null;
export function fromBackend(text: string | null | undefined): string | null {
  if (text === null || text === undefined) return null;
  if (interfaceLanguage() === "en" || text === "") return text;
  const known = done.get(text);
  if (known !== undefined) return known;
  if (done.size >= LIMIT) done.clear();
  const translated = translate(text);
  done.set(text, translated);
  return translated;
}
