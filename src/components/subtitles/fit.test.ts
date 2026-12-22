import { describe, expect, it } from "vitest";
import { fitText } from "./fit";

/** Breaks the text like a browser that fills every row, with letters of equal width. */
function rowsOf(text: string, columns: number): string[] {
  const rows: string[] = [];
  let row = "";
  for (const part of text.match(/\S+|\s+/g) ?? []) {
    for (const piece of part.length > columns ? [...part] : [part]) {
      if (`${row}${piece}`.trimEnd().length > columns) {
        rows.push(row);
        row = "";
      }
      row += piece;
    }
  }
  return [...rows, row];
}

const page =
  (columns: number) =>
  (text: string, size: number): number =>
    rowsOf(text, Math.floor(columns / size)).length;

describe("fitText", () => {
  it("leaves a text alone that fits", () => {
    expect(fitText("one two three", 1, false, page(20))).toEqual({ text: "one two three", size: 1 });
  });

  it("makes a text a little smaller before it cuts anything", () => {
    const text = "a".repeat(10) + " " + "b".repeat(10);
    expect(fitText(text, 1, false, page(20))).toEqual({ text, size: 0.94 });
    expect(fitText(text, 1, false, page(18))).toEqual({ text, size: 0.82 });
  });

  it("shows the end of a text that is far too long, and marks the missing start", () => {
    const words = Array.from({ length: 40 }, (_, index) => `word${index}`).join(" ");
    const { text, size } = fitText(words, 2, false, page(30));
    expect(size).toBe(0.82);
    expect(text).toMatch(/^…\sword\d+ .* word39$/);
    expect(page(30)(text, size)).toBe(2);
    // Nothing more would have fitted.
    const before = words.slice(0, words.indexOf(text.slice(2))).trimEnd().split(" ").at(-1);
    expect(page(30)(`… ${before} ${text.slice(2)}`, size)).toBe(3);
  });

  it("keeps the size of a line that is still being spoken", () => {
    const { text, size } = fitText("one two three four five six", 1, true, page(12));
    expect(size).toBe(1);
    expect(text).toBe("…\u00a0five six");
  });

  it("moves on by whole rows while words are added", () => {
    const words = Array.from({ length: 60 }, (_, index) => `w${index}`);
    const starts = new Set<string>();
    for (let count = 30; count <= 60; count += 1) {
      const { text } = fitText(words.slice(0, count).join(" "), 2, true, page(24));
      starts.add(text.split(/\s/)[1] ?? "");
      expect(page(24)(text, 1)).toBeLessThanOrEqual(2);
      expect(text.endsWith(`w${count - 1}`)).toBe(true);
    }
    // 31 updates, six words per row: the first word changes only when a new row begins.
    expect(starts.size).toBeLessThanOrEqual(6);
  });

  it("cuts between words in languages without spaces", () => {
    const { text } = fitText("今日はとても良い天気ですから公園へ散歩に行きましょう", 1, true, page(14));
    expect(text).toMatch(/^…\s.+行きましょう$/);
    expect(text.length).toBeLessThanOrEqual(14);
  });

  it("cuts a single endless word between letters", () => {
    const { text } = fitText("x".repeat(100), 2, false, page(10));
    expect(text.startsWith("…\u00a0x")).toBe(true);
    expect(page(10)(text, 0.82)).toBeLessThanOrEqual(2);
  });
});
