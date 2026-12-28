import { expect, it } from "vitest";
import { choicesOf, filterVoices } from "./filter";
import { testVoice } from "./testVoice";

const VOICES = [
  testVoice("local", "calm", { name: "Calm (F1)", gender: "female", tags: ["calm", "narrator"] }),
  testVoice("windows", "an", { name: "Microsoft An", gender: "male", languages: ["vi"], accent: "Southern", favorite: true }),
  testVoice("azure", "my", { name: "Hoài My", gender: "female", languages: ["vi"], providerName: "Azure Speech", description: "A clear female voice" }),
  testVoice("eleven", "tom", { gender: "male", age: "old", languages: ["en", "vi"], tags: ["deep", "narrator"], description: "Warm storyteller" }),
  testVoice("local", "piper", { languages: ["vi"], installed: false }),
  testVoice("azure", "zoe", { gender: "female", age: "young", languages: ["en"], accent: "British" }),
];
const CONNECTIONS = [{ id: "local", name: "This computer" }, { id: "eleven", name: "Account of the studio" }];
const find = (filter: Parameters<typeof filterVoices>[1]) =>
  filterVoices(VOICES, filter, CONNECTIONS).map((voice) => voice.voiceId);

it.each([
  ["the name without accents", { query: "hoai my" }, ["my"]],
  ["the provider", { query: "azure" }, ["my", "zoe"]],
  ["the description and a trait together", { query: "story deep" }, ["tom"]],
  ["the accent", { query: "southern" }, ["an"]],
  ["the name of the account", { query: "this computer" }, ["calm", "piper"]],
  ["the word for the age", { query: "older" }, ["tom"]],
  ["the word for the gender, together with another one", { query: "female azure" }, ["my", "zoe"]],
  ["a gender whose name is a part of the other one", { query: "male" }, ["an", "tom"]],
  ["the beginning of a gender", { query: "fema" }, ["calm", "my", "zoe"]],
  ["a gender only where it is known", { query: "unknown" }, []],
  ["the language, with voices that speak all of them", { language: "en" }, ["calm", "tom", "zoe"]],
  ["the connection", { connectionId: "local" }, ["calm", "piper"]],
  ["the gender", { gender: "male" }, ["an", "tom"]],
  ["the age", { age: "young" }, ["zoe"]],
  ["the accent of the list", { accent: "British" }, ["zoe"]],
  ["every chosen trait", { traits: ["narrator", "deep"] }, ["tom"]],
  ["favourites", { favorites: true }, ["an"]],
  ["voices that are ready", { language: "vi", available: true }, ["calm", "an", "my", "tom"]],
  ["several facts at once", { language: "vi", gender: "female", query: "calm" }, ["calm"]],
] as const)("finds voices by %s", (_, filter, expected) => {
  expect(find(filter)).toEqual(expected);
});

it("keeps everything without a filter", () => {
  expect(find({})).toHaveLength(VOICES.length);
});

it("offers only facts that occur, ages from young to old and common traits first", () => {
  expect(choicesOf(VOICES)).toEqual({
    connectionIds: ["local", "windows", "azure", "eleven"],
    genders: ["female", "male"],
    ages: ["young", "old"],
    accents: ["British", "Southern"],
    traits: ["narrator", "calm", "deep"],
  });
});
