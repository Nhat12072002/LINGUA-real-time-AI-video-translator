import { expect, it, vi } from "vitest";
import { onAppEvent } from "@/lib/events";
import { ipc } from "@/lib/ipc";
import { appError, defaultSettings, mockBackend } from "./backend";

it("passes arguments and results through", async () => {
  const backend = mockBackend({ update_settings: () => defaultSettings() });
  const settings = await ipc.updateSettings({ general: defaultSettings().general });
  expect(settings.translation.targetLanguage).toBe("vi");
  expect(backend.argsOf("update_settings")).toEqual([{ patch: { general: defaultSettings().general } }]);
});

it("turns every failure into an AppError", async () => {
  mockBackend({
    start_session: () => {
      throw appError("no_audio_device", "No playback device was found.");
    },
    stop_session: () => {
      throw new Error("boom");
    },
  });
  await expect(ipc.startSession()).rejects.toMatchObject({ code: "no_audio_device" });
  await expect(ipc.stopSession()).rejects.toMatchObject({ code: "internal", message: "Something went wrong. boom" });
});

it("delivers events until the listener is removed", async () => {
  const backend = mockBackend({});
  const seen = vi.fn();
  const stop = onAppEvent(seen);
  await vi.waitFor(async () => {
    await backend.emit({ type: "segment_removed", segmentId: "a" });
    expect(seen).toHaveBeenLastCalledWith({ type: "segment_removed", segmentId: "a" });
  });
  stop();
  await vi.waitFor(async () => {
    seen.mockClear();
    await backend.emit({ type: "segment_removed", segmentId: "b" });
    expect(seen).not.toHaveBeenCalled();
  });
});
