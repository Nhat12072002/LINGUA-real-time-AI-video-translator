import { spawnSync } from "node:child_process";
import { expect, it } from "vitest";
import { INTERFACE_LANGUAGES } from "./languages";

// The script reads the whole source, which takes seconds on a busy computer.
it("has a complete translation for every language", { timeout: 60_000 }, () => {
  // What is missing stands in the errors of the script.
  const { stderr, status } = spawnSync(process.execPath, ["scripts/texts.mjs"], { encoding: "utf8" });
  expect(stderr).toBe("");
  expect(status).toBe(0);
});

it("has a file for every language except English", () => {
  const files = Object.keys(import.meta.glob("./locales/*.json")).map((path) => path.replace(/^.*\/|\.json$/g, ""));
  const wanted = INTERFACE_LANGUAGES.map(({ code }) => code as string).filter((code) => code !== "en");
  expect(files.sort()).toEqual(wanted.sort());
});
