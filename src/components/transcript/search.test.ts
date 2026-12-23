import { expect, it } from "vitest";
import { exampleLine } from "@/test/app";
import { createSearch, findLines, findRanges, stepMatch } from "./search";

const marked = (text: string, query: string) => findRanges(text, query).map(([start, end]) => text.slice(start, end));

it.each([
  ["Tôi cảm ơn, cám ơn", "cam on", ["cảm ơn", "cám ơn"]],
  ["Đèn biển".normalize("NFD"), "den bien", ["Đèn biển".normalize("NFD")]],
  ["one\n  two", "ONE two", ["one\n  two"]],
  ["灯台はどこ", "灯台", ["灯台"]],
  ["aaaa", "aa", ["aa", "aa"]],
  ["anything", "  ", []],
])("marks in %j what %j finds, as it is written", (text, query, found) => {
  expect(marked(text, query)).toEqual(found);
});

it("finds lines in both texts, but not across them", () => {
  const lines = [
    exampleLine({ id: "a", originalText: "Good night", translatedText: "Chúc ngủ ngon" }),
    exampleLine({ id: "b", originalText: "Thanks", translatedText: null }),
  ];
  expect(findLines(lines, "ngu")).toEqual(["a"]);
  expect(findLines(lines, "THANK")).toEqual(["b"]);
  expect(findLines(lines, "night chuc")).toEqual([]);
});

it("starts over at both ends", () => {
  const search = createSearch();
  const steps = [1, 1, 1, -1] as const;
  search.setState({ matches: ["a", "b"] });
  const visited = steps.map((step) => {
    stepMatch(search, step);
    return search.getState().current;
  });
  expect(visited).toEqual(["a", "b", "a", "b"]);
});
