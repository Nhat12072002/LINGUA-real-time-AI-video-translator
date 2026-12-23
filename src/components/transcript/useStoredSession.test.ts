import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { disconnect } from "@/stores/start";
import { exampleLine, startApp } from "@/test/app";
import type { SessionDetail, TranscriptSegment } from "@/types";
import { useStoredSession } from "./useStoredSession";

afterEach(disconnect);

const detail = (id: string, segments: TranscriptSegment[]) => ({ session: { id }, segments, speakers: [] });

const texts = (data: SessionDetail | undefined) => data?.segments.map((line) => line.originalText);

it("keeps a change that arrives before the session has loaded", async () => {
  let answer: (value: unknown) => void = () => {};
  const backend = await startApp({
    commands: { get_session: () => new Promise((resolve) => (answer = resolve)) },
  });
  const { result } = renderHook(() => useStoredSession("s1"));
  await vi.waitFor(() => expect(backend.argsOf("get_session")).toEqual([{ id: "s1" }]));
  await act(() => backend.emit({ type: "segment", segment: exampleLine({ revision: 2, originalText: "new" }) }));
  answer(detail("s1", [exampleLine({ originalText: "old" })]));
  await waitFor(() => expect(texts(result.current.data)).toEqual(["new"]));
});

it("takes over answers and events of its own session, and no older version", async () => {
  const backend = await startApp({
    commands: { get_session: () => detail("s1", [exampleLine({ sequence: 5, revision: 3, originalText: "third" })]) },
  });
  const { result } = renderHook(() => useStoredSession("s1"));
  await waitFor(() => expect(result.current.data).toBeDefined());

  act(() => result.current.onChange(exampleLine({ sequence: 5, revision: 2, originalText: "stale" })));
  expect(texts(result.current.data)).toEqual(["third"]);
  act(() => result.current.onChange(exampleLine({ sequence: 5, revision: 4, originalText: "corrected" })));
  await act(() => backend.emit({ type: "segment", segment: exampleLine({ id: "b", sequence: 2, originalText: "first" }) }));
  await act(() => backend.emit({ type: "segment", segment: exampleLine({ id: "c", sessionId: "s2", originalText: "other" }) }));
  expect(texts(result.current.data)).toEqual(["first", "corrected"]);
  await act(() => backend.emit({ type: "segment_removed", segmentId: "b" }));
  expect(texts(result.current.data)).toEqual(["corrected"]);
});
