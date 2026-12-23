/** Lines of a dialogue for tests. Never imported by the application. */
import type { TranscriptSegment } from "@/types";

/** A finished line that waits for its translation. */
export function segment(sequence: number, change: Partial<TranscriptSegment> = {}): TranscriptSegment {
  return {
    id: `line-${sequence}`,
    sessionId: "session",
    sequence,
    revision: 1,
    startMs: 0,
    endMs: 0,
    originalText: `Original ${sequence}`,
    translatedText: null,
    sourceLanguage: "en",
    targetLanguage: "vi",
    speakerId: null,
    transcriptionStatus: "final",
    translationStatus: "pending",
    voiceStatus: "off",
    words: [],
    error: null,
    latency: {
      recognitionMs: null,
      translationMs: null,
      voiceMs: null,
      subtitleDelayMs: null,
      voiceDelayMs: null,
    },
    createdAt: 0,
    updatedAt: 0,
    ...change,
  };
}

export const translated = (sequence: number, change: Partial<TranscriptSegment> = {}) =>
  segment(sequence, { revision: 2, translatedText: `Bản dịch ${sequence}`, translationStatus: "done", ...change });

/** The first words of a translation that a model on this computer is still writing. */
export const writing = (sequence: number, translatedText: string, revision = 2) =>
  segment(sequence, { revision, translatedText, translationStatus: "translating" });

export const speaking = (sequence: number, originalText: string, revision = 0) =>
  segment(sequence, { revision, originalText, transcriptionStatus: "partial" });
