/**
 * What the preview shows while a slider moves. The change is saved only when the slider is released, so
 * until then it lives here, where the preview finds it wherever it is on the page.
 */
import { useMemo } from "react";
import { create } from "zustand";
import { useSettings } from "@/stores/settings";
import type { SubtitleSettings } from "@/types";

const sliding = create<Partial<SubtitleSettings>>(() => ({}));

/** Shows a value without saving it, until `endPreview`. */
export function previewSubtitles(change: Partial<SubtitleSettings>) {
  sliding.setState(change);
}

export const endPreview = () => sliding.setState({}, true);

/** The saved settings with the value of the slider that moves right now. */
export function useShownSubtitles(): SubtitleSettings {
  const saved = useSettings((settings) => settings.subtitles);
  const change = sliding();
  return useMemo(() => ({ ...saved, ...change }), [saved, change]);
}
