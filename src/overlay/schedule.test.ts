import { describe, expect, it } from "vitest";
import type { OutputFeatures, SpeakerProfile, TranscriptSegment } from "@/types";
import {
  endSession,
  leave,
  linesAt,
  newSchedule,
  putSegment,
  readingTimeMs,
  removeSegment,
  type Schedule,
} from "./schedule";
import { segment, speaking, translated, writing } from "./testSegment";

const DUAL: OutputFeatures = { originalSubtitles: true, translatedSubtitles: true, voice: false };
const TRANSLATION: OutputFeatures = { ...DUAL, originalSubtitles: false };
const ORIGINAL: OutputFeatures = { ...DUAL, translatedSubtitles: false };
const VOICE: OutputFeatures = { originalSubtitles: false, translatedSubtitles: false, voice: true };

/** Plays a dialogue: every segment with the time at which it arrives. */
function play(...events: [time: number, segment: TranscriptSegment][]): Schedule {
  return events.reduce((schedule, [time, item]) => putSegment(schedule, item, time), newSchedule("session"));
}

function look(schedule: Schedule, features: OutputFeatures, now: number, timing = {}, speakers: SpeakerProfile[] = []) {
  return linesAt(schedule, features, { delayMs: 0, holdMs: 5000, ...timing }, speakers, now);
}

/** Looks at these moments like the window does, which remembers what has left. */
function watch(schedule: Schedule, features: OutputFeatures, moments: number[], timing = {}): Schedule {
  return moments.reduce((before, now) => leave(before, look(before, features, now, timing).leaving), schedule);
}

/** The visible texts, translation before original. A star marks a missing translation. */
function shown(schedule: Schedule, features: OutputFeatures, now: number, timing = {}): string[] {
  return look(schedule, features, now, timing).lines.map(({ translation, original, missing }) =>
    [translation?.text, original?.text, missing && `*${missing}`].filter(Boolean).join(" / "),
  );
}

describe("which texts are shown", () => {
  it("shows the original while the translation is being made, and then both", () => {
    const schedule = play([0, segment(1)]);
    expect(shown(schedule, DUAL, 0)).toEqual(["Original 1 / *waiting"]);
    expect(shown(putSegment(schedule, translated(1), 900), DUAL, 900)).toEqual(["Bản dịch 1 / Original 1"]);
  });

  it("shows nothing before the translation exists when only the translation is wanted", () => {
    const schedule = play([0, speaking(1, "Orig")], [500, segment(1)]);
    expect(shown(schedule, TRANSLATION, 600)).toEqual([]);
    expect(shown(putSegment(schedule, translated(1), 900), TRANSLATION, 900)).toEqual(["Bản dịch 1"]);
  });

  it("does not mention a translation when only the original is wanted", () => {
    expect(shown(play([0, segment(1)]), ORIGINAL, 0)).toEqual(["Original 1"]);
    expect(shown(play([0, translated(1)]), ORIGINAL, 0)).toEqual(["Original 1"]);
  });

  it("falls back to the original with a sign when the translation failed", () => {
    const schedule = play([0, segment(1, { translationStatus: "failed" })]);
    expect(shown(schedule, TRANSLATION, 0)).toEqual(["Original 1 / *unavailable"]);
    expect(shown(schedule, DUAL, 0)).toEqual(["Original 1 / *unavailable"]);
  });

  it("shows a line once when it is already in the target language", () => {
    const schedule = play([0, segment(1, { translationStatus: "skipped", sourceLanguage: "vi" })]);
    expect(shown(schedule, DUAL, 0)).toEqual(["Original 1"]);
    expect(shown(schedule, TRANSLATION, 0)).toEqual(["Original 1"]);
  });

  it("shows nothing in voice mode", () => {
    const schedule = play([0, translated(1)], [0, speaking(2, "x")]);
    expect(look(schedule, VOICE, 0)).toEqual({ lines: [], next: null, leaving: [] });
  });

  it("follows the settings while a line is visible", () => {
    const schedule = play([0, translated(1)]);
    expect(shown(schedule, DUAL, 100)).toEqual(["Bản dịch 1 / Original 1"]);
    expect(shown(schedule, TRANSLATION, 100)).toEqual(["Bản dịch 1"]);
  });

  it("names the speaker", () => {
    const speaker = { id: "a", number: 2, name: null } as SpeakerProfile;
    const schedule = play([0, translated(1, { speakerId: "a" })]);
    expect(look(schedule, DUAL, 0, {}, [speaker]).lines[0]?.speaker).toBe("Speaker 2");
    expect(look(schedule, DUAL, 0, {}, [{ ...speaker, name: "Anna" }]).lines[0]?.speaker).toBe("Anna");
    expect(look(schedule, DUAL, 0).lines[0]?.speaker).toBeNull();
  });
});

describe("a translation that is still being written", () => {
  it("is shown from its first words on, also when only the translation is wanted", () => {
    const schedule = play([0, segment(1)], [500, writing(1, "Bản")]);
    expect(shown(schedule, DUAL, 500)).toEqual(["Bản / Original 1"]);
    expect(shown(schedule, TRANSLATION, 500)).toEqual(["Bản"]);
    expect(look(schedule, TRANSLATION, 500).lines[0]?.writing).toBe(true);
    const complete = putSegment(schedule, translated(1, { revision: 3 }), 900);
    expect(look(complete, TRANSLATION, 900).lines[0]).toMatchObject({ writing: false });
  });

  it("can be read for its whole time once it is complete", () => {
    const schedule = play([0, segment(1)], [500, writing(1, "Bản")], [4000, translated(1, { revision: 3 })]);
    expect(look(schedule, DUAL, 4000).next).toBe(9000);
  });

  it("does not leave in the middle of a sentence when the next line is there", () => {
    const schedule = play([0, segment(1)], [500, writing(1, "Bản")], [600, segment(2)]);
    expect(shown(schedule, DUAL, 3000)).toEqual(["Bản / Original 1", "Original 2 / *waiting"]);
  });

  it("gives way to the original when it is taken back", () => {
    const schedule = play([0, segment(1)], [500, writing(1, "Bản")], [900, segment(1, { revision: 3, translationStatus: "failed" })]);
    expect(shown(schedule, TRANSLATION, 900)).toEqual(["Original 1 / *unavailable"]);
  });

  it("does not bring a line back that is translated once more", () => {
    const schedule = play([0, translated(1)], [60_000, writing(1, "Bản", 9)]);
    expect(shown(schedule, DUAL, 60_000)).toEqual([]);
  });
});

describe("a translation of words that are still being spoken", () => {
  const draft = (translatedText: string, revision: number, change: Partial<TranscriptSegment> = {}) =>
    segment(1, { revision, translatedText, translationStatus: "draft", transcriptionStatus: "partial", ...change });

  it("follows the words", () => {
    const schedule = play([0, draft("Bản", 1)], [300, draft("Bản dịch", 2)]);
    const line = { translation: { text: "Bản dịch" }, speaking: true, writing: true };
    expect(look(schedule, TRANSLATION, 300).lines).toMatchObject([line]);
  });

  it("is complete for a reader when the line is, although a better one may replace it", () => {
    const whole = draft("Bản dịch", 2, { transcriptionStatus: "final" });
    const schedule = play([0, draft("Bản", 1)], [2000, whole], [4000, translated(1, { revision: 3 })]);
    expect(look(play([0, whole]), TRANSLATION, 0).lines[0]).toMatchObject({ speaking: false, writing: false });
    expect(shown(schedule, TRANSLATION, 4000)).toEqual(["Bản dịch 1"]);
    expect(look(schedule, TRANSLATION, 4000).next).toBe(7000);
  });
});

describe("the order of the lines", () => {
  it("updates a line that is still being spoken", () => {
    const schedule = play([0, speaking(1, "What", 1)], [200, speaking(1, "What are", 2)]);
    expect(look(schedule, DUAL, 200).lines).toMatchObject([{ original: { text: "What are" }, speaking: true }]);
  });

  it("ignores an older revision that arrives late", () => {
    const schedule = play([0, translated(1, { revision: 5 })], [100, segment(1, { revision: 4 })]);
    expect(shown(schedule, DUAL, 100)).toEqual(["Bản dịch 1 / Original 1"]);
  });

  it("follows the dialogue and not the arrival", () => {
    expect(shown(play([0, segment(2)], [10, segment(1)]), ORIGINAL, 10)).toEqual(["Original 1", "Original 2"]);
  });

  it("drops a line that was removed", () => {
    expect(shown(removeSegment(play([0, speaking(1, "Hm")]), "line-1"), DUAL, 10)).toEqual([]);
  });

  it("ignores lines of another session", () => {
    const schedule = play([0, segment(1, { sessionId: "older" })]);
    expect(schedule.entries).toEqual([]);
  });
});

describe("how long a line stays", () => {
  it("appears after the delay", () => {
    const schedule = play([1000, translated(1)]);
    expect(look(schedule, DUAL, 1000, { delayMs: 700 })).toEqual({ lines: [], next: 1700, leaving: [] });
    expect(shown(schedule, DUAL, 1700, { delayMs: 700 })).toHaveLength(1);
  });

  it("leaves when nobody has spoken for a while", () => {
    const schedule = play([1000, translated(1)]);
    expect(look(schedule, DUAL, 1000).next).toBe(6000);
    expect(shown(schedule, DUAL, 5999)).toHaveLength(1);
    expect(look(schedule, DUAL, 6000)).toEqual({ lines: [], next: null, leaving: ["line-1"] });
  });

  it("counts from the moment the translation arrived", () => {
    const schedule = play([0, segment(1)], [3000, translated(1)]);
    expect(look(schedule, DUAL, 3000).next).toBe(8000);
  });

  it("stays as long as somebody is speaking it", () => {
    expect(look(play([0, speaking(1, "And")]), DUAL, 60_000)).toMatchObject({ lines: [{}], next: null });
  });

  it("stays long enough to be read, whatever the settings say", () => {
    const schedule = play([0, translated(1, { translatedText: "a".repeat(100) })]);
    expect(look(schedule, DUAL, 0, { holdMs: 1000 }).next).toBe(6000);
  });

  it("gives its place to the next line once it was read", () => {
    const schedule = play([0, translated(1)], [3000, segment(2)]);
    expect(shown(schedule, TRANSLATION, 3000)).toEqual(["Bản dịch 1"]);
    expect(shown(putSegment(schedule, translated(2), 4000), TRANSLATION, 4000)).toEqual(["Bản dịch 2"]);
  });

  it("stays above the next line until it was read", () => {
    const schedule = play([0, translated(1)], [300, translated(2)]);
    const { lines, next } = look(schedule, TRANSLATION, 300);
    expect(lines.map((line) => line.id)).toEqual(["line-1", "line-2"]);
    expect(next).toBe(1200);
    expect(shown(schedule, TRANSLATION, 1200)).toEqual(["Bản dịch 2"]);
  });

  it("stays while the next line is spoken but has nothing to show yet", () => {
    const schedule = play([0, translated(1)], [4000, speaking(2, "Then")]);
    expect(shown(schedule, TRANSLATION, 20_000)).toEqual(["Bản dịch 1"]);
    // The next line ended and its translation never came.
    const ended = putSegment(schedule, segment(2), 21_000);
    expect(look(ended, TRANSLATION, 21_000)).toMatchObject({ lines: [{ id: "line-1" }], next: 27_000 });
    expect(shown(ended, TRANSLATION, 27_000)).toEqual([]);
  });

  it.each([
    ["only the translation is shown", TRANSLATION, {}],
    ["both languages are shown with a delay", DUAL, { delayMs: 3000 }],
    ["only the original is shown, with a delay", ORIGINAL, { delayMs: 3000 }],
  ])("does not come back when somebody speaks again after a pause and %s", (_, features, timing) => {
    const schedule = play([0, translated(1)], [30_000, speaking(2, "Then")]);
    expect(shown(schedule, features, 30_000, timing)).toEqual([]);
  });

  it("does not come back when the line that took its place was only a noise", () => {
    const schedule = play([0, translated(1)], [1000, speaking(2, "Hm")]);
    const after = removeSegment(watch(schedule, DUAL, [1000, 1200]), "line-2");
    expect(shown(after, DUAL, 2000)).toEqual([]);
  });

  it("does not come back for the delay of a translation that nobody waited for any more", () => {
    const timing = { delayMs: 3000 };
    const schedule = play([0, translated(1)], [4000, speaking(2, "Then")], [5000, segment(2)]);
    const late = putSegment(watch(schedule, TRANSLATION, [11_000], timing), translated(2), 20_000);
    expect(shown(late, TRANSLATION, 20_000, timing)).toEqual([]);
    expect(shown(late, TRANSLATION, 23_000, timing)).toEqual(["Bản dịch 2"]);
  });

  it("is not kept by one line after the other when none of them gets a translation", () => {
    const schedule = play(
      [0, translated(1)],
      [4000, speaking(2, "Then")],
      [6000, segment(2)],
      [8000, speaking(3, "And then")],
      [10_000, segment(3)],
    );
    expect(shown(schedule, TRANSLATION, 11_900)).toEqual(["Bản dịch 1"]);
    expect(shown(schedule, TRANSLATION, 12_000)).toEqual([]);
  });

  it("keeps the original until its translation arrives, although the next line has begun", () => {
    const schedule = play([0, segment(1)], [500, speaking(2, "And")]);
    expect(shown(schedule, DUAL, 2500)).toEqual(["Original 1 / *waiting", "And / *waiting"]);
    const complete = putSegment(schedule, translated(1), 2600);
    expect(shown(complete, DUAL, 2700)).toEqual(["Bản dịch 1 / Original 1", "And / *waiting"]);
    expect(shown(complete, DUAL, 3800)).toEqual(["And / *waiting"]);
  });

  it("does not wait for ever for a translation, but shows it when it comes", () => {
    const schedule = play([0, segment(1)]);
    expect(look(schedule, DUAL, 0).next).toBe(6000);
    const after = watch(schedule, DUAL, [6000]);
    expect(shown(after, DUAL, 6000)).toEqual([]);
    expect(shown(putSegment(after, translated(1), 9000), DUAL, 9000)).toEqual(["Bản dịch 1 / Original 1"]);
  });

  it("does not come back when an old line changes", () => {
    const schedule = play([0, translated(1)], [60_000, translated(1, { revision: 9, voiceStatus: "played" })]);
    expect(shown(schedule, DUAL, 60_000)).toEqual([]);
  });

  it("does not come back after it was forgotten", () => {
    let schedule = newSchedule("session");
    for (let sequence = 1; sequence <= 200; sequence += 1) {
      schedule = putSegment(schedule, translated(sequence), sequence * 1000);
    }
    expect(schedule.entries.length).toBeLessThanOrEqual(50);
    schedule = putSegment(schedule, translated(3, { revision: 9 }), 300_000);
    expect(shown(schedule, DUAL, 300_000)).toEqual([]);
  });

  it("clears an unfinished line after the session has ended", () => {
    const schedule = endSession(play([0, speaking(1, "And the")]), 1000);
    expect(shown(schedule, ORIGINAL, 1000)).toEqual(["And the"]);
    expect(shown(schedule, ORIGINAL, 6000)).toEqual([]);
  });

  it("gives more time to scripts that say more with one letter", () => {
    const line = (text: string) => readingTimeMs({ translation: { text, language: null } } as never);
    expect(line("字".repeat(20))).toBeGreaterThan(line("a".repeat(20)) * 2);
    expect(line("Ừ.")).toBe(1200);
    expect(line("a".repeat(1000))).toBe(8000);
  });
});
