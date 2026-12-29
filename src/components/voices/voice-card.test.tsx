import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { allLanguages, appError, defaultSettings } from "@/test/backend";
import type { DownloadProgress, PreviewState, Voice, VoiceRef } from "@/types";
import { SAMPLE_SENTENCES } from "./samples";
import { giveElementsASize, testConnection, testModel, testProvider, testVoice } from "./testVoice";
import { VoiceLibrary } from "./voice-library";

beforeAll(giveElementsASize);
afterEach(disconnect);

const VOICES = [
  testVoice("local", "Calm", { languages: ["vi", "en"] }),
  testVoice("cloud", "Linh", { languages: ["vi"], description: "Warm", gender: "female", age: "young", accent: "Northern" }),
  testVoice("cloud", "Zoe", { languages: ["en"] }),
  testVoice("local", "Piper", { languages: ["vi"], installed: false, modelId: "piper" }),
];

type Options = NonNullable<Parameters<typeof startApp>[0]>;

async function open(commands: Options["commands"] = {}, state: Options["state"] = {}) {
  const backend = await startApp({
    state: {
      connections: [testConnection("local", "local"), testConnection("cloud", "eleven_labs", { name: "My account" })],
      ...state,
    },
    commands: {
      list_voices: () => VOICES,
      list_local_models: () => [testModel("piper", { name: "Piper" })],
      preview_voice: () => null,
      stop_preview: () => null,
      ...commands,
    },
  });
  render(<VoiceLibrary />, { wrapper: TooltipProvider });
  const sample = (voice: VoiceRef, state: PreviewState) =>
    act(() => backend.emit({ type: "voice_preview", voice, segmentId: null, state }));
  return { backend, sample };
}

const card = (name: string) => screen.getByRole("article", { name });
const cards = () => screen.getAllByRole("article").map((article) => article.getAttribute("aria-label"));
const button = (place: string, name: string | RegExp) => within(card(place)).getByRole("button", { name });

it("starts with the voices of the target language and marks the one in use", async () => {
  await open();
  await waitFor(() => expect(cards()).toEqual(["Calm", "Linh", "Piper"]));
  await userEvent.click(button("Linh", "Use for Vietnamese"));
  await act(settingsSaved);
  expect(getBackend().settings.dubbing.voices).toEqual({ vi: { connectionId: "cloud", voiceId: "Linh" } });
  expect(card("Linh")).toHaveTextContent("In use for Vietnamese");
  expect(card("Calm")).not.toHaveTextContent("In use");
  await userEvent.click(button("Linh", "Stop using"));
  expect(getBackend().settings.dubbing.voices).toEqual({});
});

it("plays a sample of one voice at a time and stops it", async () => {
  const { backend, sample } = await open();
  await screen.findByRole("article", { name: "Calm" });
  await userEvent.click(button("Calm", "Listen to Calm"));
  await waitFor(() => expect(backend.argsOf("preview_voice")).toHaveLength(1));
  await sample(VOICES[0]!, "playing");
  expect(button("Linh", "Listen to Linh")).toBeInTheDocument();
  await userEvent.click(button("Calm", "Stop Calm"));
  expect(backend.argsOf("stop_preview")).toHaveLength(1);
  // The line of a transcript with the same voice is no sample.
  await act(() => backend.emit({ type: "voice_preview", voice: VOICES[0]!, segmentId: "a", state: "playing" }));
  expect(button("Calm", "Listen to Calm")).toBeInTheDocument();
});

it("plays a sample after a double click", async () => {
  const { backend, sample } = await open();
  await screen.findByRole("article", { name: "Calm" });
  fireEvent.click(button("Calm", "Listen to Calm"), { detail: 1 });
  await sample(VOICES[0]!, "loading");
  fireEvent.click(button("Calm", "Cancel the sample of Calm"), { detail: 2 });
  expect(backend.argsOf("stop_preview")).toEqual([]);
  await userEvent.click(button("Calm", "Cancel the sample of Calm"));
  expect(backend.argsOf("stop_preview")).toHaveLength(1);
});

it("shows the download of a model and what went wrong with it", async () => {
  const { backend } = await open({ download_models: () => null, cancel_download: () => null });
  await screen.findByRole("article", { name: "Piper" });
  const progress = (change: Partial<DownloadProgress>) =>
    act(() =>
      backend.emit({
        type: "download",
        progress: { modelId: "piper", state: "downloading", downloadedBytes: 16, totalBytes: 64, bytesPerSecond: 1, error: null, ...change },
      }),
    );
  await progress({});
  expect(card("Piper")).toHaveTextContent("Downloading, 25%");
  await userEvent.click(button("Piper", "Cancel the download"));
  expect(backend.argsOf("cancel_download")).toEqual([{ id: "piper" }]);
  await progress({ state: "failed", error: appError("offline", "The download was interrupted.") });
  expect(card("Piper")).toHaveTextContent("The download was interrupted.");
  await userEvent.click(button("Piper", "Try again"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["piper"] }]);
});

it("does not say that a chosen voice speaks before it is installed", async () => {
  const settings = defaultSettings();
  settings.dubbing.voices["vi"] = { connectionId: "local", voiceId: "Piper" };
  await open({}, { settings });
  await screen.findByRole("article", { name: "Piper" });
  expect(card("Piper")).not.toHaveTextContent("In use");
  expect(within(card("Piper")).getByText("Download")).toBeInTheDocument();
});

it("compares voices with one sentence and keeps the winner", async () => {
  const { backend, sample } = await open();
  await screen.findByRole("article", { name: "Calm" });
  expect(button("Piper", "Download this voice to compare it")).toHaveAttribute("aria-disabled", "true");
  await userEvent.click(button("Calm", "Compare with other voices"));
  expect(screen.getByRole("button", { name: "Compare" })).toBeDisabled();
  await userEvent.click(button("Linh", "Compare with other voices"));
  await userEvent.click(screen.getByRole("button", { name: "Compare" }));

  const dialog = within(screen.getByRole("dialog", { name: "Compare voices" }));
  const sentence = dialog.getByRole("textbox", { name: "What the voices say in Vietnamese" });
  expect(sentence).toHaveValue(SAMPLE_SENTENCES["vi"]);
  await userEvent.clear(sentence);
  await userEvent.type(sentence, "Xin chào");
  await userEvent.click(dialog.getByRole("button", { name: "Play one after the other" }));
  const spoken = () => backend.argsOf("preview_voice").map(({ voice, text }) => [(voice as Voice).voiceId, text]);
  await waitFor(() => expect(spoken()).toEqual([["Calm", "Xin chào"]]));
  await sample(VOICES[0]!, "playing");
  await sample(VOICES[0]!, "stopped");
  await waitFor(() => expect(spoken()).toEqual([["Calm", "Xin chào"], ["Linh", "Xin chào"]]));
  await userEvent.click(dialog.getByRole("button", { name: "Use Linh" }));
  expect(getBackend().settings.dubbing.voices["vi"]?.voiceId).toBe("Linh");
});

it("finds voices by the provider that their cards name", async () => {
  await open();
  await screen.findByRole("article", { name: "Calm" });
  await userEvent.type(screen.getByRole("searchbox", { name: "Search voices" }), "my account");
  expect(cards()).toEqual(["Linh"]);
});

it.each([
  ["Voice", "Female"],
  ["Age", "Young"],
  ["Accent", "Northern"],
])("filters by %s also when %s is the only one that occurs", async (fact, only) => {
  await open();
  await screen.findByRole("article", { name: "Calm" });
  await userEvent.click(screen.getByRole("button", { name: "Filters" }));
  await userEvent.click(screen.getByRole("combobox", { name: fact }));
  await userEvent.click(await screen.findByRole("option", { name: only }));
  await userEvent.keyboard("{Escape}");
  expect(cards()).toEqual(["Linh"]);
});

it("finds a way out when no voice fits", async () => {
  await open();
  await screen.findByRole("article", { name: "Calm" });
  await userEvent.type(screen.getByRole("searchbox", { name: "Search voices" }), "nobody");
  expect(screen.queryByRole("article")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Clear filters" }));
  expect(cards()).toHaveLength(3);
});

it.each([
  ["local", "Another provider may have one."],
  ["cloud", "Another model for the voice or another provider may have one."],
])("says what may help when no voice speaks the language and %s speaks", async (connectionId, advice) => {
  const settings = defaultSettings();
  settings.translation.targetLanguage = "th";
  settings.dubbing.service.connectionId = connectionId;
  await open({}, { settings, providers: [testProvider("eleven_labs", {}, ["flash", "v4"])] });
  expect(await screen.findByText("No voice speaks Thai")).toBeInTheDocument();
  expect(screen.getByText(advice)).toBeInTheDocument();
});

it("has a sentence for each of the 17 core languages", () => {
  const core = allLanguages().slice(0, 17).map((language) => language.code);
  expect(Object.keys(SAMPLE_SENTENCES).toSorted()).toEqual(core.toSorted());
});
