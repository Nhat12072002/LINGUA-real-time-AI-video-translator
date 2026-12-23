import { useMemo } from "react";
import { LanguagePair } from "@/components/language-pair";
import { DEFAULT_SUBTITLES } from "@/components/subtitles/appearance";
import { SubtitleView } from "@/components/subtitles/SubtitleView";
import { sampleLine } from "@/overlay/samples";
import { useSettings } from "@/stores/settings";
import "@/components/subtitles/stage.css";

/** How the subtitle window looks above a film, in the languages of the user. */
function Picture() {
  const settings = useSettings((all) => all);
  const line = useMemo(() => {
    const features = { ...settings.features, originalSubtitles: true, translatedSubtitles: true };
    return sampleLine({ ...settings, features });
  }, [settings]);
  const look = useMemo(() => ({ ...DEFAULT_SUBTITLES, ...settings.subtitles }), [settings.subtitles]);
  return (
    // As high as the window allows, so that the subtitles are visible without scrolling.
    <div
      aria-hidden
      className="stage h-[clamp(176px,calc(100vh-544px),320px)] w-full rounded-lg border border-line p-4"
      data-scene="dark"
    >
      {line && <SubtitleView lines={[line]} settings={look} scale={0.72} />}
    </div>
  );
}

export function LanguagesStep() {
  const source = useSettings((settings) => settings.recognition.sourceLanguage);
  return (
    <>
      <div>
        {/* The two controls have names of their own. The gap is the button that swaps them. */}
        <div aria-hidden className="mb-1.5 flex gap-11.5 font-medium">
          <span className="flex-1">The video speaks</span>
          <span className="flex-1">I want to read</span>
        </div>
        <LanguagePair />
        <p className="mt-2 text-ink-2 text-xs">
          {source === null
            ? "LINGUA finds out by itself what is spoken, and notices when it changes."
            : "If the language changes, choose “Auto detect”, and LINGUA finds it out by itself."}
        </p>
      </div>
      <Picture />
    </>
  );
}
