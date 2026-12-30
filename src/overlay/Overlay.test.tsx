import { emit } from "@tauri-apps/api/event";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setWords } from "@/i18n";
import { setBackendTexts } from "@/i18n/backend";
import { appError, defaultSettings, emptyBootstrap, mockBackend } from "@/test/backend";
import type {
  AppError,
  AppEvent,
  Bootstrap,
  EngineState,
  OverlaySettings,
  Settings,
  SpeakerProfile,
  TranscriptSegment,
} from "@/types";
import { Overlay } from "./Overlay";
import { segment, speaking, translated, writing } from "./testSegment";
import { ENDING_MS, FAILURE_MS, GOODBYE_MS } from "./useOverlay";

// The overlay stops listening a moment after it is gone. The stand-in for the backend has to live that long.
afterEach(async () => {
  cleanup();
  await new Promise((resolve) => setTimeout(resolve));
});

const withOverlay = (change: Partial<OverlaySettings>): Settings => {
  const settings = defaultSettings();
  return { ...settings, overlay: { ...settings.overlay, ...change } };
};

const status = (state: EngineState, sessionId: string | null, error: AppError | null = null): AppEvent => ({
  type: "status",
  status: { ...emptyBootstrap().status, state, sessionId, error },
});

/** Opens the overlay and waits for its first frame. */
async function open(bootstrap: Partial<Bootstrap> = {}, handlers: Parameters<typeof mockBackend>[0] = {}) {
  const backend = mockBackend({ bootstrap: () => emptyBootstrap(bootstrap), ...handlers }, "overlay");
  render(<Overlay />);
  const overlay = await screen.findByTestId("overlay");
  return { ...backend, overlay, send: (event: AppEvent) => act(() => backend.emit(event)) };
}

const running = (): Partial<Bootstrap> => ({
  status: { ...emptyBootstrap().status, state: "listening", sessionId: "session" },
});

const texts = () => [...document.querySelectorAll("[data-text]")].map((element) => element.textContent);
const button = (name: string) => screen.queryByRole("button", { name });
/** What the window says after a press on the button that hides it. */
const goodbye = () => screen.queryByText(/^Subtitles are hidden/);
const lost = appError("audio_device_lost", "The playback device disappeared.", "Connect it again.");
const drag = "plugin:window|start_dragging";

describe("the subtitles", () => {
  it("shows a sample until a session starts", async () => {
    const { send } = await open();
    expect(texts()).toEqual(["Phụ đề sẽ hiện ở đây", "Subtitles will appear here"]);
    await send(status("listening", "session"));
    expect(texts()).toEqual([]);
  });

  it("shows where a locked window is, too", async () => {
    await open({ settings: withOverlay({ locked: true, clickThrough: true }) });
    expect(texts()).toEqual(["Phụ đề sẽ hiện ở đây", "Subtitles will appear here"]);
  });

  it("shows no sample when all subtitles are switched off", async () => {
    const features = { originalSubtitles: false, translatedSubtitles: false, voice: true };
    await open({ settings: { ...defaultSettings(), features } });
    expect(texts()).toEqual([]);
  });

  it("follows the events of a session", async () => {
    const { send } = await open(running());
    await send({ type: "segment", segment: speaking(1, "What are") });
    expect(texts()).toEqual(["What are"]);
    await send({ type: "segment", segment: translated(1) });
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    await send({ type: "segment_removed", segmentId: "line-1" });
    expect(texts()).toEqual([]);
  });

  it("lets a translation grow", async () => {
    const { send } = await open(running());
    await send({ type: "segment", segment: segment(1) });
    await send({ type: "segment", segment: writing(1, "Bản") });
    await send({ type: "segment", segment: writing(1, "Bản dịch", 3) });
    expect(texts()).toEqual(["Bản dịch", "Original 1"]);
    await send({ type: "segment", segment: translated(1, { revision: 4 }) });
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
  });

  it("starts a new session with an empty screen", async () => {
    const { send } = await open(running());
    await send({ type: "segment", segment: translated(1) });
    await send(status("listening", "next"));
    expect(texts()).toEqual([]);
    await send({ type: "segment", segment: translated(1, { id: "late", sequence: 2 }) });
    expect(texts()).toEqual([]);
  });

  it("does not show old lines again when it opens in the middle of a session", async () => {
    const now = Date.now();
    await open({
      ...running(),
      segments: [translated(1, { updatedAt: now - 60_000 }), translated(2, { updatedAt: now - 100 })],
    });
    expect(texts()).toEqual(["Bản dịch 2", "Original 2"]);
  });

  it("keeps what happens while it waits for its first state", async () => {
    let answer: (state: Bootstrap) => void = () => {};
    const backend = mockBackend(
      { bootstrap: () => new Promise<Bootstrap>((resolve) => (answer = resolve)) },
      "overlay",
    );
    render(<Overlay />);
    await waitFor(() => expect(backend.argsOf("bootstrap")).toHaveLength(1));
    await act(() => backend.emit({ type: "segment", segment: translated(1) }));
    await act(() => backend.emit({ type: "segment_removed", segmentId: "line-2" }));
    await act(() => backend.emit({ type: "segment", segment: speaking(3, "And then") }));
    await act(async () => answer(emptyBootstrap({ ...running(), segments: [segment(1), speaking(2, "Hm")] })));
    expect(texts()).toEqual(["Bản dịch 1", "Original 1", "And then"]);
  });

  it("stays invisible and logs the reason when the backend does not answer", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const error = appError("internal", "No answer.");
    mockBackend({
      bootstrap: () => {
        throw error;
      },
    });
    const { container } = render(<Overlay />);
    await waitFor(() => expect(log).toHaveBeenCalledWith(expect.any(String), error));
    expect(container).toBeEmptyDOMElement();
  });

  it("removes a line on time without an event", async () => {
    const { send } = await open(running());
    vi.useFakeTimers();
    try {
      await send({ type: "segment", segment: translated(1) });
      act(() => vi.advanceTimersByTime(4900));
      expect(texts()).toHaveLength(2);
      act(() => vi.advanceTimersByTime(200));
      expect(texts()).toEqual([]);
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("another display language", () => {
  afterEach(() => setWords("en", {}));

  it("counts for people without a name, also for a line that is on the screen already", async () => {
    const settings = defaultSettings();
    settings.subtitles.showSpeakers = true;
    const speakers = [{ id: "a", number: 2, name: null }] as SpeakerProfile[];
    const { send } = await open({ ...running(), settings, speakers });
    await send({ type: "segment", segment: translated(1, { speakerId: "a" }) });
    expect(screen.getByText("Speaker 2")).toBeInTheDocument();
    act(() => setWords("vi", { "Speaker {number}": "Người nói {number}" }));
    expect(screen.getByText("Người nói 2")).toBeInTheDocument();
  });

  it("counts for a language that the reason of a failure names", async () => {
    const words = { "{name} does not understand {language}.": "{name} versteht kein {language}." };
    act(() => {
      setBackendTexts(Object.keys(words), words);
      setWords("de", words);
    });
    const settings = defaultSettings();
    settings.general.interfaceLanguage = "de";
    const languages = [{ code: "th", name: "Thai", nativeName: "ไทย" }] as Bootstrap["languages"];
    const { send } = await open({ ...running(), settings, languages });
    await send(status("failed", null, appError("unsupported_language", "Nano does not understand Thai.")));
    expect(screen.getByRole("alert")).toHaveTextContent("Nano versteht kein Thailändisch.");
  });
});

describe("how long a line is on the screen", () => {
  type Scene = [second: number, event: AppEvent];
  const says = (second: number, line: TranscriptSegment): Scene => [second, { type: "segment", segment: line }];
  const gone = (second: number, segmentId: string): Scene => [second, { type: "segment_removed", segmentId }];

  const first = [says(0, speaking(1, "Original 1")), says(2, segment(1)), says(3, translated(1))];
  const second = [says(30, speaking(2, "Original 2")), says(32, segment(2)), says(33, translated(2))];
  const untranslated = second.slice(0, 2);
  const noise = (second: number) => [says(second, speaking(2, "Original 2")), gone(second + 1, "line-2")];

  const original = { originalSubtitles: true, translatedSubtitles: false };
  const translation = { originalSubtitles: false, translatedSubtitles: true };
  const both = { originalSubtitles: true, translatedSubtitles: true };

  /** Plays the dialogue with a pause of half a minute. Tells from which second to which each line was there. */
  async function watch(languages: typeof both, delay: number, scenes: Scene[]) {
    const { subtitles, features, ...settings } = defaultSettings();
    const { send } = await open({
      ...running(),
      settings: {
        ...settings,
        subtitles: { ...subtitles, holdMs: 5000, delayMs: delay * 1000 },
        features: { ...features, ...languages },
      },
    });
    const seen: string[] = [];
    let before: string[] = [];
    vi.useFakeTimers();
    try {
      for (let now = 0; now <= 45; now += 1) {
        for (const [when, event] of scenes) if (when === now) await send(event);
        const lines = ["1", "2"].filter((number) => texts().some((text) => text?.endsWith(number)));
        for (const line of lines) if (!before.includes(line)) seen.push(`${line} from ${now}`);
        for (const line of before) if (!lines.includes(line)) seen.push(`${line} until ${now}`);
        before = lines;
        act(() => vi.advanceTimersByTime(1000));
      }
    } finally {
      vi.useRealTimers();
    }
    return seen;
  }

  it.each([
    ["the original", original, 0, ["1 from 0", "1 until 7", "2 from 30", "2 until 37"]],
    ["the original with a delay", original, 2, ["1 from 2", "1 until 7", "2 from 32", "2 until 37"]],
    ["the translation", translation, 0, ["1 from 3", "1 until 8", "2 from 33", "2 until 38"]],
    ["the translation with a delay", translation, 2, ["1 from 5", "1 until 10", "2 from 35", "2 until 40"]],
    ["both languages", both, 0, ["1 from 0", "1 until 8", "2 from 30", "2 until 38"]],
    ["both languages with a delay", both, 2, ["1 from 2", "1 until 8", "2 from 32", "2 until 38"]],
  ])("shows %s once, and not again when somebody speaks after a pause", async (_, languages, delay, expected) => {
    expect(await watch(languages, delay, [...first, ...second])).toEqual(expected);
  });

  it.each([
    ["the original", original, ["1 from 0", "1 until 7", "2 from 30", "2 until 37"]],
    ["the translation", translation, ["1 from 3", "1 until 8"]],
    ["both languages", both, ["1 from 0", "1 until 8", "2 from 30", "2 until 38"]],
  ])("does not wait for ever for a translation when it shows %s", async (_, languages, expected) => {
    expect(await watch(languages, 0, [...first, ...untranslated])).toEqual(expected);
  });

  it.each([
    ["a pause", "the original", original, 30, ["1 from 0", "1 until 7", "2 from 30", "2 until 31"]],
    ["a pause", "the translation", translation, 30, ["1 from 3", "1 until 8"]],
    ["a moment", "the original", original, 5, ["1 from 0", "2 from 5", "1 until 5", "2 until 6"]],
    ["a moment", "the translation", translation, 5, ["1 from 3", "1 until 8"]],
    ["a moment", "both languages", both, 5, ["1 from 0", "2 from 5", "1 until 5", "2 until 6"]],
  ])("does not bring a line back for a noise after %s when it shows %s", async (_, __, languages, second, expected) => {
    expect(await watch(languages, 0, [...first, ...noise(second)])).toEqual(expected);
  });

  it("does not bring a line back when the next translation comes very late, with a delay", async () => {
    const late = [says(9, speaking(2, "Original 2")), says(10, segment(2)), says(20, translated(2))];
    const expected = ["1 from 5", "1 until 16", "2 from 22", "2 until 27"];
    expect(await watch(translation, 2, [...first, ...late])).toEqual(expected);
  });
});

describe("the end of a session", () => {
  /** Lets the time pass in which the window still belongs to the session. */
  async function atTheEnd(check: (send: (event: AppEvent) => Promise<void>) => Promise<void>) {
    const { send } = await open(running());
    vi.useFakeTimers();
    try {
      await check(send);
    } finally {
      vi.useRealTimers();
    }
  }

  it("shows no sample while the window is about to close", () =>
    atTheEnd(async (send) => {
      await send(status("idle", null));
      expect(texts()).toEqual([]);
      act(() => vi.advanceTimersByTime(ENDING_MS - 100));
      expect(texts()).toEqual([]);
      // When the window is opened again later, to arrange it, the sample is what it is for.
      act(() => vi.advanceTimersByTime(200));
      expect(texts()).toEqual(["Phụ đề sẽ hiện ở đây", "Subtitles will appear here"]);
      expect(vi.getTimerCount()).toBe(0);
    }));

  it("keeps the last line for its time", () =>
    atTheEnd(async (send) => {
      await send({ type: "segment", segment: translated(1) });
      await send(status("idle", null));
      expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    }));

  it("says why a session has broken off, for a short time", () =>
    atTheEnd(async (send) => {
      await send({ type: "segment", segment: translated(1) });
      await send(status("failed", null, lost));
      expect(screen.getByRole("alert")).toHaveTextContent("LINGUA has stopped. The playback device disappeared.");
      act(() => vi.advanceTimersByTime(FAILURE_MS - 100));
      expect(screen.getByRole("alert")).toBeVisible();
      act(() => vi.advanceTimersByTime(100));
      expect(screen.queryByRole("alert")).toBeNull();
    }));

  it("forgets the problem as soon as a new session starts", () =>
    atTheEnd(async (send) => {
      await send(status("failed", null, lost));
      await send(status("starting", null));
      expect(screen.queryByRole("alert")).toBeNull();
    }));

  it("does not tell about a session that ended before the window was opened", async () => {
    await open({ status: { ...emptyBootstrap().status, state: "failed", error: lost } });
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("hiding the subtitles", () => {
  afterEach(() => void vi.useRealTimers());

  /** Presses the button with the eye. Without another state a line of a session is on the screen. */
  async function hide(state: Partial<Bootstrap> = {}, handlers: Parameters<typeof mockBackend>[0] = {}) {
    const session = { ...running(), segments: [translated(1, { updatedAt: Date.now() })] };
    const commands = { hide_overlay: () => null, set_overlay_goodbye: () => null, ...handlers };
    const window = await open({ ...session, ...state }, commands);
    vi.useFakeTimers();
    fireEvent.pointerMove(window.overlay);
    fireEvent.click(button("Hide subtitles") as Element, { detail: 1 });
    return { ...window, wait: (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms)) };
  }

  const withKeys = (keys: string): Settings => {
    const { shortcuts, ...settings } = defaultSettings();
    const others = shortcuts.filter(({ action }) => action !== "toggle_overlay");
    return { ...settings, shortcuts: [...others, { action: "toggle_overlay", keys }] };
  };

  it("says that they are hidden before the window goes", async () => {
    const { argsOf, wait } = await hide();
    expect(goodbye()).toHaveTextContent("Subtitles are hidden. Ctrl+Shift+H brings them back.");
    expect(texts()).toEqual([]);
    await wait(GOODBYE_MS - 100);
    expect(argsOf("hide_overlay")).toEqual([]);
    await wait(100);
    expect(argsOf("hide_overlay")).toHaveLength(1);
    await wait(2 * GOODBYE_MS);
    expect(argsOf("hide_overlay")).toHaveLength(1);
  });

  it.each([
    ["the keys that the user has chosen", "Ctrl+Alt+U", "Subtitles are hidden. Ctrl+Alt+U brings them back."],
    ["the place of the switch without keys", "", "Subtitles are hidden. Switch them on again in LINGUA, under Live Translator."],
  ])("names %s", async (_, keys, text) => {
    await hide({ settings: withKeys(keys) });
    expect(goodbye()).toHaveTextContent(text);
  });

  it("goes back at once with Undo, and hides nothing", async () => {
    const { argsOf, wait } = await hide();
    fireEvent.click(button("Undo") as Element, { detail: 1 });
    expect(goodbye()).toBeNull();
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    await wait(2 * GOODBYE_MS);
    expect(argsOf("hide_overlay")).toEqual([]);
  });

  it("does not take the second click of a double click for Undo", async () => {
    const { argsOf, wait } = await hide();
    // In a small window the buttons are close to each other.
    fireEvent.click(button("Undo") as Element, { detail: 2 });
    expect(goodbye()).toBeVisible();
    await wait(GOODBYE_MS);
    expect(argsOf("hide_overlay")).toHaveLength(1);
  });

  it("begins the time again when the mouse moves over the message", async () => {
    const { argsOf, wait } = await hide();
    await wait(GOODBYE_MS - 100);
    fireEvent.pointerMove(goodbye() as Element);
    await wait(GOODBYE_MS - 100);
    expect(button("Undo")).toBeVisible();
    expect(argsOf("hide_overlay")).toEqual([]);
    await wait(100);
    expect(argsOf("hide_overlay")).toHaveLength(1);
  });

  it("takes the shortcut for the way back that it has named", async () => {
    const { argsOf, wait } = await hide();
    expect(argsOf("set_overlay_goodbye")).toEqual([{ goodbye: true }]);
    await act(() => emit("lingua:stay"));
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    expect(argsOf("set_overlay_goodbye")).toEqual([{ goodbye: true }, { goodbye: false }]);
    await wait(2 * GOODBYE_MS);
    expect(argsOf("hide_overlay")).toEqual([]);
  });

  it("shows subtitles again when the window comes back after its time", async () => {
    const { argsOf, send, wait } = await hide();
    await wait(GOODBYE_MS);
    await send({ type: "settings", settings: withOverlay({ visible: false }) });
    await send({ type: "settings", settings: withOverlay({ visible: true }) });
    await send({ type: "segment", segment: translated(2) });
    expect(goodbye()).toBeNull();
    expect(texts()).toEqual(["Bản dịch 2", "Original 2"]);
    expect(argsOf("set_overlay_goodbye")).toEqual([{ goodbye: true }, { goodbye: false }]);
  });

  it("shows the sample again when the window comes back without a session", async () => {
    const { argsOf, wait } = await hide(emptyBootstrap());
    expect(goodbye()).toBeVisible();
    expect(texts()).toEqual([]);
    await wait(GOODBYE_MS);
    // No setting changes then, so nothing else tells the page that the window is gone.
    expect(argsOf("hide_overlay")).toHaveLength(1);
    expect(texts()).toEqual(["Phụ đề sẽ hiện ở đây", "Subtitles will appear here"]);
  });

  it("shows subtitles again when something else has hidden the window before its time", async () => {
    const { argsOf, send, wait } = await hide();
    await send({ type: "settings", settings: withOverlay({ visible: false }) });
    await send({ type: "settings", settings: withOverlay({ visible: true }) });
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    // The time that has begun before must not hide the window once more.
    await wait(2 * GOODBYE_MS);
    expect(argsOf("hide_overlay")).toEqual([]);
  });

  it("shows subtitles again in the next session", async () => {
    const { argsOf, send, wait } = await hide();
    await send(status("idle", null));
    expect(goodbye()).toBeNull();
    // What was hidden does not come back for the last moment of the window.
    expect(texts()).toEqual([]);
    await send(status("listening", "next"));
    await send({ type: "segment", segment: translated(1, { sessionId: "next" }) });
    expect(texts()).toEqual(["Bản dịch 1", "Original 1"]);
    await wait(2 * GOODBYE_MS);
    expect(argsOf("hide_overlay")).toEqual([]);
  });

  it("still says why a session has broken off", async () => {
    const { argsOf, send, wait } = await hide();
    await send(status("failed", null, lost));
    expect(screen.getByRole("alert")).toHaveTextContent("LINGUA has stopped. The playback device disappeared.");
    await wait(GOODBYE_MS);
    expect(screen.getByRole("alert")).toBeVisible();
    expect(argsOf("hide_overlay")).toEqual([]);
  });

  it("shows subtitles again when the window cannot be hidden", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const error = appError("database", "The settings could not be saved.");
    const { send, wait } = await hide({}, {
      hide_overlay: () => {
        throw error;
      },
    });
    await wait(GOODBYE_MS);
    expect(log).toHaveBeenCalledWith("The overlay could not be hidden.", error);
    expect(goodbye()).toBeNull();
    await send({ type: "segment", segment: translated(2) });
    expect(texts()).toEqual(["Bản dịch 2", "Original 2"]);
  });

  it("leaves everything around the message to the film", async () => {
    const { overlay, argsOf } = await hide();
    fireEvent.pointerMove(overlay);
    expect(screen.getAllByRole("button")).toEqual([button("Undo")]);
    expect(overlay.querySelector(".overlay-frame, [data-edge]")).toBeNull();
    fireEvent.pointerDown(overlay, { button: 0 });
    expect(argsOf(drag)).toEqual([]);
  });

  it("offers no Undo that a click-through window could not receive", async () => {
    const { send } = await hide();
    await send({ type: "settings", settings: withOverlay({ locked: true, clickThrough: true }) });
    expect(goodbye()).toBeVisible();
    expect(button("Undo")).toBeNull();
  });
});

describe("the window", () => {
  const command = { drag, resize: "plugin:window|start_resize_dragging" };

  it("shows the tools while the mouse moves over it", async () => {
    const { overlay } = await open();
    expect(button("Lock position")).toBeNull();
    fireEvent.pointerMove(overlay);
    expect(button("Lock position")).toBeVisible();
    fireEvent.pointerLeave(overlay);
    expect(button("Lock position")).toBeNull();
  });

  it("hides the tools when the mouse was left lying on the video", async () => {
    const { overlay } = await open();
    vi.useFakeTimers();
    try {
      fireEvent.pointerMove(overlay);
      act(() => vi.advanceTimersByTime(3000));
      expect(button("Lock position")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("moves and resizes with the mouse", async () => {
    const { overlay, argsOf } = await open();
    fireEvent.pointerDown(overlay, { button: 0 });
    expect(argsOf(command.drag)).toHaveLength(1);
    const corner = overlay.querySelector('[data-edge="SouthEast"]');
    fireEvent.pointerDown(corner as Element, { button: 0 });
    expect(argsOf(command.resize)).toMatchObject([{ value: "SouthEast" }]);
    expect(argsOf(command.drag)).toHaveLength(1);
  });

  it("does not move when a button is pressed", async () => {
    const { overlay, argsOf } = await open();
    fireEvent.pointerMove(overlay);
    fireEvent.pointerDown(button("Larger text") as Element, { button: 0 });
    fireEvent.pointerDown(overlay, { button: 2 });
    expect(argsOf(command.drag)).toEqual([]);
  });

  it("locks and unlocks", async () => {
    const { overlay, argsOf, send } = await open({}, { set_overlay_locked: () => null });
    fireEvent.pointerMove(overlay);
    fireEvent.click(button("Lock position") as Element);
    await send({ type: "settings", settings: withOverlay({ locked: true }) });
    expect(button("Lock position")).toBeNull();
    expect(overlay.querySelector("[data-edge]")).toBeNull();
    fireEvent.pointerDown(overlay, { button: 0 });
    expect(argsOf(command.drag)).toEqual([]);
    fireEvent.click(button("Unlock position") as Element);
    expect(argsOf("set_overlay_locked")).toEqual([{ locked: true }, { locked: false }]);
  });

  it("stays on the screen after a double click on the button that unlocks it", async () => {
    const { overlay, send } = await open(
      { settings: withOverlay({ locked: true }) },
      { set_overlay_locked: () => null },
    );
    fireEvent.pointerMove(overlay);
    fireEvent.click(button("Unlock position") as Element, { detail: 1 });
    await send({ type: "settings", settings: withOverlay({ locked: false }) });
    // This button has taken the place of the other one before the second click.
    fireEvent.click(button("Hide subtitles") as Element, { detail: 2 });
    expect(goodbye()).toBeNull();
  });

  it("offers no button that a click-through window could not receive", async () => {
    const { overlay } = await open({ settings: withOverlay({ locked: true, clickThrough: true }) });
    fireEvent.pointerMove(overlay);
    expect(screen.queryAllByRole("button")).toEqual([]);
  });

  it("changes only the text size, and counts quick clicks", async () => {
    const { overlay, argsOf } = await open({}, {
      update_settings: async ({ patch }) => ({ ...defaultSettings(), ...(patch as Partial<Settings>) }),
    });
    fireEvent.pointerMove(overlay);
    fireEvent.click(button("Larger text") as Element);
    fireEvent.click(button("Larger text") as Element);
    expect(screen.getByLabelText("Text size")).toHaveTextContent("34");
    const { subtitles } = defaultSettings();
    expect(argsOf("update_settings")).toEqual([
      { patch: { subtitles: { ...subtitles, fontSize: 32 } } },
      { patch: { subtitles: { ...subtitles, fontSize: 34 } } },
    ]);
    await act(async () => {});
    expect(screen.getByLabelText("Text size")).toHaveTextContent("34");
  });

  it("takes the text size back when it cannot be saved", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { overlay } = await open({}, {
      update_settings: () => {
        throw appError("database", "The settings could not be saved.");
      },
    });
    fireEvent.pointerMove(overlay);
    fireEvent.click(button("Smaller text") as Element);
    expect(screen.getByLabelText("Text size")).toHaveTextContent("28");
    await waitFor(() => expect(screen.getByLabelText("Text size")).toHaveTextContent("30"));
  });

  it("ignores events that mean nothing to it", async () => {
    const { send } = await open({ ...running(), segments: [segment(1, { updatedAt: Date.now() })] });
    const before = document.body.innerHTML;
    await send({
      type: "activity",
      activity: { hearingSpeech: true, transcribing: 1, translating: 0, generatingVoice: 0, playingVoice: false },
    });
    expect(document.body.innerHTML).toBe(before);
  });
});
