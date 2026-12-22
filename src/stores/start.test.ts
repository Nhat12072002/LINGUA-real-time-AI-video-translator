import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { appError, defaultSettings, emptyBootstrap, mockBackend } from "@/test/backend";
import { exampleLine, exampleStatus, startApp } from "@/test/app";
import type { Bootstrap, EngineStatus } from "@/types";
import { appStore, getBackend } from "./backend";
import { useLine, useLineIds } from "./hooks";
import { routerStore } from "./router";
import { disconnect, start } from "./start";

afterEach(disconnect);

const texts = () => getBackend().lineIds.map((id) => getBackend().lines[id]?.originalText);

it("keeps events that arrive while the first state is loading", async () => {
  let answer: (state: Bootstrap) => void = () => {};
  const backend = mockBackend({
    bootstrap: () => new Promise<Bootstrap>((resolve) => (answer = resolve)),
    setup_status: () => null,
  });
  const started = start();
  await vi.waitFor(() => expect(backend.argsOf("bootstrap")).toHaveLength(1));
  await backend.emit({ type: "segment", segment: exampleLine({ id: "b", sequence: 2, originalText: "during" }) });
  await backend.emit({ type: "segment", segment: exampleLine({ id: "a", sequence: 1, revision: 1, originalText: "old" }) });
  answer(
    emptyBootstrap({
      status: exampleStatus("listening"),
      segments: [exampleLine({ id: "a", sequence: 1, revision: 4, originalText: "before" })],
    }),
  );
  await started;
  expect(texts()).toEqual(["before", "during"]);
});

it("shows why the start failed and can try again", async () => {
  let broken = true;
  mockBackend({
    bootstrap: () => {
      if (broken) throw appError("database", "The database could not be opened.");
      return emptyBootstrap();
    },
    setup_status: () => null,
  });
  await start();
  expect(appStore.getState()).toMatchObject({ phase: "failed", error: { code: "database" } });
  broken = false;
  await start();
  expect(appStore.getState().phase).toBe("ready");
});

it("opens the setup first until it is done", async () => {
  await startApp();
  expect(routerStore.getState().entries).toEqual([{ page: "dashboard" }]);
  const settings = defaultSettings();
  settings.general.setupDone = false;
  await startApp({ state: { settings } });
  expect(routerStore.getState().entries).toEqual([{ page: "setup" }]);
});

it("orders lines by sequence and ignores older revisions", async () => {
  const { emit } = await startApp({ state: { status: exampleStatus("listening") } });
  await emit({ type: "segment", segment: exampleLine({ id: "c", sequence: 3, revision: 2, originalText: "third" }) });
  await emit({ type: "segment", segment: exampleLine({ id: "a", sequence: 1, originalText: "first" }) });
  await emit({ type: "segment", segment: exampleLine({ id: "b", sequence: 2, originalText: "second" }) });
  await emit({ type: "segment", segment: exampleLine({ id: "c", sequence: 3, revision: 1, originalText: "stale" }) });
  expect(texts()).toEqual(["first", "second", "third"]);
  await emit({ type: "segment_removed", segmentId: "b" });
  expect(texts()).toEqual(["first", "third"]);
});

it("clears the lines when a new session starts and ignores late lines of the old one", async () => {
  const { emit } = await startApp({
    state: { status: exampleStatus("listening"), segments: [exampleLine({ id: "a" })] },
  });
  await emit({ type: "status", status: { ...exampleStatus("idle"), sessionId: null } });
  expect(texts()).toHaveLength(1);
  await emit({ type: "status", status: { ...exampleStatus("starting"), sessionId: "s2" } });
  expect(texts()).toEqual([]);
  await emit({ type: "segment", segment: exampleLine({ id: "late", sessionId: "s1" }) });
  expect(texts()).toEqual([]);
  await emit({ type: "segment", segment: exampleLine({ id: "new", sessionId: "s2", originalText: "new" }) });
  expect(texts()).toEqual(["new"]);
});

it("renders a line only when that line changes", async () => {
  const { emit } = await startApp({
    state: {
      status: exampleStatus("listening"),
      segments: [exampleLine({ id: "a", sequence: 1 }), exampleLine({ id: "b", sequence: 2 })],
    },
  });
  const renders = { a: 0, ids: 0 };
  const line = renderHook(() => {
    renders.a += 1;
    return useLine("a");
  });
  renderHook(() => {
    renders.ids += 1;
    return useLineIds();
  });
  await act(() => emit({ type: "segment", segment: exampleLine({ id: "b", sequence: 2, revision: 9 }) }));
  expect(renders).toEqual({ a: 1, ids: 1 });
  await act(() => emit({ type: "segment", segment: exampleLine({ id: "a", revision: 9, originalText: "changed" }) }));
  expect(line.result.current?.originalText).toBe("changed");
  expect(renders).toEqual({ a: 2, ids: 1 });
});

it("forgets cancelled downloads and stopped voice samples", async () => {
  const { emit } = await startApp();
  const progress = { modelId: "m", downloadedBytes: 1, totalBytes: 2, bytesPerSecond: 1, error: null };
  await emit({ type: "download", progress: { ...progress, state: "downloading" } });
  expect(getBackend().downloads).toHaveProperty("m");
  await emit({ type: "download", progress: { ...progress, state: "cancelled" } });
  expect(getBackend().downloads).toEqual({});
  const voice = { connectionId: "local", voiceId: "v" };
  await emit({ type: "voice_preview", voice, segmentId: null, state: "playing" });
  expect(getBackend().preview).toEqual({ voice, segmentId: null, state: "playing" });
  await emit({ type: "voice_preview", voice, segmentId: null, state: "stopped" });
  expect(getBackend().preview).toBeNull();
});

it("shows no activity once the session has ended", async () => {
  const { emit } = await startApp({ state: { status: exampleStatus("listening") } });
  const activity = { hearingSpeech: true, transcribing: 1, translating: 2, generatingVoice: 0, playingVoice: false };
  await emit({ type: "activity", activity });
  expect(getBackend().activity).toEqual(activity);
  const idle: EngineStatus = exampleStatus("idle");
  await emit({ type: "status", status: idle });
  expect(getBackend().activity).toMatchObject({ hearingSpeech: false, transcribing: 0, translating: 0 });
});
