import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { mockBackend } from "@/test/backend";
import { toBars, Waveform } from "./waveform";

const heights: number[] = [];
let pictures = 0;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame", "performance"] });
  const context = {
    setTransform() {},
    clearRect: () => {
      heights.splice(0);
      pictures += 1;
    },
    beginPath() {},
    roundRect: (_x: number, _y: number, _width: number, height: number) => heights.push(height),
    fill() {},
  };
  // jsdom has no canvas and no layout.
  Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, value: () => context });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(40);
});

afterEach(() => vi.useRealTimers());

const flat = () => heights.length > 0 && heights.every((height) => height === 3);

it("is flat without sound, moves with real levels and becomes flat again", async () => {
  const backend = mockBackend({});
  render(<Waveform />);
  await act(async () => {});
  expect(flat()).toBe(true);
  expect(vi.getTimerCount()).toBe(0);
  await backend.emitLevels({ peak: 0.8, rms: 0.4, speech: true, bars: [0.8, 0.6, 0.7, 0.5] });
  vi.advanceTimersByTime(200);
  expect(flat()).toBe(false);
  vi.advanceTimersByTime(3000);
  expect(flat()).toBe(true);
  // Nothing is drawn any more, so an idle window needs no processor time.
  expect(vi.getTimerCount()).toBe(0);
});

it("does not draw more often than the eye needs", async () => {
  const backend = mockBackend({});
  render(<Waveform />);
  await act(async () => {});
  pictures = 0;
  // One second, in which the screen shows 60 pictures.
  for (let message = 0; message < 20; message += 1) {
    await backend.emitLevels({ peak: 0.8, rms: 0.4, speech: true, bars: [0.8, 0.6] });
    vi.advanceTimersByTime(50);
  }
  expect(pictures).toBeGreaterThan(25);
  expect(pictures).toBeLessThan(35);
});

it("keeps the highest peak of each part of a message", () => {
  const bars = toBars({ peak: 1, rms: 0, speech: true, bars: [0.01, 0.25, 0.04, 1, 0.09] });
  expect(bars.map((bar) => bar.level)).toEqual([0.5, 1]);
  expect(toBars({ peak: 0.25, rms: 0, speech: false, bars: [] })).toEqual([{ level: 0.5, speech: false }]);
});
