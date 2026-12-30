import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { forgetSession, getBackend } from "@/stores/backend";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { ActiveService, EngineMetrics, EngineStatus, Settings } from "@/types";
import LivePage from "./index";
import { useSidebarState } from "./sidebar-state";

beforeEach(() => {
  // jsdom has no canvas and no layout, and a list without a height draws no rows.
  Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, value: () => null });
  vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(60);
  useSidebarState.setState(useSidebarState.getInitialState(), true);
  // The first moment after a start or a stop is only over when a test says so.
  vi.useFakeTimers({ toFake: ["performance"] });
});
afterEach(() => {
  disconnect();
  vi.useRealTimers();
});

type Options = NonNullable<Parameters<typeof startApp>[0]>;

async function openPage({ state, commands }: Options = {}) {
  const backend = await startApp({ state, commands: { list_voices: () => [], ...commands } });
  render(
    <TooltipProvider>
      <LivePage />
    </TooltipProvider>,
  );
  return { backend, user: userEvent.setup() };
}

const withVoice = (): Settings => {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  settings.features.voice = true;
  return settings;
};
const cloud = (name: string): ActiveService => ({ connectionId: name, name, model: null, isLocal: false });
const button = (name: string) => screen.getByRole("button", { name });
const session = () => screen.getByRole("region", { name: "Session" });
const performance = () => screen.getByLabelText("Performance");

const stage = (averageMs: number | null) => ({ lastMs: averageMs, averageMs, p95Ms: averageMs, samples: averageMs === null ? 0 : 5 });
const metrics: EngineMetrics = {
  recognition: stage(335),
  translation: stage(null),
  voice: stage(null),
  liveText: stage(380),
  subtitleDelay: stage(1500),
  voiceDelay: stage(null),
  audioBufferMs: 0,
  waitingRecognition: 1,
  waitingTranslation: 2,
  waitingVoice: 0,
  droppedLines: 4,
  droppedVoices: 0,
  cpuPercent: 23.4,
  memoryMb: 1800,
  network: "not_needed",
};

it("starts, says that the first start takes a while, and can be cancelled", async () => {
  const { user, backend } = await openPage({
    commands: { start_session: () => new Promise(() => {}), stop_session: () => exampleStatus("idle") },
  });
  await waitFor(() =>
    expect(session()).toHaveTextContent(
      "ReadyWill listen to everything this computer plays. Everything stays on this computer.",
    ),
  );
  await user.click(button("Start translating"));
  expect(session()).toHaveTextContent("The first start can take about ten seconds");
  await act(() => backend.emit({ type: "status", status: exampleStatus("starting", { detail: "Loading the speech model" }) }));
  expect(session()).toHaveTextContent("Loading the speech model");
  vi.advanceTimersByTime(1000);
  await user.click(button("Cancel"));
  expect(backend.argsOf("stop_session")).toHaveLength(1);
  await waitFor(() => expect(button("Start translating")).toBeEnabled());
});

it("does what the first click of a double click says, and not its opposite as well", async () => {
  const { user, backend } = await openPage({
    state: { status: exampleStatus("listening"), segments: [exampleLine()] },
    commands: { stop_session: () => exampleStatus("idle"), start_session: () => new Promise(() => {}) },
  });
  await user.dblClick(button("Stop"));
  expect(button("Start translating")).toBeEnabled();
  expect(backend.argsOf("start_session")).toEqual([]);

  vi.advanceTimersByTime(1000);
  await user.dblClick(button("Start translating"));
  expect(button("Cancel")).toBeEnabled();
  expect(backend.argsOf("stop_session")).toHaveLength(1);
});

it("says what it listens to and which services get the sound and the text", async () => {
  const status = exampleStatus("listening", { recognition: cloud("Deepgram"), translation: cloud("OpenAI") });
  const { user, backend } = await openPage({ state: { status }, commands: { stop_session: () => exampleStatus("idle") } });
  expect(session()).toHaveTextContent("Listening to All applications");
  expect(session()).toHaveTextContent("The sound goes to Deepgram, the text goes to OpenAI.");
  await user.click(button("Stop"));
  expect(backend.argsOf("stop_session")).toHaveLength(1);
});

it("names a cloud service already before the start", async () => {
  const setup = readySetup();
  setup.translation.provider = cloud("OpenAI");
  // The voice is switched off, so its service gets nothing.
  setup.speech.provider = cloud("ElevenLabs");
  await openPage({ commands: { setup_status: () => setup } });
  await waitFor(() => expect(session()).toHaveTextContent("The text goes to OpenAI."));
  expect(session()).not.toHaveTextContent("ElevenLabs");
});

it("shows in the place of the dialogue what is missing before the first start", async () => {
  const setup = readySetup();
  setup.recognition = {
    ...setup.recognition,
    ready: false,
    problem: appError("model_not_installed", "The speech model is not installed."),
    missingModels: ["cohere"],
  };
  setup.translation = { ...setup.translation, ready: false, problem: appError("missing_api_key", "OpenAI has no API key.") };
  await openPage({ commands: { setup_status: () => setup } });
  await waitFor(() => expect(button("Start translating")).toBeDisabled());
  expect(session()).toHaveTextContent("Something is still missing for recognition and translation. See below.");
  const needs = screen.getByRole("region", { name: "Before you can start" });
  expect(needs).toHaveTextContent("OpenAI has no API key.");
  expect(needs).not.toHaveTextContent("The speech model is not installed.");
});

it("keeps the start available when only the check of the setup failed", async () => {
  const setup = vi.fn(() => {
    throw appError("internal", "The setup could not be checked.");
  });
  const { user } = await openPage({ commands: { setup_status: setup } });
  expect(await screen.findByText("The setup could not be checked.")).toBeVisible();
  expect(button("Start translating")).toBeEnabled();
  const before = setup.mock.calls.length;
  await user.click(button("Try again"));
  expect(setup.mock.calls.length).toBeGreaterThan(before);
});

it("keeps the dialogue after an error, explains it, and starts again from there", async () => {
  const error = appError("audio_device_lost", "The playback device disappeared.", "Connect it again.");
  const { user, backend } = await openPage({
    state: { status: exampleStatus("failed", { error }), segments: [exampleLine()] },
    commands: { start_session: () => exampleStatus("listening") },
  });
  expect(session()).toHaveTextContent("Stopped by a problem");
  expect(screen.getByText("The playback device disappeared.")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Last session" })).toBeVisible();
  expect(screen.getByText("What are you doing here?")).toBeVisible();
  await user.click(button("Try again"));
  expect(backend.argsOf("start_session")).toHaveLength(1);
});

it("explains what still works without the internet", async () => {
  await openPage({ state: { status: exampleStatus("listening", { offline: true, translation: cloud("OpenAI") }) } });
  expect(screen.getByText("No internet connection.").closest("div")).toHaveTextContent(
    "OpenAI cannot be reached. You still see the original, and LINGUA tries again by itself.",
  );
});

it("says when everybody speaks the language of the user, and translates into another one with one click", async () => {
  const segments = [1, 2, 3].map((sequence) =>
    exampleLine({ id: `${sequence}`, sequence, sourceLanguage: "vi", translationStatus: "skipped" }),
  );
  const { user } = await openPage({ state: { status: exampleStatus("listening"), segments } });
  expect(screen.getByText("This is already Vietnamese.")).toBeVisible();
  await user.click(button("Translate to English"));
  expect(screen.queryByText("This is already Vietnamese.")).not.toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: /^Translate into/ })).toHaveTextContent("English");
});

it("offers search and export only when there is a dialogue", async () => {
  const { backend } = await openPage({ state: { status: exampleStatus("listening") } });
  expect(screen.getByText("Waiting for speech")).toBeVisible();
  expect(screen.queryByRole("search")).not.toBeInTheDocument();
  await act(() => backend.emit({ type: "segment", segment: exampleLine() }));
  expect(screen.getByRole("search")).toBeVisible();
  expect(button("Export")).toBeEnabled();
});

it("goes from the timeline to a line of the transcript", async () => {
  const segments = [1, 2, 3].map((sequence) =>
    exampleLine({ id: `${sequence}`, sequence, startMs: sequence * 20_000, endMs: sequence * 20_000 + 2000 }),
  );
  await openPage({ state: { status: exampleStatus("idle"), segments } });
  const timeline = screen.getByRole("img", { name: "Timeline from 0:00 to 3:00, 3 lines" });
  // One pixel for each second.
  timeline.getBoundingClientRect = () => new DOMRect(0, 0, 180, 28);
  fireEvent.click(timeline, { clientX: 41 });
  expect(document.activeElement).toHaveAttribute("data-line", "2");
});

it("shows a dash until something is measured, and marks lines that were given up", async () => {
  const { backend } = await openPage({ state: { status: exampleStatus("listening") } });
  expect(performance()).toHaveTextContent("Recognition–");
  expect(performance()).toHaveTextContent("Waiting–");
  await act(() => backend.emit({ type: "metrics", metrics }));
  expect(performance()).toHaveTextContent("Recognition335 ms");
  expect(performance()).toHaveTextContent("Translation–");
  expect(performance()).toHaveTextContent("Waiting3Skipped4Processor23%Memory1.8 GBInternetNot needed");
  // After the session a processor that nobody uses says nothing.
  await act(() => backend.emit({ type: "status", status: exampleStatus("idle") }));
  expect(performance()).toHaveTextContent("Recognition335 ms");
  expect(performance()).not.toHaveTextContent("Processor");
  // The numbers belong to a session that the user can delete.
  act(() => forgetSession(null));
  expect(screen.queryByLabelText("Performance")).not.toBeInTheDocument();
});

const NOTHING = { originalSubtitles: false, translatedSubtitles: false, voice: false };
const [LIVE, SUBTITLE, VOICE] = ["Live text380 ms", "Subtitle delay1.5 s", "Voice delay–"];
it.each<[string, Partial<EngineStatus>, string[], boolean?]>([
  ["both subtitles", {}, [LIVE, SUBTITLE]],
  ["the translated subtitles", { features: { ...NOTHING, translatedSubtitles: true } }, [LIVE, SUBTITLE]],
  // Only the delay of a translation is measured.
  ["the original subtitles", { features: { ...NOTHING, originalSubtitles: true } }, [LIVE]],
  ["the voice alone", { features: { ...NOTHING, voice: true } }, [VOICE]],
  ["a service that gets only whole lines", { recognition: cloud("Deepgram") }, [SUBTITLE]],
  ["whole lines on request", {}, [SUBTITLE], false],
])("shows the delays that can be measured with %s", async (_, change, expected, livePreview = true) => {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  settings.recognition.livePreview = livePreview;
  const { backend } = await openPage({ state: { settings, status: exampleStatus("listening", change) } });
  await act(() => backend.emit({ type: "metrics", metrics }));
  const items = Array.from(performance().querySelectorAll("div[title]"), (item) => item.textContent ?? "");
  expect(items.filter((item) => /^Live text|delay/.test(item))).toEqual(expected);
});

it("explains the delay of live text, also after the session", async () => {
  const { backend } = await openPage({ state: { status: exampleStatus("listening") } });
  const item = () => within(performance()).getByTitle(/^From a spoken word to its text\./);
  expect(item()).toHaveTextContent("Live text–");
  await act(() => backend.emit({ type: "metrics", metrics }));
  await act(() => backend.emit({ type: "status", status: exampleStatus("idle") }));
  expect(item()).toHaveTextContent("Live text380 ms");
  expect(item().title).toBe(
    "From a spoken word to its text. Average 380 ms, last 380 ms. The slowest 5% took 380 ms or longer.",
  );
});

it("says nothing about live text after a session with a cloud service", async () => {
  const setup = readySetup();
  setup.recognition.provider = cloud("Deepgram");
  const { backend } = await openPage({
    state: { status: exampleStatus("listening", { recognition: cloud("Deepgram") }) },
    commands: { setup_status: () => setup },
  });
  await act(() => backend.emit({ type: "metrics", metrics: { ...metrics, liveText: stage(null) } }));
  // From now on only the last check knows the service.
  await waitFor(() => expect(getBackend().setup.status).not.toBeNull());
  await act(() => backend.emit({ type: "status", status: exampleStatus("idle") }));
  expect(performance()).toHaveTextContent("Recognition335 ms");
  expect(performance()).not.toHaveTextContent("Live text");
});

it("forgets a deleted session also while the next one is still loading", async () => {
  await openPage({ state: { status: exampleStatus("starting", { sessionId: null }), segments: [exampleLine()] } });
  expect(getBackend().lineIds).toHaveLength(1);
  act(() => forgetSession("s1"));
  expect(getBackend().lineIds).toHaveLength(0);
});

it("does not call a time the slowest when single lines took longer", async () => {
  const { backend } = await openPage({ state: { status: exampleStatus("listening") } });
  const recognition = { lastMs: 3200, averageMs: 700, p95Ms: 1400, samples: 60 };
  await act(() => backend.emit({ type: "metrics", metrics: { ...metrics, recognition } }));
  expect(within(performance()).getByTitle(/^Time to understand a line/)).toHaveAttribute(
    "title",
    "Time to understand a line. Average 700 ms, last 3.2 s. The slowest 5% took 1.4 s or longer.",
  );
});

it("shows by itself that a voice is made and that it is heard", async () => {
  const features = { ...exampleStatus("listening").features, voice: true };
  const { backend } = await openPage({ state: { status: { ...exampleStatus("listening"), features } } });
  const quiet = { hearingSpeech: false, transcribing: 0, translating: 0, generatingVoice: 0, playingVoice: false };
  await act(() => backend.emit({ type: "activity", activity: { ...quiet, generatingVoice: 1 } }));
  expect(performance()).toHaveTextContent(/Voice– working.*Playing(?! working)/);
  await act(() => backend.emit({ type: "activity", activity: { ...quiet, playingVoice: true } }));
  expect(performance()).toHaveTextContent(/Voice–(?! working).*Playing working/);
  // Nobody speaks after the session, and without a voice there is nothing to hear.
  await act(() => backend.emit({ type: "status", status: { ...exampleStatus("idle"), features } }));
  expect(screen.queryByText("Playing")).not.toBeInTheDocument();
});

it("has no numbers before the first session", async () => {
  await openPage();
  expect(screen.queryByLabelText("Performance")).not.toBeInTheDocument();
});

it("folds the sidebar with the keyboard, and the mode moves into the toolbar", async () => {
  const { user } = await openPage();
  const toolbar = screen.getByRole("group", { name: "Translation" });
  expect(screen.getByRole("complementary", { name: "Session controls" })).toBeVisible();
  expect(within(toolbar).queryByRole("radiogroup", { name: "Mode" })).not.toBeInTheDocument();
  button("Hide the controls").focus();
  await user.keyboard("{Enter}");
  expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
  expect(within(toolbar).getByText("Both")).toBeVisible();
  expect(button("Show the controls")).toHaveFocus();
});

it("starts folded in a small window, where a choice for a large one does not count", async () => {
  vi.spyOn(window, "matchMedia").mockImplementation((media) => ({
    matches: media.includes("max-width"),
    media,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  }));
  await openPage();
  expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
  expect(button("Show the controls")).toBeVisible();
});

it("switches the voice on in the sidebar, next to the note about AI voices", async () => {
  const { user } = await openPage();
  await user.click(screen.getByRole("button", { name: /^Voice/ }));
  expect(screen.getByText(/generated by AI/)).toBeVisible();
  await user.click(button("Switch voice on"));
  await waitFor(() => expect(getBackend().settings.features.voice).toBe(true));
});

it("keeps the note about AI voices while the sidebar is folded", async () => {
  const { user } = await openPage({ state: { settings: withVoice() } });
  await user.click(button("Hide the controls"));
  expect(screen.getByText(/generated by AI/)).toBeVisible();
});

const level = (peak: number) => ({ peak, rms: peak, speech: peak > 0, bars: [peak] });

it("notices silence and lost sound, and that the sound is back", async () => {
  const { backend } = await openPage({ state: { status: exampleStatus("listening") } });
  let now = Date.now();
  vi.spyOn(Date, "now").mockImplementation(() => now);
  await act(() => backend.emitLevels(level(0.3)));
  now += 7000;
  await act(() => backend.emitLevels(level(0)));
  expect(await screen.findByText("No sound yet")).toBeVisible();
  expect(session()).toHaveTextContent("No sound right now");
  now += 5000;
  expect(await screen.findByText("No sound data arrives from Windows.")).toBeVisible();
  await act(() => backend.emitLevels(level(0.3)));
  expect(screen.queryByText("No sound data arrives from Windows.")).not.toBeInTheDocument();
  expect(session()).not.toHaveTextContent("No sound right now");
});

it("shows the way back to a hidden subtitle window", async () => {
  const settings = defaultSettings();
  settings.overlay.visible = false;
  await openPage({ state: { settings, status: exampleStatus("listening") } });
  expect(screen.getByText("The subtitle window is hidden.")).toBeVisible();
  expect(button("Show it")).toBeEnabled();
});
