/** What can be said about a line and done with it. */
import type { TranscriptSegment } from "@/types";

export const isSpeaking = (line: TranscriptSegment) => line.transcriptionStatus === "partial";

export const isCorrected = (line: TranscriptSegment) =>
  line.transcriptionStatus === "edited" || line.translationStatus === "edited";

/** The line was spoken in the language it should be translated into. */
export const isTargetLanguage = (line: TranscriptSegment) =>
  line.sourceLanguage !== null && line.sourceLanguage.toLowerCase() === line.targetLanguage.toLowerCase();

export const isBeingTranslated = (line: TranscriptSegment) =>
  line.translationStatus === "pending" || line.translationStatus === "translating";

/** The translation is still growing, and its first words are there already. */
export const isBeingWritten = (line: TranscriptSegment) =>
  line.translationStatus === "translating" && Boolean(line.translatedText?.trim());

export const canRetranslate = (line: TranscriptSegment) =>
  !isSpeaking(line) && line.originalText.trim() !== "" && !isBeingTranslated(line) && !isTargetLanguage(line);

export const canSpeak = (line: TranscriptSegment) =>
  !isSpeaking(line) && !isBeingTranslated(line) && Boolean(line.translatedText?.trim());

/** Original and translation, each once. */
export const bothTexts = (line: TranscriptSegment) =>
  [...new Set([line.originalText, line.translatedText ?? ""])].filter((text) => text.trim() !== "").join("\n");
