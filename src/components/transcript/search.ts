/** Finds text in the dialogue. Case and accents do not matter, so "cam" finds "cảm". */
import { useState } from "react";
import { createStore, type StoreApi } from "zustand";
import { fold } from "@/lib/text";
import type { TranscriptSegment } from "@/types";

const normalize = (text: string) => fold(text).replace(/\s+/g, " ");

/** A line object never changes, so its text is prepared once. */
const prepared = new WeakMap<TranscriptSegment, string>();

function searchText(line: TranscriptSegment): string {
  let text = prepared.get(line);
  if (text === undefined) {
    // The line break keeps a match from reaching across the two texts.
    text = `${normalize(line.originalText)}\n${normalize(line.translatedText ?? "")}`;
    prepared.set(line, text);
  }
  return text;
}

/** Ids of the lines that contain the text, in the order of the dialogue. */
export function findLines(lines: Iterable<TranscriptSegment>, query: string): string[] {
  const wanted = normalize(query);
  if (!wanted) return [];
  const found: string[] = [];
  for (const line of lines) if (searchText(line).includes(wanted)) found.push(line.id);
  return found;
}

/** Start and end of every match, as positions in the text as it is written. */
export function findRanges(text: string, query: string): [number, number][] {
  const wanted = normalize(query);
  if (!wanted) return [];
  let plain = "";
  // For every letter of `plain` the place it came from. "ế" becomes "e", and "ß" may become more than one.
  const starts: number[] = [];
  const ends: number[] = [];
  let at = 0;
  for (const char of text) {
    const isSpace = /\s/.test(char);
    const part = isSpace ? (plain.endsWith(" ") ? "" : " ") : fold(char);
    const end = at + char.length;
    for (let count = 0; count < part.length; count += 1) {
      starts.push(at);
      ends.push(end);
    }
    // An accent that is a character of its own belongs to the letter before it.
    if (part === "" && ends.length > 0) ends[ends.length - 1] = end;
    plain += part;
    at = end;
  }
  const ranges: [number, number][] = [];
  for (let found = plain.indexOf(wanted); found >= 0; found = plain.indexOf(wanted, found + wanted.length)) {
    ranges.push([starts[found] ?? 0, ends[found + wanted.length - 1] ?? text.length]);
  }
  return ranges;
}

interface SearchState {
  query: string;
  /** Lines that contain the text. Filled by the list. */
  matches: readonly string[];
  current: string | null;
  /** Grows whenever the list should show the current match, also when it is still the same one. */
  jumps: number;
}

/** Connects a `<TranscriptSearch/>` anywhere on the page with one list. */
export type TranscriptSearchState = StoreApi<SearchState>;

export const createSearch = (): TranscriptSearchState =>
  createStore(() => ({ query: "", matches: [], current: null, jumps: 0 }));

export function useTranscriptSearch(): TranscriptSearchState {
  const [search] = useState(createSearch);
  return search;
}

/** Goes to the next match, or with -1 to the one before, and starts over at the end. */
export function stepMatch(search: TranscriptSearchState, direction: 1 | -1) {
  search.setState(({ matches, current, jumps }) => {
    if (matches.length === 0) return {};
    const index = current === null ? -1 : matches.indexOf(current);
    const next = index < 0 && direction < 0 ? matches.length - 1 : (index + direction + matches.length) % matches.length;
    return { current: matches[next] ?? null, jumps: jumps + 1 };
  });
}
