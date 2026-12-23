import { afterEach, beforeEach, expect, it } from "vitest";
import { solutionFor } from "@/lib/notify";
import { getBackend, patchBackend } from "@/stores/backend";
import { resetRouter, routerStore } from "@/stores/router";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Connection, ProviderKind } from "@/types";

const connection = (id: string, kind: ProviderKind, name: string): Connection => ({
  id,
  kind,
  name,
  endpoint: null,
  region: null,
  timeoutMs: 20_000,
  maxRetries: 2,
  models: { recognition: null, translation: null, speech: null },
  hasKey: true,
  builtin: false,
  status: "ready",
  statusMessage: null,
  checkedAt: null,
});

/** Where the button of a rejected key leads. */
function sectionFor(message: string) {
  solutionFor("invalid_api_key", message)?.onClick();
  const { entries, index } = routerStore.getState();
  return entries[index];
}
const section = (name: string) => ({ page: "settings", section: name });

beforeEach(async () => {
  resetRouter({ page: "dashboard" });
  const settings = defaultSettings();
  settings.features.voice = true;
  settings.translation.targetLanguage = "vi";
  settings.recognition.service.connectionId = "work";
  settings.translation.service.connectionId = "home";
  settings.dubbing.voices = { vi: { connectionId: "eleven", voiceId: "v1" } };
  const connections = [
    connection("home", "open_ai", "OpenAI"),
    connection("work", "open_ai", "OpenAI at work"),
    connection("eleven", "eleven_labs", "ElevenLabs"),
    connection("spare", "deep_l", "DeepL"),
  ];
  await startApp({ state: { settings, connections } });
});
afterEach(disconnect);

it("leads a rejected key to the job of the provider that the error names", () => {
  expect(sectionFor("OpenAI rejected the API key.")).toEqual(section("translation"));
  expect(sectionFor("OpenAI at work rejected the API key.")).toEqual(section("recognition"));
  // Not selected for the voice, but the voice for Vietnamese belongs to it.
  expect(sectionFor("ElevenLabs rejected the API key.")).toEqual(section("speech"));
});

it("leads to the list of all providers when the named one has no job", () => {
  expect(sectionFor("DeepL rejected the API key.")).toEqual(section("general"));
  const { settings } = getBackend();
  patchBackend({ settings: { ...settings, features: { ...settings.features, voice: false } } });
  expect(sectionFor("ElevenLabs rejected the API key.")).toEqual(section("general"));
});

it("suspects the first provider with an account when the error names none", () => {
  expect(sectionFor("The API key was rejected.")).toEqual(section("recognition"));
});
