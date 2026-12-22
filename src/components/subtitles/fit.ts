/** Makes a text fit into a number of rows. The measuring is passed in, so this file knows nothing about the page. */

/** Returns how many rows the text needs at a size. Size 1 is the size from the settings. */
export type CountRows = (text: string, size: number) => number;

export interface FittedText {
  text: string;
  size: number;
}

/** A slightly smaller text is still pleasant to read. Below that, showing less text is better. */
const SMALLER_SIZES = [0.94, 0.88];
const SMALLEST_SIZE = 0.82;

/**
 * Tries smaller sizes first and then keeps the last rows, because they are what is being said now.
 *
 * A line that is still being spoken keeps its size. It changes several times per second, and a text that
 * shrinks with every word is hard to read, so it rolls up row by row like live captions on television.
 */
export function fitText(text: string, maxRows: number, speaking: boolean, countRows: CountRows): FittedText {
  for (const size of speaking ? [1] : [1, ...SMALLER_SIZES, SMALLEST_SIZE]) {
    if (countRows(text, size) <= maxRows) return { text, size };
  }
  const size = speaking ? 1 : SMALLEST_SIZE;
  const rows = (part: string) => countRows(part, size);
  // Letters are the fallback for a single word that is longer than all rows, for example a web address.
  for (const granularity of ["word", "grapheme"] as const) {
    const cuts = cutPoints(text, granularity);
    const cut = speaking
      ? cutAtRow(text, cuts, maxRows, rows)
      : cuts[countWhile(cuts, (candidate) => rows(from(text, candidate)) > maxRows)];
    if (cut !== undefined) return { text: from(text, cut), size };
  }
  return { text, size };
}

/** The space does not break, so the dots never stand alone in a row. */
const from = (text: string, cut: number) => `…\u00a0${text.slice(cut)}`;

/**
 * Cuts the text where a row starts. The rows are filled from the beginning of the text, so the cut stays
 * where it is while words are added at the end.
 */
function cutAtRow(text: string, cuts: number[], maxRows: number, rows: (text: string) => number): number | undefined {
  const starts = rowStarts(text, cuts, rows);
  const first = Math.max(starts.length - maxRows, 0);
  const rowStart = starts[first] ?? 0;
  const rowEnd = starts[first + 1] ?? text.length;
  // The dots need some room of their own. The first words of the row give way, so that the rows below stay the same.
  return cuts.find(
    (cut) =>
      cut > 0 &&
      cut >= rowStart &&
      rows(from(text.slice(0, rowEnd).trimEnd(), cut)) <= 1 &&
      rows(from(text, cut)) <= maxRows,
  );
}

/** Places where the text may begin. Chinese, Japanese and Thai have words, but no spaces between them. */
function cutPoints(text: string, granularity: "word" | "grapheme"): number[] {
  const parts = [...new Intl.Segmenter(undefined, { granularity }).segment(text)];
  return parts.filter((part) => granularity === "grapheme" || part.isWordLike).map((part) => part.index);
}

function rowStarts(text: string, cuts: number[], rows: (text: string) => number): number[] {
  const starts = [0];
  let start = 0;
  while (rows(text.slice(start)) > 1) {
    const later = cuts.filter((cut) => cut > start);
    const fitting = countWhile(later, (cut) => rows(text.slice(start, cut).trimEnd()) <= 1);
    const next = later[Math.max(fitting - 1, 0)];
    if (next === undefined) break;
    starts.push(next);
    start = next;
  }
  return starts;
}

/** Binary search for the number of leading items that match. No item after the first failure may match. */
function countWhile(items: number[], matches: (item: number) => boolean): number {
  let low = 0;
  let high = items.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (matches(items[middle] ?? 0)) low = middle + 1;
    else high = middle;
  }
  return low;
}
