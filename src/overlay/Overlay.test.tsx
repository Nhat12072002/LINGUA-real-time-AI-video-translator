import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { appError, defaultSettings, emptyBootstrap, mockBackend } from "@/test/backend";
import type { AppError, AppEvent, Bootstrap, EngineState, OverlaySettings, Settings } from "@/types";
import { Overlay } from "./Overlay";
import { segment, speaking, translated, writing } from "./testSegment";
import { ENDING_MS, FAILURE_MS } from "./useOverlay";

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
  const lost = appError("audio_device_lost", "The playback device disappeared.", "Connect it again.");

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

describe("the window", () => {
  const command = { drag: "plugin:window|start_dragging", resize: "plugin:window|start_resize_dragging" };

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

  it("locks, unlocks and hides", async () => {
    const { overlay, argsOf, send } = await open({}, { set_overlay_locked: () => null, hide_overlay: () => null });
    fireEvent.pointerMove(overlay);
    fireEvent.click(button("Hide subtitles") as Element);
    fireEvent.click(button("Lock position") as Element);
    expect(argsOf("hide_overlay")).toHaveLength(1);
    await send({ type: "settings", settings: withOverlay({ locked: true }) });
    expect(button("Lock position")).toBeNull();
    expect(overlay.querySelector("[data-edge]")).toBeNull();
    fireEvent.pointerDown(overlay, { button: 0 });
    expect(argsOf(command.drag)).toEqual([]);
    fireEvent.click(button("Unlock position") as Element);
    expect(argsOf("set_overlay_locked")).toEqual([{ locked: true }, { locked: false }]);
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
