import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { toast } from "sonner";
import { exampleStatus, startApp } from "@/test/app";
import { appError } from "@/test/backend";
import { getBackend } from "./backend";
import { startSession, stopSession, useElapsed, useSession } from "./session";
import { updateSection } from "./settings";
import { disconnect } from "./start";

afterEach(() => {
  disconnect();
  vi.useRealTimers();
});

const state = () => getBackend().status.state;

it("shows the start at once and follows the backend", async () => {
  vi.useFakeTimers({ toFake: ["performance"] });
  await startApp({
    commands: { start_session: () => exampleStatus("listening"), stop_session: () => exampleStatus("idle") },
  });
  const { result } = renderHook(useSession);
  await act(async () => {
    const started = result.current.start();
    expect(state()).toBe("starting");
    await started;
  });
  expect(result.current).toMatchObject({ running: true, active: true, starting: false });
  vi.advanceTimersByTime(500);
  await act(() => result.current.stop());
  expect(result.current).toMatchObject({ running: false, active: false });
});

it("takes a press in the first moment after a change for one that meant the state before", async () => {
  vi.useFakeTimers({ toFake: ["performance"] });
  const backend = await startApp({ commands: { start_session: () => new Promise(() => {}), stop_session: () => exampleStatus("idle") } });
  void startSession();
  expect(await stopSession()).toBe(false);
  vi.advanceTimersByTime(499);
  expect(await stopSession()).toBe(false);
  expect(state()).toBe("starting");
  vi.advanceTimersByTime(1);
  expect(await stopSession()).toBe(true);
  expect(await startSession()).toBe(false);
  expect(state()).toBe("idle");
  expect(backend.argsOf("start_session")).toHaveLength(1);
});

it("saves settings before it starts, so that the session uses them", async () => {
  const backend = await startApp({ commands: { start_session: () => exampleStatus("listening") } });
  void updateSection("translation", { targetLanguage: "ja" });
  await startSession();
  const commands = backend.calls.map((call) => call.command).filter((name) => !name.startsWith("plugin:"));
  expect(commands.indexOf("update_settings")).toBeLessThan(commands.indexOf("start_session"));
});

it("returns to the state before when the start fails, and offers the solution", async () => {
  const error = vi.spyOn(toast, "error");
  await startApp({
    commands: {
      start_session: () => {
        throw appError("model_not_installed", "The speech model is not installed.", "Download it in the setup.");
      },
    },
  });
  expect(await startSession()).toBe(false);
  expect(state()).toBe("idle");
  expect(error).toHaveBeenCalledExactlyOnceWith(
    "The speech model is not installed.",
    expect.objectContaining({ action: expect.objectContaining({ label: "Open setup" }) }),
  );
});

it("trusts an event more than the answer of the command", async () => {
  const backend = await startApp({
    commands: {
      start_session: async () => {
        await backend.emit({ type: "status", status: exampleStatus("listening") });
        return exampleStatus("starting");
      },
    },
  });
  await startSession();
  expect(state()).toBe("listening");
});

it("never hangs in a state that the backend has given up", async () => {
  vi.spyOn(toast, "error");
  const backend = await startApp({
    commands: {
      start_session: async () => {
        await backend.emit({ type: "status", status: exampleStatus("starting") });
        throw appError("capture_blocked", "Windows did not allow the capture.");
      },
    },
  });
  await startSession();
  expect(state()).toBe("idle");
});

it("still shows that it listens when stopping fails", async () => {
  vi.spyOn(toast, "error");
  await startApp({
    state: { status: exampleStatus("listening") },
    commands: {
      stop_session: () => {
        throw appError("internal", "The session did not stop.");
      },
    },
  });
  vi.spyOn(console, "error").mockImplementation(() => {});
  expect(await stopSession()).toBe(false);
  expect(state()).toBe("listening");
});

it("reports a session that breaks down on its own, but not a cancelled start", async () => {
  const error = vi.spyOn(toast, "error");
  const backend = await startApp({
    state: { status: exampleStatus("listening") },
    commands: {
      start_session: () => {
        throw appError("cancelled", "Cancelled.");
      },
    },
  });
  const lost = appError("audio_device_lost", "The playback device disappeared.");
  await backend.emit({ type: "status", status: exampleStatus("failed", { error: lost }) });
  expect(error).toHaveBeenCalledTimes(1);
  await startSession();
  expect(error).toHaveBeenCalledTimes(1);
});

it("counts the seconds since the start", async () => {
  await startApp({ state: { status: exampleStatus("listening") } });
  vi.useFakeTimers({ now: Number(getBackend().status.startedAt) + 3_400 });
  const { result } = renderHook(useElapsed);
  expect(Math.floor(result.current / 1000)).toBe(3);
  act(() => vi.advanceTimersByTime(600));
  expect(Math.floor(result.current / 1000)).toBe(4);
  act(() => vi.advanceTimersByTime(60_000));
  expect(Math.floor(result.current / 1000)).toBe(64);
});
