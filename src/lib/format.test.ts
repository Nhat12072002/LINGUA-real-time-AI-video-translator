import { expect, it } from "vitest";
import {
  formatBytes,
  formatClock,
  formatDuration,
  formatLanguage,
  formatLatency,
  formatRelativeDate,
  formatSpeed,
} from "./format";

it("writes durations in the largest useful units", () => {
  expect([0, 59_999, 60_000, 3_600_000, 3_900_000, -5].map(formatDuration)).toEqual([
    "0 s",
    "59 s",
    "1 min",
    "1 h",
    "1 h 5 min",
    "0 s",
  ]);
});

it("shows hours on the clock only when there are some", () => {
  expect([0, 7_900, 754_000, 3_723_000].map(formatClock)).toEqual(["0:00", "0:07", "12:34", "1:02:03"]);
});

it("never writes 1000 of a smaller unit", () => {
  expect([0, 999, 1_000, 999_600, 9_960_000, 243_000_000, 1_830_000_000].map(formatBytes)).toEqual([
    "0 B",
    "999 B",
    "1 KB",
    "1.0 MB",
    "10 MB",
    "243 MB",
    "1.8 GB",
  ]);
  expect(formatSpeed(12_400_000)).toBe("12 MB/s");
});

it("shows a missing latency as a dash instead of zero", () => {
  expect([null, undefined, 84.6, 999.7, 1_440, 12_300].map(formatLatency)).toEqual([
    "–",
    "–",
    "85 ms",
    "1.0 s",
    "1.4 s",
    "12 s",
  ]);
});

it("describes dates relative to today", () => {
  const now = new Date(2026, 11, 23, 15, 30).getTime();
  const at = (...date: [number, number, number, number, number]) => formatRelativeDate(new Date(...date).getTime(), now);
  expect(formatRelativeDate(now - 20_000, now)).toBe("Just now");
  expect(formatRelativeDate(now - 12 * 60_000, now)).toBe("12 min ago");
  expect(at(2026, 11, 23, 9, 5)).toMatch(/^Today, 9:05/);
  // Less than 24 hours ago and still yesterday.
  expect(at(2026, 11, 22, 23, 50)).toMatch(/^Yesterday, 11:50/);
  expect(at(2026, 11, 18, 10, 0)).toMatch(/^Friday, 10:00/);
  expect(at(2026, 10, 3, 10, 0)).toBe("Nov 3");
  expect(at(2025, 10, 3, 10, 0)).toBe("Nov 3, 2025");
});

it("falls back to the code of an unknown language", () => {
  const languages = [{ code: "vi", name: "Vietnamese" }];
  expect(formatLanguage("vi", languages)).toBe("Vietnamese");
  expect(formatLanguage("tlh", languages)).toBe("tlh");
});
