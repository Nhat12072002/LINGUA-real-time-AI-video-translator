import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as avatar from "@/components/avatar";
import { testSpeaker } from "@/components/voices/testVoice";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, startApp } from "@/test/app";
import type { EngineState, TranscriptSegment } from "@/types";
import { Timeline } from "./timeline";

vi.mock("@/components/avatar", { spy: true });

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  disconnect();
  vi.useRealTimers();
});

/** A finished line from one second of the session to another. */
const said = (sequence: number, from: number, to: number, change: Partial<TranscriptSegment> = {}) =>
  exampleLine({
    id: `${sequence}`,
    sequence,
    startMs: from * 1000,
    endMs: to * 1000,
    speakerId: "speaker-1",
    originalText: `Original ${sequence}`,
    translatedText: `Bản dịch ${sequence}`,
    translationStatus: "done",
    ...change,
  });

const strip = () => screen.queryByRole("img", { name: /^Timeline/ });

async function open(state: EngineState, segments: TranscriptSegment[] = []) {
  const goTo = vi.fn();
  const backend = await startApp({ state: { status: exampleStatus(state), segments, speakers: [testSpeaker(1)] } });
  render(<Timeline onGoTo={goTo} />);
  return {
    goTo,
    say: (line: TranscriptSegment) => act(() => backend.emit({ type: "segment", segment: line })),
    wait: (seconds: number) => act(() => vi.advanceTimersByTime(seconds * 1000)),
    looks: () => [...(strip()?.querySelectorAll<HTMLElement>("[data-look]") ?? [])].map((mark) => mark.dataset["look"]),
  };
}

/** The mouse at a second of the first page. The strip is 180 pixels wide, so each of them is a second. */
function mouse(action: "mouseMove" | "click" | "mouseLeave", second = 0) {
  const element = strip();
  if (!element) throw new Error("There is no timeline.");
  element.getBoundingClientRect = () => new DOMRect(0, 0, 180, 28);
  fireEvent[action](element, { clientX: second });
}

it("shows nothing before the first line", async () => {
  const { say } = await open("listening");
  expect(strip()).not.toBeInTheDocument();
  await say(said(1, 2, 5));
  expect(strip()).toHaveAccessibleName("Timeline from 0:00 to 3:00, 1 line");
});

it("goes on with the time once per minute, and stays in a long pause", async () => {
  const { wait } = await open("listening", [said(1, 10, 12), said(2, 100, 103)]);
  expect(strip()).toHaveAccessibleName("Timeline from 0:00 to 3:00, 2 lines");
  wait(180);
  expect(strip()).toHaveAccessibleName("Timeline from 0:00 to 3:00, 2 lines");
  wait(1);
  expect(strip()).toHaveAccessibleName("Timeline from 1:00 to 4:00, 1 line");
  wait(60);
  expect(strip()).toHaveAccessibleName("Timeline from 2:00 to 5:00, no lines");
});

it("moves with the time while a session runs, also when nobody speaks", async () => {
  const { wait } = await open("listening", [said(1, 10, 12)]);
  const before = strip()?.innerHTML;
  wait(5);
  expect(strip()?.innerHTML).not.toBe(before);
});

it("stands still at the end of the last session", async () => {
  const { wait } = await open("idle", [said(1, 10, 12), said(2, 280, 284)]);
  expect(strip()).toHaveAccessibleName("Timeline from 2:00 to 5:00, 1 line");
  const before = strip()?.innerHTML;
  wait(600);
  expect(strip()?.innerHTML).toBe(before);
});

it("tells lines that are still open and lines that have failed from the others", async () => {
  const { looks, say } = await open("listening", [
    said(1, 0, 2, { transcriptionStatus: "partial", translationStatus: "draft" }),
    said(2, 3, 5, { translationStatus: "translating" }),
    said(3, 6, 8, { translatedText: null, translationStatus: "failed" }),
    said(4, 9, 11, { originalText: "", translatedText: null, transcriptionStatus: "failed", translationStatus: "skipped" }),
    said(5, 12, 14, { translatedText: null, translationStatus: "skipped" }),
  ]);
  expect(looks()).toEqual(["open", "open", "failed", "failed", "done"]);
  await say(said(1, 0, 2, { revision: 2 }));
  expect(looks()).toEqual(["done", "open", "failed", "failed", "done"]);
});

it("tells what was said at the place under the mouse, and leads to it with a click", async () => {
  const { goTo } = await open("idle", [said(1, 20, 24), said(2, 60, 64)]);
  mouse("mouseMove", 22);
  expect(screen.getByText("Bản dịch 1")).toBeInTheDocument();
  expect(screen.getByText("0:20")).toBeInTheDocument();
  // Beside a mark, but still close to it.
  mouse("mouseMove", 66);
  expect(screen.getByText("Bản dịch 2")).toBeInTheDocument();
  mouse("click", 66);
  expect(goTo.mock.calls).toEqual([["2"]]);
  // The text would now cover the transcript. It is back when the mouse returns to the mark.
  mouse("mouseMove", 65);
  expect(screen.queryByText("Bản dịch 2")).not.toBeInTheDocument();
  mouse("mouseMove", 40);
  mouse("mouseMove", 65);
  expect(screen.getByText("Bản dịch 2")).toBeInTheDocument();
  mouse("mouseLeave");
  expect(screen.queryByText("Bản dịch 2")).not.toBeInTheDocument();
});

it("lets go of a line when the strip goes on under a mouse that lies still", async () => {
  const { goTo, wait } = await open("listening", [said(1, 80, 84), said(2, 141, 144)]);
  mouse("mouseMove", 82);
  expect(screen.getByText("Bản dịch 1")).toBeInTheDocument();
  wait(181);
  expect(screen.queryByText("Bản dịch 1")).not.toBeInTheDocument();
  mouse("click", 82);
  expect(goTo.mock.calls).toEqual([["2"]]);
});

it("does nothing in a pause", async () => {
  const { goTo } = await open("idle", [said(1, 20, 24)]);
  mouse("click", 90);
  expect(screen.queryByText("Bản dịch 1")).not.toBeInTheDocument();
  expect(goTo).not.toHaveBeenCalled();
});

it("says why a line has no text", async () => {
  await open("idle", [
    said(1, 20, 24, {
      originalText: "",
      translatedText: null,
      transcriptionStatus: "failed",
      translationStatus: "skipped",
      error: "The speech model did not answer.",
    }),
  ]);
  mouse("mouseMove", 22);
  expect(screen.getByText(/The speech model did not answer/)).toHaveTextContent("Not recognised. The speech model did not answer.");
});

it("draws only the mark whose line has changed", async () => {
  const { say, wait } = await open("listening", [said(1, 1, 2), said(2, 3, 4), said(3, 5, 6)]);
  const drawn = vi.mocked(avatar.speakerColor);
  drawn.mockClear();
  await say(said(2, 3, 4, { revision: 2, translationStatus: "translating" }));
  expect(drawn).toHaveBeenCalledTimes(1);
  wait(30);
  expect(drawn).toHaveBeenCalledTimes(1);
});
