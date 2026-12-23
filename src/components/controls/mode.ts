/** The three modes are presets for three independent switches. The switches are the truth. */
import type { OperatingMode, OutputFeatures } from "@/types";

export function modeOf({ originalSubtitles, translatedSubtitles, voice }: OutputFeatures): OperatingMode {
  if (!voice) return "live_subtitles";
  return originalSubtitles || translatedSubtitles ? "subtitles_and_voice" : "voice_dubbing";
}

/** Changes what the mode is about and nothing else: who reads only the translation keeps that when the voice is added. */
export function withMode(features: OutputFeatures, mode: OperatingMode): OutputFeatures {
  if (mode === "voice_dubbing") return { originalSubtitles: false, translatedSubtitles: false, voice: true };
  const voice = mode === "subtitles_and_voice";
  const hasSubtitles = features.originalSubtitles || features.translatedSubtitles;
  return hasSubtitles ? { ...features, voice } : { originalSubtitles: true, translatedSubtitles: true, voice };
}

/** A session without any result would only cost work, so the last switch stays on. */
export const isLastOne = (features: OutputFeatures, name: keyof OutputFeatures) =>
  features[name] && Object.values(features).filter(Boolean).length === 1;
