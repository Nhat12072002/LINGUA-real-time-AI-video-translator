import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { testConnection, testModel, testVoice } from "@/components/voices/testVoice";
import { startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { DownloadState, LatencyMode, Voice } from "@/types";
import { getBackend } from "./backend";
import { settingsSaved, updateSection } from "./settings";
import { disconnect } from "./start";
import {
  automaticVoice,
  chooseVoice,
  downloadModel,
  playSamples,
  refreshVoices,
  reloadVoices,
  setFavoriteVoice,
  stopSample,
  useVoices,
  voicesStore,
} from "./voices";

const toast = vi.hoisted(() => ({ info: vi.fn(), success: vi.fn(), warning: vi.fn(), error: vi.fn() }));
vi.mock("sonner", () => ({ toast }));

afterEach(disconnect);

const ANNA = testVoice("cloud", "anna", { styles: ["calm"] });
const BEN = testVoice("local", "ben", { languages: ["vi"], modelId: "piper", installed: false });

type Options = Parameters<typeof startApp>[0];

async function open({ state, commands }: Options = {}, voices: () => Voice[] = () => [ANNA, BEN]) {
  const connections = [testConnection("local", "local"), testConnection("cloud", "eleven_labs")];
  const backend = await startApp({
    state: { connections, ...state },
    commands: {
      list_voices: voices,
      list_local_models: () => [testModel("piper"), testModel("whisper", { kind: "recognition" })],
      ...commands,
    },
  });
  const { result } = renderHook(useVoices);
  await waitFor(() => expect(result.current.loading).toBe(false));
  return { backend, connections, voices: result };
}

const names = () => voicesStore.getState().voices?.map((voice) => voice.voiceId);
const download = (modelId: string, state: DownloadState) =>
  ({
    type: "download",
    progress: { modelId, state, downloadedBytes: 1, totalBytes: 1, bytesPerSecond: 0, error: null },
  }) as const;

it("names the rules of a model when its download starts", async () => {
  const strict = testModel("strict", { name: "Strict", license: "OpenRAIL-M", licenseUrl: "https://example.com/rules" });
  const { backend } = await open({
    commands: { list_local_models: () => [testModel("piper"), strict], download_models: () => null, open_url: () => null },
  });
  toast.info.mockClear();
  downloadModel("piper");
  expect(toast.info).not.toHaveBeenCalled();
  downloadModel("strict");
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["piper"] }, { ids: ["strict"] }]);
  const [title, { duration, action }] = toast.info.mock.calls[0]!;
  expect(title).toBe("With this download you accept the rules of use of Strict.");
  expect(duration).toBeGreaterThan(10_000);
  action.onClick();
  expect(backend.argsOf("open_url")).toEqual([{ url: "https://example.com/rules" }]);
});

it("asks for the list once, however many components need it", async () => {
  const { backend } = await open();
  renderHook(useVoices);
  renderHook(useVoices);
  expect(names()).toEqual(["anna", "ben"]);
  expect(backend.argsOf("list_voices")).toEqual([{ refresh: false }]);
});

it("does not ask before a component needs the voices", async () => {
  const { backend } = await open();
  disconnect();
  const again = await startApp();
  await act(() => again.emit({ type: "connections", connections: [testConnection("x", "open_ai")] }));
  expect(backend.argsOf("list_voices")).toHaveLength(1);
  expect(again.argsOf("list_voices")).toHaveLength(0);
  expect(names()).toBeUndefined();
});

it("shows a favourite at once and takes it back when it cannot be saved", async () => {
  let refuse: (error: unknown) => void = () => {};
  await open({ commands: { set_favorite_voice: () => new Promise((_, reject) => (refuse = reject)) } });
  let saved = Promise.resolve();
  act(() => void (saved = setFavoriteVoice(ANNA, true)));
  expect(voicesStore.getState().voices?.[0]?.favorite).toBe(true);
  // A list that was on its way does not know the star yet.
  await act(refreshVoices);
  expect(voicesStore.getState().voices?.[0]?.favorite).toBe(true);
  refuse(appError("database", "The favourite could not be saved."));
  await act(() => saved);
  expect(voicesStore.getState().voices?.[0]?.favorite).toBe(false);
  expect(toast.error).toHaveBeenCalledWith("The favourite could not be saved.", expect.anything());
});

it("asks again when a connection changes, but not after every check of it", async () => {
  const { backend, connections } = await open();
  const [local, cloud] = connections;
  await act(() => backend.emit({ type: "connections", connections: [local!, { ...cloud!, checkedAt: 5 }] }));
  expect(backend.argsOf("list_voices")).toHaveLength(1);
  await act(() => backend.emit({ type: "connections", connections: [local!] }));
  // The remembered lists of the other providers are still right, so no cloud provider is asked.
  await waitFor(() => expect(backend.argsOf("list_voices")).toEqual([{ refresh: false }, { refresh: false }]));
});

it("reads the voices of another model, and then checks whether LINGUA can speak", async () => {
  const { backend } = await open();
  const asked = () => backend.calls.map(({ command }) => command).filter((name) => /^(list_voices|setup_status)$/.test(name));
  await act(() => updateSection("dubbing", { service: { connectionId: "cloud", model: "turbo" } }));
  // The other providers have the same voices as before, so nobody is asked again without need.
  await waitFor(() => expect(backend.argsOf("list_voices")).toEqual([{ refresh: false }, { refresh: false }]));
  await waitFor(() => expect(asked().at(-1)).toBe("setup_status"));
});

it("reads the list again after a model was deleted, but not when nobody needs it", async () => {
  const { backend } = await open();
  await act(reloadVoices);
  expect(backend.argsOf("list_voices")).toHaveLength(2);
  disconnect();
  const again = await startApp();
  await reloadVoices();
  expect(again.argsOf("list_voices")).toHaveLength(0);
});

it("asks again when a model with voices was installed, not for another model", async () => {
  let installed = false;
  const { backend } = await open({}, () => [{ ...BEN, installed }]);
  await act(() => backend.emit(download("whisper", "installed")));
  await act(() => backend.emit(download("piper", "downloading")));
  expect(backend.argsOf("list_voices")).toHaveLength(1);
  installed = true;
  await act(() => backend.emit(download("piper", "installed")));
  await waitFor(() => expect(voicesStore.getState().voices?.[0]?.installed).toBe(true));
});

it("keeps the old list when a new one cannot be loaded", async () => {
  const list = vi.fn((): Voice[] => [ANNA]);
  await open({}, list);
  list.mockImplementation(() => {
    throw appError("offline", "No internet connection.");
  });
  await act(refreshVoices);
  expect(names()).toEqual(["anna"]);
  expect(voicesStore.getState().error).toBeNull();
  expect(toast.error).toHaveBeenCalledWith("No internet connection.", expect.anything());
});

it("drops a speaking style that the new voice does not have", async () => {
  const settings = defaultSettings();
  settings.dubbing.voices = { vi: { connectionId: "cloud", voiceId: "anna" } };
  settings.dubbing.tuning.style = "calm";
  await open({ state: { settings } });
  act(() => void chooseVoice("en", ANNA));
  expect(getBackend().settings.dubbing.tuning.style).toBe("calm");
  act(() => void chooseVoice("vi", BEN));
  await act(settingsSaved);
  const { tuning, voices } = getBackend().settings.dubbing;
  expect(tuning.style).toBeNull();
  // Only the reference is saved, not everything that is known about the voice.
  expect(voices).toEqual({
    en: { connectionId: "cloud", voiceId: "anna" },
    vi: { connectionId: "local", voiceId: "ben" },
  });
  await act(() => chooseVoice("vi", null));
  expect(getBackend().settings.dubbing.voices).not.toHaveProperty("vi");
});

it("chooses like the engine when the user has not chosen", () => {
  const voices = [
    testVoice("cloud", "other", { favorite: true }),
    testVoice("local", "missing", { favorite: true, installed: false }),
    testVoice("local", "english", { favorite: true, languages: ["en"] }),
    testVoice("local", "first"),
    testVoice("local", "star", { favorite: true }),
  ];
  const chosen = (list: Voice[], mode: LatencyMode = "balanced") => automaticVoice(list, "local", "vi", mode)?.voiceId;
  expect(chosen(voices)).toBe("star");
  expect(chosen(voices.slice(0, 4))).toBe("first");
  expect(automaticVoice(voices, "azure", "vi", "balanced")).toBeUndefined();
  // A voice that speaks at once is better than the first one, but not than a favourite.
  const quick = testVoice("local", "quick", { tags: ["calm", "fast"] });
  expect(chosen([...voices.slice(0, 4), quick])).toBe("quick");
  expect(chosen([...voices.slice(0, 4), quick], "accuracy")).toBe("first");
  expect(chosen([...voices, quick])).toBe("star");
  expect(chosen([...voices, { ...quick, favorite: true }])).toBe("quick");
  expect(chosen([...voices, { ...quick, favorite: true }], "accuracy")).toBe("star");
});

/** A backend whose samples end when the test says so. */
async function openPlayer(refused: string[] = []) {
  const send = (state: "loading" | "playing" | "stopped", voiceId: string) =>
    backend.emit({ type: "voice_preview", voice: { connectionId: "cloud", voiceId }, segmentId: null, state });
  let current = "";
  const { backend } = await open({
    commands: {
      preview_voice: ({ voice }) => {
        const { voiceId } = voice as Voice;
        if (refused.includes(voiceId)) throw appError("quota_exceeded", `${voiceId} has no credit.`);
        current = voiceId;
        void send("loading", voiceId);
      },
      stop_preview: () => void send("stopped", current),
    },
  });
  const heard = () => backend.argsOf("preview_voice").map(({ voice }) => (voice as Voice).voiceId);
  return { backend, emit: (...sample: Parameters<typeof send>) => act(() => send(...sample)), heard };
}

const SERIES = ["a", "b", "c"].map((id) => testVoice("cloud", id));

it("plays one voice after the other with the same text and the newest voice controls", async () => {
  const { backend, emit, heard } = await openPlayer();
  void updateSection("general", { closeToTray: true });
  const done = vi.fn();
  void playSamples(SERIES.slice(0, 2), "vi", "Xin chào").then(done);
  await waitFor(() => expect(heard()).toEqual(["a"]));
  expect(backend.calls.findIndex((c) => c.command === "update_settings")).toBeLessThan(
    backend.calls.findIndex((c) => c.command === "preview_voice"),
  );
  await emit("playing", "a");
  expect(heard()).toEqual(["a"]);
  await emit("stopped", "a");
  await waitFor(() => expect(heard()).toEqual(["a", "b"]));
  await emit("playing", "b");
  expect(done).not.toHaveBeenCalled();
  await emit("stopped", "b");
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(backend.argsOf("preview_voice").map(({ text }) => text)).toEqual(["Xin chào", "Xin chào"]);
});

it("ends the series when the user stops it", async () => {
  const { heard } = await openPlayer();
  const done = vi.fn();
  void playSamples(SERIES, "vi", null).then(done);
  await waitFor(() => expect(getBackend().preview?.voice.voiceId).toBe("a"));
  await act(stopSample);
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(heard()).toEqual(["a"]);
});

it("ends the series when a line of the transcript is played", async () => {
  const { backend, heard } = await openPlayer();
  const done = vi.fn();
  void playSamples(SERIES, "vi", null).then(done);
  await waitFor(() => expect(getBackend().preview?.voice.voiceId).toBe("a"));
  await act(() =>
    backend.emit({ type: "voice_preview", voice: { connectionId: "cloud", voiceId: "a" }, segmentId: "line", state: "playing" }),
  );
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(heard()).toEqual(["a"]);
  expect(getBackend().preview?.segmentId).toBe("line");
});

it("goes on with the next voice when one fails", async () => {
  const { heard } = await openPlayer(["a"]);
  void playSamples(SERIES, "vi", null);
  await waitFor(() => expect(heard()).toEqual(["a", "b"]));
  expect(toast.error).toHaveBeenCalledWith("a has no credit.", expect.anything());
  await act(stopSample);
});
