import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { testModel } from "@/components/voices/testVoice";
import { getBackend } from "@/stores/backend";
import { routerStore } from "@/stores/router";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Connection, DownloadState, ServiceState, Session, UsageStatistics } from "@/types";
import DashboardPage from "./index";

beforeEach(() => {
  // jsdom has no canvas. The waveform then draws nothing.
  Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, value: () => null });
});
afterEach(disconnect);

const session = (id: string, title: string, change: Partial<Session> = {}): Session => ({
  id,
  title,
  sourceLanguage: "ja",
  targetLanguage: "en",
  captureLabel: "VLC media player",
  features: { originalSubtitles: true, translatedSubtitles: true, voice: false },
  recognitionName: null,
  translationName: null,
  speechName: null,
  startedAt: Date.now() - 3_600_000,
  endedAt: Date.now(),
  durationMs: 600_000,
  segmentCount: 1,
  wordCount: 5,
  ...change,
});

/** Statistics with this many minutes on the last days. */
const usage = (...minutes: number[]): UsageStatistics => ({
  sessions: minutes.length,
  listeningMs: minutes.reduce((sum, value) => sum + value, 0) * 60_000,
  lines: minutes.length * 10,
  words: 0,
  voicedLines: 0,
  averageSubtitleDelayMs: null,
  daily: Array.from({ length: 14 }, (_, index) => ({
    date: `2026-03-${String(index + 1).padStart(2, "0")}`,
    listeningMs: (minutes[index - 14 + minutes.length] ?? 0) * 60_000,
    lines: 0,
  })),
});

const HERE: Connection = {
  id: "local",
  kind: "local",
  name: "This computer",
  endpoint: null,
  region: null,
  timeoutMs: 20_000,
  maxRetries: 2,
  models: { recognition: null, translation: null, speech: null },
  hasKey: false,
  builtin: true,
  status: "ready",
  statusMessage: null,
  checkedAt: null,
};

type Options = NonNullable<Parameters<typeof startApp>[0]>;

async function open({ sessions = [] as Session[], statistics = usage(), state = {}, commands = {} }: Partial<Options> & { sessions?: Session[]; statistics?: UsageStatistics } = {}) {
  const backend = await startApp({
    state,
    commands: {
      list_sessions: () => ({ sessions, total: sessions.length }),
      statistics: () => statistics,
      list_audio_devices: () => [],
      list_audio_apps: () => [],
      list_local_models: () => [],
      list_voices: () => [],
      start_session: () => exampleStatus("listening"),
      stop_session: () => exampleStatus("idle"),
      ...commands,
    },
  });
  await waitFor(() => expect(getBackend().setup.status).not.toBeNull());
  render(<DashboardPage />, { wrapper: TooltipProvider });
  return backend;
}

const route = () => routerStore.getState().entries.at(-1);

it("starts a translation and opens the live page with one click", async () => {
  const backend = await open();
  await userEvent.click(screen.getByRole("button", { name: "Start translating" }));
  await waitFor(() => expect(backend.argsOf("start_session")).toHaveLength(1));
  expect(route()).toEqual({ page: "live" });
});

it("leads to the setup instead of a start that would fail", async () => {
  await open({
    commands: {
      setup_status: () => ({
        ...readySetup(),
        translation: {
          ...readySetup().translation,
          ready: false,
          problem: appError("missing_api_key", "DeepL has no API key."),
        },
      }),
    },
  });
  expect(screen.getByText("LINGUA cannot translate yet. DeepL has no API key.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Start translating" })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Finish the setup" }));
  expect(route()).toEqual({ page: "setup" });
});

const SOON = "You can start as soon as the download has finished. It goes on in the background.";

/** Recognition and translation each miss a model of 500 MB. `translation` changes what is in the way there. */
async function openWithoutModels(translation: Partial<ServiceState> = {}) {
  const { recognition, translation: ready } = readySetup();
  const missing = (id: string) => ({ ready: false, missingModels: [id] });
  const backend = await open({
    commands: {
      setup_status: () => ({
        ...readySetup(),
        recognition: { ...recognition, ...missing("listens") },
        translation: { ...ready, ...missing("translates"), ...translation },
      }),
      list_local_models: () => ["listens", "translates"].map((id) => testModel(id, { downloadBytes: 500_000_000 })),
      download_models: () => null,
    },
  });
  const report = (modelId: string, state: DownloadState) =>
    act(() =>
      backend.emit({
        type: "download",
        progress: {
          modelId,
          state,
          downloadedBytes: 100_000_000,
          totalBytes: 500_000_000,
          bytesPerSecond: state === "downloading" ? 5_000_000 : 0,
          error: state === "failed" ? appError("offline", "The connection was lost.", "Check the internet connection.") : null,
        },
      }),
    );
  return { backend, report };
}

it("says why a download has failed, and tries it again", async () => {
  const { backend, report } = await openWithoutModels();
  await report("listens", "downloading");
  await report("translates", "queued");
  expect(screen.getByText(SOON)).toBeInTheDocument();
  expect(screen.getByText("About 3 min left")).toBeInTheDocument();
  await report("listens", "failed");
  await report("translates", "downloading");
  // The other one still loads, but it is not enough.
  expect(screen.getByText("LINGUA needs a download of 900 MB before it can translate. You download it once.")).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toBeInTheDocument();
  expect(screen.queryByText(/left$/)).not.toBeInTheDocument();
  expect(screen.getByRole("alert")).toHaveTextContent("The connection was lost.Check the internet connection.");
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["listens"] }]);
  await report("listens", "queued");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(screen.getByText(SOON)).toBeInTheDocument();
});

it("does not promise a start after the download while something else is missing as well", async () => {
  const problem = appError("missing_api_key", "DeepL has no API key.");
  const { report } = await openWithoutModels({ missingModels: [], problem });
  await report("listens", "downloading");
  expect(screen.getByText("LINGUA cannot translate yet. DeepL has no API key.")).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toBeInTheDocument();
});

it("shows a running session with its last line instead of the start, and stops it", async () => {
  let stopped = false;
  const running = session("s1", "The one that runs", { endedAt: null });
  const backend = await open({
    sessions: [running, session("s0", "Yesterday's film")],
    state: {
      status: exampleStatus("listening"),
      segments: [exampleLine({ translatedText: "Anh đang làm gì ở đây?", translationStatus: "done" })],
    },
    commands: {
      stop_session: () => {
        stopped = true;
        return exampleStatus("idle");
      },
    },
  });
  const card = screen.getByRole("region", { name: "Running translation" });
  expect(card).toHaveTextContent("Anh đang làm gì ở đây?");
  expect(await screen.findByText("Yesterday's film")).toBeInTheDocument();
  expect(screen.queryByText("The one that runs")).not.toBeInTheDocument();
  await userEvent.click(within(card).getByRole("button", { name: "Stop" }));
  expect(stopped).toBe(true);
  // Now it belongs to the history, and the list has been asked for again.
  expect(await screen.findByText("The one that runs")).toBeInTheDocument();
  expect(backend.argsOf("list_sessions").length).toBeGreaterThan(1);
  expect(screen.getByRole("button", { name: "Start translating" })).toBeInTheDocument();
});

it("does not claim to translate while the online services wait for the internet", async () => {
  await open({ state: { status: exampleStatus("listening", { offline: true }) } });
  expect(screen.getByRole("heading", { name: /Waiting for the internet/ })).toBeInTheDocument();
  expect(screen.queryByText("LINGUA is translating")).not.toBeInTheDocument();
});

it("does not call a provider ready for a voice that the session has to go on without", async () => {
  const features = { originalSubtitles: true, translatedSubtitles: true, voice: true };
  await open({ state: { status: exampleStatus("listening", { features }), connections: [HERE] } });
  const provider = await screen.findByRole("button", { name: /Recognition, translation and voice/ });
  expect(provider).toHaveTextContent("Voice not available");
  expect(provider).not.toHaveTextContent("Ready");
});

it("opens an earlier session and brings back its languages", async () => {
  await open({ sessions: [session("s7", "Seven Samurai")] });
  const languages = await screen.findByRole("group", { name: "Languages you used last" });
  await userEvent.click(within(languages).getByRole("button", { name: /Japanese to English/ }));
  await act(settingsSaved);
  const { recognition, translation } = getBackend().settings;
  expect([recognition.sourceLanguage, translation.targetLanguage]).toEqual(["ja", "en"]);
  // The pair is now the current one, so there is nothing left to offer.
  expect(screen.queryByRole("group", { name: "Languages you used last" })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: /Seven Samurai/ }));
  expect(route()).toEqual({ page: "history", sessionId: "s7" });
});

it("welcomes the user on the first day and shows no empty numbers", async () => {
  await open();
  expect(await screen.findByRole("heading", { name: "Welcome to LINGUA" })).toBeVisible();
  expect(screen.getByText("Your sessions will be here")).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Your translations" })).not.toBeInTheDocument();
});

it("shows the numbers without a chart after two days", async () => {
  await open({ sessions: [session("s1", "A film")], statistics: usage(20, 40) });
  const panel = await screen.findByRole("region", { name: "Your translations" });
  expect(panel).toHaveTextContent("1 h");
  expect(panel).not.toHaveTextContent("Until the subtitle");
  expect(within(panel).queryByRole("figure")).not.toBeInTheDocument();
});

it("tells the time of every day in the chart with the arrow keys", async () => {
  await open({ sessions: [session("s1", "A film")], statistics: usage(20, 40, 30) });
  const chart = within(await screen.findByRole("figure"));
  expect(screen.getByRole("figure")).toHaveTextContent("40 min · Fri, Mar 13, the longest day");
  chart.getByRole("group").focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(screen.getByRole("figure")).toHaveTextContent("30 min · Sat, Mar 14");
  await userEvent.keyboard("{ArrowLeft}{ArrowLeft}{ArrowLeft}");
  expect(screen.getByRole("figure")).toHaveTextContent("Nothing translated · Wed, Mar 11");
});

it("says why the list stays empty when the history is switched off", async () => {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  settings.privacy.saveHistory = false;
  await open({ state: { settings } });
  expect(await screen.findByText("Your history is switched off")).toBeInTheDocument();
});
