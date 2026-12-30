/**
 * Decides which lines are on the screen at a given moment. Everything here is pure: the time is an argument,
 * and the caller is told when to look again.
 */
import type { SubtitleLine } from "@/components/subtitles/SubtitleView";
import type { OutputFeatures, SpeakerProfile, SubtitleSettings, TranscriptSegment } from "@/types";

export interface Schedule {
  /** Lines of other sessions are ignored. */
  readonly sessionId: string | null;
  /** In dialogue order. */
  readonly entries: readonly Entry[];
  /** Everything up to this sequence is long over and was forgotten. */
  readonly forgottenUntil: number;
}

/** A line and the moments that decide how long it is shown, in Unix milliseconds. */
interface Entry {
  readonly segment: TranscriptSegment;
  /** The first words of the original were there. */
  readonly heardAt: number | null;
  /** The last word was spoken. */
  readonly endedAt: number | null;
  /** The first words of the translation were there. A model on this computer shows them while it writes the rest. */
  readonly writtenAt: number | null;
  /** The whole translation was there, or it was clear that there will be none. */
  readonly translatedAt: number | null;
  /** Its time on the screen has run out. */
  readonly hasLeft: boolean;
}

/** A line that belongs on the screen. Its speaker gets a name in the language of LINGUA when the line is drawn. */
export interface TimedLine extends Omit<SubtitleLine, "speaker"> {
  speaker: SpeakerProfile | null;
}

export interface Moment {
  /** In dialogue order. The last one is the current line. */
  lines: TimedLine[];
  /** When the answer changes without a new event. `null` means it does not. */
  next: number | null;
  /** The lines whose time has run out since the last look. They are for `leave`. */
  leaving: string[];
}

/** Nobody waits longer than this for a translation. It is still shown when it arrives later. */
const LONGEST_WAIT_MS = 6000;
const REMEMBERED_LINES = 50;

export function newSchedule(sessionId: string | null): Schedule {
  return { sessionId, entries: [], forgottenUntil: -Infinity };
}

export function putSegment(schedule: Schedule, segment: TranscriptSegment, now: number): Schedule {
  if (segment.sessionId !== schedule.sessionId) return schedule;
  const known = schedule.entries.find((entry) => entry.segment.id === segment.id);
  if (known ? known.segment.revision >= segment.revision : segment.sequence <= schedule.forgottenUntil) {
    return schedule;
  }
  const entry: Entry = {
    segment,
    // The first time counts. A later correction must not bring an old line back to the screen.
    heardAt: known?.heardAt ?? (hasText(segment.originalText) ? now : null),
    endedAt: known?.endedAt ?? (segment.transcriptionStatus === "partial" ? null : now),
    writtenAt: known?.writtenAt ?? (isTranslationSettled(segment) || hasText(segment.translatedText) ? now : null),
    translatedAt: known?.translatedAt ?? (isTranslationSettled(segment) ? now : null),
    // Only a translation that comes after it has left brings a line back.
    hasLeft: known?.hasLeft === true && (known.translatedAt !== null || !hasText(segment.translatedText)),
  };
  const entries = [...schedule.entries.filter((other) => other !== known), entry].sort(
    (a, b) => a.segment.sequence - b.segment.sequence,
  );
  const forgotten = entries.length > REMEMBERED_LINES ? entries.shift() : undefined;
  return { ...schedule, entries, forgottenUntil: forgotten?.segment.sequence ?? schedule.forgottenUntil };
}

export function removeSegment(schedule: Schedule, id: string): Schedule {
  return { ...schedule, entries: schedule.entries.filter((entry) => entry.segment.id !== id) };
}

/** After STOP no line grows any more, so that a last unfinished one does not stay on the screen for ever. */
export function endSession(schedule: Schedule, now: number): Schedule {
  if (schedule.entries.every((entry) => entry.endedAt !== null)) return schedule;
  return { ...schedule, entries: schedule.entries.map((entry) => ({ ...entry, endedAt: entry.endedAt ?? now })) };
}

/** From now on these lines stay away, whatever becomes of the lines after them. */
export function leave(schedule: Schedule, ids: readonly string[]): Schedule {
  if (ids.length === 0) return schedule;
  const entries = schedule.entries.map((entry) =>
    ids.includes(entry.segment.id) ? { ...entry, hasLeft: true } : entry,
  );
  return { ...schedule, entries };
}

export function linesAt(
  schedule: Schedule,
  features: OutputFeatures,
  { delayMs, holdMs }: Pick<SubtitleSettings, "delayMs" | "holdMs">,
  speakers: readonly SpeakerProfile[],
  now: number,
): Moment {
  const lines: TimedLine[] = [];
  const leaving: string[] = [];
  let next: number | null = null;
  const lookAgainAt = (time: number) => {
    if (time > now && time !== Infinity) next = Math.min(next ?? Infinity, time);
  };
  let laterIsVisible = false;
  // When somebody began to speak a later line that cannot be shown yet.
  let comingSince = Infinity;

  for (const entry of schedule.entries.toReversed()) {
    if (entry.hasLeft) {
      laterIsVisible = true;
      continue;
    }
    const line = toLine(entry, features, speakers);
    const readyAt = features.originalSubtitles ? (entry.heardAt ?? entry.writtenAt) : entry.writtenAt;
    if (!line || readyAt === null) {
      // Somebody is speaking, but there is nothing to show yet.
      const givenUpAt = entry.endedAt === null ? Infinity : entry.endedAt + LONGEST_WAIT_MS;
      const isComing = features.originalSubtitles || features.translatedSubtitles;
      if (isComing && entry.translatedAt === null && now < givenUpAt) {
        comingSince = Math.min(comingSince, entry.heardAt ?? now);
        lookAgainAt(givenUpAt);
      }
      continue;
    }

    const appearsAt = readyAt + delayMs;
    if (now < appearsAt) {
      comingSince = Math.min(comingSince, entry.heardAt ?? now);
      lookAgainAt(appearsAt);
      continue;
    }

    let leavesAt = Infinity;
    if (entry.endedAt !== null) {
      const translatedAt = entry.translatedAt ?? entry.writtenAt ?? 0;
      const completeAt = Math.max(appearsAt, entry.endedAt, line.translation ? translatedAt : 0);
      const isIncomplete = line.missing === "waiting" || line.writing;
      const needed = isIncomplete ? LONGEST_WAIT_MS : readingTimeMs(line);
      const heldUntil = completeAt + Math.max(needed, holdMs);
      if (laterIsVisible) leavesAt = completeAt + needed;
      // It waits for a next line that began in time. When that one began later, this one is gone and stays away.
      else if (heldUntil <= comingSince) leavesAt = heldUntil;
    }
    if (now < leavesAt) {
      lines.unshift(line);
      lookAgainAt(leavesAt);
    } else {
      leaving.push(entry.segment.id);
    }
    laterIsVisible = true;
  }
  return { lines, next, leaving };
}

const hasText = (text: string | null): text is string => text !== null && text.trim() !== "";

/**
 * The whole translation is there, or there will be none. The draft of a finished line is one as well: a better
 * translation may replace it, but nobody has to wait for that.
 */
function isTranslationSettled({ transcriptionStatus, translatedText, translationStatus }: TranscriptSegment): boolean {
  if (transcriptionStatus === "partial" || translationStatus === "translating") return false;
  return hasText(translatedText) || translationStatus === "failed" || translationStatus === "skipped";
}

/** What the current settings make of a line. `null` means there is nothing to show. */
function toLine(
  { segment, endedAt, translatedAt }: Entry,
  features: OutputFeatures,
  speakers: readonly SpeakerProfile[],
): TimedLine | null {
  const { originalText, translatedText, translationStatus } = segment;
  const speaker = speakers.find(({ id }) => id === segment.speakerId) ?? null;
  const base = { id: segment.id, speaker, speaking: endedAt === null, writing: false };
  const original = hasText(originalText) ? { text: originalText.trim(), language: segment.sourceLanguage } : null;
  const translation = hasText(translatedText)
    ? { text: translatedText.trim(), language: segment.targetLanguage }
    : null;

  if (!features.translatedSubtitles) {
    if (!features.originalSubtitles || !original) return null;
    return { ...base, original, translation: null, missing: null };
  }
  if (translation) {
    // A line that is translated once more was complete before, and stays so for a viewer.
    const writing = translatedAt === null;
    return { ...base, original: features.originalSubtitles ? original : null, translation, missing: null, writing };
  }
  if (!original) return null;
  // The original is already in the language that the user wants to read.
  if (translationStatus === "skipped") return { ...base, original: null, translation: original, missing: null };
  if (translationStatus === "failed") return { ...base, original, translation: null, missing: "unavailable" };
  return features.originalSubtitles ? { ...base, original, translation: null, missing: "waiting" } : null;
}

const DENSE_LETTER = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;

/** About 17 letters per second, or 7 for scripts where one letter is a syllable or a word. */
export function readingTimeMs({ translation, original }: Pick<SubtitleLine, "translation" | "original">): number {
  let time = 0;
  for (const letter of (translation ?? original)?.text ?? "") time += DENSE_LETTER.test(letter) ? 140 : 60;
  // Only the last rows of a very long text are visible.
  return Math.min(Math.max(time, 1200), 8000);
}
