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

/** Where a sentence ends and another one follows. "(os error 5)" belongs to the sentence in front of it. */
const ends = (text: string) => [...text.matchAll(/[.!?)](?= [^\s(])/g)].map(({ index }) => index + 1);

/** One entry of the list. A value with a second sentence in it has swallowed a hint, so only `loosely` takes it. */
function find(text: string, loosely = false): string | null {
  const exact = words[text];
  if (typeof exact === "string") return exact;
  for (const { key, names, expression } of patterns) {
    const found = expression.exec(text)?.slice(1);
    if (!found || (!loosely && found.some((value) => ends(value).length > 0))) continue;
    const values = new Map(names.map((name, index) => [name, translatePart(found[index] ?? "")]));
    return String(words[key]).replace(/\{(\w+)\}/g, (all, name: string) => values.get(name) ?? all);
  }
  return null;
}

/**
 * A message, the words of a server and one or two hints may arrive in one text. An entry of the list can have several
 * sentences, so the longest beginning counts. What nobody knows stays as it is. `null` when that is everything.
 */
function read(text: string): string | null {
  const stops = ends(text);
  for (const stop of [text.length, ...stops.toReversed()]) {
    const known = find(text.slice(0, stop));
    if (known === null) continue;
    const rest = text.slice(stop + 1);
    return rest === "" ? known : known + sentenceGap() + (read(rest) ?? rest);
  }
  const [first] = stops;
  const rest = first === undefined ? null : read(text.slice(first + 1));
  return rest === null ? null : `${text.slice(0, first)} ${rest}`;
}

const translate = (text: string): string => read(text) ?? find(text, true) ?? text;

/** The backend writes "480,000" and "1.3 GB". Many languages would read the first one as 480. */
function translateNumber(text: string): string | undefined {
  const [, digits, unit] = /^(\d{1,3}(?:,\d{3})+|\d+(?:\.\d+)?(?= [MG]B$))(?: ([MG]B))?$/.exec(text) ?? [];
  if (digits === undefined) return undefined;
  const number = new Intl.NumberFormat(interfaceLanguage()).format(Number(digits.replaceAll(",", "")));
  if (unit === undefined) return number;
  // The interface shows sizes too, so it has words for the units.
  return String(words[`{size} ${unit}`] ?? `{size} ${unit}`).replace("{size}", number);
}

/** The backend writes "2027-01-14". */
const translateDate = (text: string): string | undefined =>
  /^\d{4}-\d{2}-\d{2}$/.test(text)
    ? new Date(`${text}T00:00`).toLocaleDateString(interfaceLanguage(), { dateStyle: "long" })
    : undefined;

/** What is put into a sentence may be a language, a number, a date, or a whole sentence of its own. */
const translatePart = (text: string): string =>
  translateName(text) ?? translateNumber(text) ?? translateDate(text) ?? translate(text);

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
