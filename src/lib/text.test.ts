import { expect, test } from "vitest";
import { fold, matches } from "./text";

test("accents and case do not matter", () => {
  expect(fold("  Đường Tiếng Việt ")).toBe("duong tieng viet");
  expect(matches("viet TIENG", "Tiếng", null, "Việt")).toBe(true);
  expect(matches("viet nam", "Tiếng Việt")).toBe(false);
});

test("a word is found with the signs of a keyboard", () => {
  expect(fold("Don’t say ‘no’, l’homme, ‚nein‘, donʼt")).toBe("don't say 'no', l'homme, 'nein', don't");
  expect(fold("“Yes”, „ja“")).toBe('"yes", "ja"');
  expect(matches("well-known", "well\u2011known")).toBe(true);
});
