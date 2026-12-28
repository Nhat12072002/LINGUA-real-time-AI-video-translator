/** What can be said about a line and done with it. */
import type { TranscriptSegment } from "@/types";

export const isSpeaking = (line: TranscriptSegment) => line.transcriptionStatus === "partial";

export const isCorrected = (line: TranscriptSegment) =>
  line.transcriptionStatus === "edited" || line.translationStatus === "edited";

/** The line was spoken in the language it should be translated into. */
export const isTargetLanguage = (line: TranscriptSegment) =>
  line.sourceLanguage !== null && line.sourceLanguage.toLowerCase() === line.targetLanguage.toLowerCase();

/** A translation is still to come, or a better one than the draft that is there. */
export const isBeingTranslated = (line: TranscriptSegment) =>
  line.translationStatus === "pending" || line.translationStatus === "draft" || line.translationStatus === "translating";

/** The translation still changes, and its first words are there already. */
export const isBeingWritten = (line: TranscriptSegment) =>
  isBeingTranslated(line) && line.translationStatus !== "pending" && Boolean(line.translatedText?.trim());

/** Spoken in the target language, or the translation is off: the original is all there is. */
export const isOriginalOnly = (line: TranscriptSegment) =>
  line.translationStatus === "skipped" && !line.translatedText && line.transcriptionStatus !== "failed";

/** Nothing could be made of the sound, or there is no translation. */
export const hasFailed = (line: TranscriptSegment) =>
  line.transcriptionStatus === "failed" || line.translationStatus === "failed";

/** Shows that more words will come. A complete sentence needs no such sign. */
export const goesOn = (text: string) => !/[.!?…。！？｡।؟۔]["'”’»)\]」』]*\s*$/u.test(text);

export const canRetranslate = (line: TranscriptSegment) =>
  !isSpeaking(line) && line.originalText.trim() !== "" && !isBeingTranslated(line) && !isTargetLanguage(line);

export const canSpeak = (line: TranscriptSegment) =>
  !isSpeaking(line) && !isBeingTranslated(line) && Boolean(line.translatedText?.trim());

/** Original and translation, each once. */
export const bothTexts = (line: TranscriptSegment) =>
  [...new Set([line.originalText, line.translatedText ?? ""])].filter((text) => text.trim() !== "").join("\n");
