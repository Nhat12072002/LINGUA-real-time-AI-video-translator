import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { testConnection, testModel, testProvider } from "@/components/voices/testVoice";
import { getBackend } from "@/stores/backend";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { LocalModel, ProviderDescriptor, ProviderKind, Settings, TranscriptSegment } from "@/types";
import { NothingToTranslate } from "./nothing-to-translate";

afterEach(disconnect);

/** A finished line that needs no translation, because it is in the language of the user already. */
const said = (sequence: number, change: Partial<TranscriptSegment> = {}) =>
  exampleLine({
    id: `${sequence}`,
    sequence,
    originalText: `Câu số ${sequence}.`,
    sourceLanguage: "vi",
    translationStatus: "skipped",
    ...change,
  });

/** Nobody was understood, and so the line has no words and no language. */
const unheard = (sequence: number) =>
  said(sequence, { originalText: "", sourceLanguage: null, transcriptionStatus: "failed" });

const threeLines = (language = "vi") =>
  [1, 2, 3].map((sequence) => said(sequence, { sourceLanguage: language, targetLanguage: language }));

interface Options {
  lines?: TranscriptSegment[];
  settings?: (settings: Settings) => void;
  /** The languages that the translator writes, when it is one in the internet. */
  written?: string[];
  models?: LocalModel[];
}

const translator = (kind: ProviderKind, languages: string[] = []): ProviderDescriptor => {
  const provider = testProvider(kind);
  return { ...provider, services: provider.services.map((job) => ({ ...job, service: "translation", languages })) };
};

async function open({ lines = threeLines(), settings: change, written = [], models = [] }: Options = {}) {
  const settings = defaultSettings();
  change?.(settings);
  const drawn = vi.fn();
  const backend = await startApp({
    state: {
      settings,
      status: exampleStatus("listening"),
      segments: lines,
      providers: [translator("local"), translator("deep_l", written)],
      connections: [testConnection("local", "local"), testConnection("deepl", "deep_l")],
    },
    commands: { list_local_models: () => models },
  });
  render(
    <Profiler id="notice" onRender={drawn}>
      <NothingToTranslate />
    </Profiler>,
  );
  await act(() => Promise.resolve());
  return {
    backend,
    drawn,
    say: (line: TranscriptSegment) => act(() => backend.emit({ type: "segment", segment: line })),
  };
}

const notice = () => screen.queryByRole("status");
const offer = () => screen.queryByRole("button")?.textContent;
const settings = () => getBackend().settings;

it("says after three finished lines in the language of the user why nothing is translated", async () => {
  const { say } = await open({ lines: [] });
  await say(said(1));
  await say(unheard(2));
  await say(said(3));
  await say(said(4, { transcriptionStatus: "partial" }));
  expect(notice()).not.toBeInTheDocument();
  await say(said(4, { revision: 2 }));
  expect(notice()).toHaveTextContent(
    /^This is already Vietnamese\. There is nothing to translate and nothing to speak\.$/,
  );
  expect(offer()).toBe("Translate to English");
});

it.each<[string, Partial<TranscriptSegment>]>([
  ["is translated", { translatedText: "Chào", translationStatus: "done" }],
  ["waits for its translation", { translationStatus: "pending" }],
  ["could not be translated", { translationStatus: "failed" }],
])("counts only lines in a row when one in another language %s", async (_, change) => {
  const { say } = await open({ lines: [said(1), said(2), said(3, { sourceLanguage: "en", ...change }), said(4)] });
  expect(notice()).not.toBeInTheDocument();
  await say(said(5));
  expect(notice()).not.toBeInTheDocument();
  await say(said(6));
  expect(notice()).toBeInTheDocument();
});

it("translates into the offered language like the picker, which also remembers it", async () => {
  const { backend } = await open({
    settings: ({ general }) => {
      general.recentLanguages = ["vi"];
    },
  });
  await userEvent.click(screen.getByRole("button", { name: "Translate to English" }));
  expect(notice()).not.toBeInTheDocument();
  await act(settingsSaved);
  expect(settings().translation.targetLanguage).toBe("en");
  expect(settings().general.recentLanguages).toEqual(["en", "vi"]);
  expect(backend.argsOf("update_settings")).toHaveLength(1);
});

it("stays while words arrive, and ends as soon as a finished line needs a translation", async () => {
  const { say, drawn } = await open();
  const before = drawn.mock.calls.length;
  const english = (revision: number, change: Partial<TranscriptSegment>) =>
    say(said(5, { originalText: "Where have you been?", sourceLanguage: "en", revision, ...change }));

  await say(unheard(4));
  // While somebody speaks, the language is only a guess.
  await english(1, { originalText: "Where", transcriptionStatus: "partial", translationStatus: "pending" });
  await english(2, { transcriptionStatus: "partial", translatedText: "Anh", translationStatus: "draft" });
  expect(notice()).toBeInTheDocument();
  expect(drawn).toHaveBeenCalledTimes(before);

  // The row of this line says "Waiting for translation" now.
  await english(3, { translationStatus: "pending" });
  expect(notice()).not.toBeInTheDocument();
  await english(4, { translatedText: "Anh đã ở đâu?", translationStatus: "done" });
  await say(said(6));
  expect(notice()).not.toBeInTheDocument();
});

it("stays away while a line that could not be translated is tried again", async () => {
  const { say } = await open();
  expect(notice()).toBeInTheDocument();
  await say(said(4, { sourceLanguage: "en", translationStatus: "failed" }));
  expect(notice()).not.toBeInTheDocument();
  await say(said(4, { sourceLanguage: "en", translationStatus: "pending", revision: 2 }));
  expect(notice()).not.toBeInTheDocument();
});

it("ends with the session", async () => {
  const { backend } = await open();
  expect(notice()).toBeInTheDocument();
  await act(() => backend.emit({ type: "status", status: exampleStatus("stopping") }));
  expect(notice()).not.toBeInTheDocument();
  await act(() => backend.emit({ type: "status", status: exampleStatus("idle") }));
  expect(notice()).not.toBeInTheDocument();
});

it.each<[string, () => Promise<boolean>]>([
  ["language of the user", () => updateSection("translation", { targetLanguage: "ja" })],
  ["spoken language", () => updateSection("recognition", { sourceLanguage: "ja" })],
])("ends when the %s changes", async (_, change) => {
  await open();
  expect(notice()).toBeInTheDocument();
  await act(change);
  expect(notice()).not.toBeInTheDocument();
});

it("still says it when the user has chosen the same language twice", async () => {
  await open({
    settings: ({ recognition }) => {
      recognition.sourceLanguage = "vi";
    },
  });
  expect(notice()).toBeInTheDocument();
});

it("says nothing when no translation is wanted", async () => {
  await open({
    settings: ({ features }) => {
      features.translatedSubtitles = false;
    },
  });
  expect(notice()).not.toBeInTheDocument();
  await act(() => updateSection("features", { voice: true }));
  expect(notice()).toBeInTheDocument();
});

/** Somebody who reads one language and has chosen these before, the newest one first. */
const reader = (language: string, ...recentLanguages: string[]) => ({
  lines: threeLines(language),
  settings: ({ general, translation }: Settings) => {
    general.recentLanguages = recentLanguages;
    translation.targetLanguage = language;
  },
});

it.each([
  ["the language that was chosen last", reader("vi", "vi", "ja", "de"), "Translate to Japanese"],
  ["another language than the other script of Chinese", reader("zh-Hans", "zh-Hant", "zh-Hans", "ko"), "Translate to Korean"],
  ["a language that was chosen before to somebody who reads English", reader("en", "en", "vi"), "Translate to Vietnamese"],
])("offers %s", async (_, options, expected) => {
  await open(options);
  expect(offer()).toBe(expected);
});

it("offers only a language that the translator writes", async () => {
  const { lines, settings: change } = reader("vi", "ja", "de");
  const withDeepL = (all: Settings) => {
    change(all);
    all.translation.service.connectionId = "deepl";
  };
  await open({ lines, settings: withDeepL, written: ["vi", "en", "de"] });
  expect(offer()).toBe("Translate to German");
});

it("offers only a language that the quick models on this computer write", async () => {
  const pack = testModel("quick-vi", { kind: "quick_translation", languages: ["vi", "en"], installed: true });
  await open({ ...reader("vi", "ja"), models: [pack] });
  expect(offer()).toBe("Translate to English");
});

it("offers nothing to somebody who reads English and has chosen no other language yet", async () => {
  await open(reader("en", "en"));
  expect(notice()).toHaveTextContent(
    /^This is already English\. There is nothing to translate and nothing to speak\. Choose another language above\.$/,
  );
  expect(offer()).toBeUndefined();
});
