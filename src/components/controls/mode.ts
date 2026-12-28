/** The three modes are presets for three independent switches. The switches are the truth. */
import { type AppState, appStore } from "@/stores/backend";
import type { OperatingMode, OutputFeatures } from "@/types";

const hasSubtitles = (features: OutputFeatures) => features.originalSubtitles || features.translatedSubtitles;

export function modeOf(features: OutputFeatures): OperatingMode {
  if (!features.voice) return "live_subtitles";
  return hasSubtitles(features) ? "subtitles_and_voice" : "voice_dubbing";
}

const BOTH: OutputFeatures = { originalSubtitles: true, translatedSubtitles: true, voice: false };
/** The subtitles that were on last. Without them, the way back from "Voice" could only guess. */
let lastSubtitles = BOTH;

function remember({ backend }: AppState) {
  if (!backend) lastSubtitles = BOTH;
  else if (hasSubtitles(backend.settings.features)) lastSubtitles = backend.settings.features;
}
remember(appStore.getState());
appStore.subscribe(remember);

/** Changes what the mode is about and nothing else: who reads only the translation finds it like that in every mode. */
export function withMode(features: OutputFeatures, mode: OperatingMode): OutputFeatures {
  if (mode === "voice_dubbing") return { originalSubtitles: false, translatedSubtitles: false, voice: true };
  return { ...(hasSubtitles(features) ? features : lastSubtitles), voice: mode === "subtitles_and_voice" };
}

/** A session without any result would only cost work, so the last switch stays on. */
export const isLastOne = (features: OutputFeatures, name: keyof OutputFeatures) =>
  features[name] && Object.values(features).filter(Boolean).length === 1;
