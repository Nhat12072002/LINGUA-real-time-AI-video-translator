import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { toast } from "sonner";
import { startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Settings } from "@/types";
import { getBackend } from "./backend";
import { resetSettings, settingsSaved, updateSection, updateSettings, useSection } from "./settings";
import { disconnect } from "./start";

afterEach(disconnect);

const fontSize = () => getBackend().settings.subtitles.fontSize;

it("shows a change at once and saves only the changed section", async () => {
  const backend = await startApp();
  const result = updateSection("subtitles", { fontSize: 40 });
  expect(fontSize()).toBe(40);
  expect(await result).toBe(true);
  expect(backend.argsOf("update_settings")).toEqual([
    { patch: { subtitles: { ...defaultSettings().subtitles, fontSize: 40 } } },
  ]);
});

it("takes a change back and tells the user when saving fails", async () => {
  const error = vi.spyOn(toast, "error");
  await startApp({
    commands: {
      update_settings: () => {
        throw appError("database", "The settings could not be saved.", "Check the free disk space.");
      },
    },
  });
  const result = updateSection("subtitles", { fontSize: 40 });
  expect(fontSize()).toBe(40);
  expect(await result).toBe(false);
  expect(fontSize()).toBe(defaultSettings().subtitles.fontSize);
  expect(error).toHaveBeenCalledWith(
    "The settings could not be saved.",
    expect.objectContaining({ description: "Check the free disk space." }),
  );
});

it("combines fast changes into few saves and ends with the last one", async () => {
  // The first save takes until all changes are made, however fast the computer is.
  let finishFirst: () => void = () => {};
  const first = new Promise<void>((resolve) => (finishFirst = resolve));
  const backend = await startApp({
    commands: { update_settings: ({ patch }) => first.then(() => Object.assign(defaultSettings(), patch)) },
  });
  const calls = () => backend.argsOf("update_settings");
  void updateSection("subtitles", { fontSize: 20 });
  await vi.waitFor(() => expect(calls()).toHaveLength(1));
  for (let size = 21; size <= 60; size += 1) void updateSection("subtitles", { fontSize: size });
  void updateSection("audio", { duckLevel: 0.5 });
  finishFirst();
  await settingsSaved();
  expect(calls()).toHaveLength(2);
  expect(calls().at(-1)).toMatchObject({ patch: { subtitles: { fontSize: 60 }, audio: { duckLevel: 0.5 } } });
  expect(fontSize()).toBe(60);
});

it("keeps a change that is still being saved when the backend reports other settings", async () => {
  let answer: (settings: Settings) => void = () => {};
  const { emit } = await startApp({
    commands: { update_settings: () => new Promise<Settings>((resolve) => (answer = resolve)) },
  });
  const result = updateSection("subtitles", { fontSize: 40 });
  await vi.waitFor(() => expect(answer).not.toHaveLength(0));
  // A keyboard shortcut switched the voice on meanwhile.
  const outside = defaultSettings();
  outside.features.voice = true;
  await emit({ type: "settings", settings: outside });
  expect(fontSize()).toBe(40);
  // The answer was written before the shortcut and must not switch the voice off again.
  const old = defaultSettings();
  old.subtitles.fontSize = 40;
  answer(old);
  await result;
  expect(getBackend().settings.features.voice).toBe(true);
  expect(fontSize()).toBe(40);
});

it("ignores sections without a value", async () => {
  await startApp();
  const before = getBackend().settings;
  await updateSettings({ audio: undefined, privacy: { ...before.privacy, localOnly: true } });
  expect(getBackend().settings.audio).toEqual(before.audio);
  expect(getBackend().settings.privacy.localOnly).toBe(true);
});

it("replaces a list as a whole", async () => {
  await startApp();
  await updateSection("shortcuts", [{ action: "cycle_mode", keys: "F9" }]);
  expect(getBackend().settings.shortcuts).toEqual([{ action: "cycle_mode", keys: "F9" }]);
});

it("resets after the last change is saved", async () => {
  const order: string[] = [];
  await startApp({
    commands: {
      update_settings: () => {
        order.push("update");
        return defaultSettings();
      },
      reset_settings: () => {
        order.push("reset");
        return defaultSettings();
      },
    },
  });
  void updateSection("subtitles", { fontSize: 40 });
  expect(await resetSettings()).toBe(true);
  expect(order).toEqual(["update", "reset"]);
  expect(fontSize()).toBe(defaultSettings().subtitles.fontSize);
});

it("gives a component the value and a setter that stays the same", async () => {
  await startApp();
  const { result } = renderHook(() => useSection("general"));
  const [, setter] = result.current;
  await act(() => setter({ theme: "light" }));
  expect(result.current[0].theme).toBe("light");
  expect(result.current[1]).toBe(setter);
});
