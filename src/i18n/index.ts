/**
 * The language of LINGUA itself.
 *
 * The English text in the source is the key of every translation, so the code reads like the window. `scripts/texts.mjs`
 * collects the texts, and a test compares them with `locales`. DEVELOPMENT.md tells how to add a text or a language.
 *
 * Nothing here is a hook: a new language draws the whole window again, so `t` works in every function that runs while
 * something is drawn. A constant at the top of a file is older than the choice of the language and needs `msg`.
 */
import { createElement, Fragment, type ReactNode, useSyncExternalStore } from "react";
import type { InterfaceLanguage } from "./languages";

/** One text, or one for every plural form of the language. */
export type Translation = string | Partial<Record<Intl.LDMLPluralRule, string>>;
export type Words = Readonly<Record<string, Translation>>;

type Names<T extends string> = T extends `${string}{${infer Name}}${infer Rest}` ? Name | Names<Rest> : never;
type Values<N extends string, V> = [N] extends [never] ? [] : [values: Readonly<Record<N, V>>];
type Plain = string | number;

let language: InterfaceLanguage = "en";
let words: Words = {};
let numbers = new Intl.NumberFormat("en");
let plurals = new Intl.PluralRules("en");
const listeners = new Set<() => void>();

/** The language on screen, also for dates and numbers. */
export const interfaceLanguage = () => language;

/** Changes the language. `translation` belongs to it and is empty for English. */
export function setWords(next: InterfaceLanguage, translation: Words) {
  language = next;
  words = translation;
  numbers = new Intl.NumberFormat(next);
  plurals = new Intl.PluralRules(next);
  document.documentElement.lang = next;
  for (const listener of listeners) listener();
}

export function onLanguage(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** Draws a component again when the language changes. Only the roots of the two windows need it. */
export const useInterfaceLanguage = () => useSyncExternalStore(onLanguage, interfaceLanguage);

/** "Open##the lid" is the English "Open". The rest tells translators which of two meanings it has. */
export const english = (key: string) => key.split("##", 1)[0] ?? key;

function lookUp(key: string): string {
  const found = words[key];
  return typeof found === "string" ? found : english(key);
}

const fill = (text: string, values: Readonly<Record<string, Plain>> | undefined) =>
  values ? text.replace(/\{(\w+)\}/g, (all, name: string) => String(values[name] ?? all)) : text;

/** A text in the language of LINGUA: `t("Delete {title}?", { title })`. The first argument is always a literal. */
export const t = <const T extends string>(text: T, ...[values]: Values<Names<T>, Plain>): string =>
  fill(lookUp(text), values);

/** A text that stands in a constant. It is no string, so the compiler finds every place that forgets `tr`. */
export interface Message<N extends string = never> {
  readonly english: string;
  readonly names?: N;
}

export const msg = <const T extends string>(text: T): Message<Names<T>> => ({ english: text });

/** Shows what `msg` has marked. */
export const tr = <N extends string>(message: Message<N>, ...[values]: Values<N, Plain>): string =>
  fill(lookUp(message.english), values);

/** A text with a number: `plural(lines, "{count} line", "{count} lines")`. Other languages have more forms than two. */
export function plural<const One extends string, const Many extends string>(
  count: number,
  one: One,
  many: Many,
  ...[values]: Values<Exclude<Names<One> | Names<Many>, "count">, Plain>
): string {
  const found = words[many];
  const form = typeof found === "object" ? (found[plurals.select(count)] ?? found.other) : found;
  return fill(form ?? english(count === 1 ? one : many), { ...values, count: numbers.format(count) });
}

/** What stands between two whole sentences. Chinese and Japanese write no space there. */
export const sentenceGap = () => (/^(zh|ja)/.test(language) ? "" : " ");

/** Puts whole sentences behind each other: `sentences(problem, hint)`. */
export const sentences = (...parts: readonly (string | false | null | undefined)[]) =>
  parts.filter(Boolean).join(sentenceGap());

/** A text with elements in it: `rich("Press {keys} to stop.", { keys: <Kbd keys="Esc" /> })`. */
export function rich<const T extends string>(text: T, values: Readonly<Record<Names<T>, ReactNode>>): ReactNode {
  // Every second part is the name of an element.
  const parts = lookUp(text).split(/\{(\w+)\}/);
  const elements = values as Readonly<Record<string, ReactNode>>;
  return createElement(Fragment, null, ...parts.map((part, index) => (index % 2 === 0 ? part : elements[part])));
}
