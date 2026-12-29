import { AudioLines, Captions, type LucideIcon, MessagesSquare } from "lucide-react";
import { CaptureSourcePicker } from "@/components/controls/capture-source";
import { modeOf, withMode } from "@/components/controls/mode";
import { LanguagePair } from "@/components/language-pair";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { type Message, msg, t, tr } from "@/i18n";
import { useSection } from "@/stores/settings";
import type { OperatingMode } from "@/types";

const MODES: { value: OperatingMode; label: Message; icon: LucideIcon }[] = [
  { value: "live_subtitles", label: msg("Subtitles"), icon: Captions },
  { value: "voice_dubbing", label: msg("Voice"), icon: AudioLines },
  { value: "subtitles_and_voice", label: msg("Both"), icon: MessagesSquare },
];

/** What is translated into what, where it comes from, and what comes out. Everything also works during a session. */
export function Toolbar({ showMode }: { showMode: boolean }) {
  const [features, setFeatures] = useSection("features");
  return (
    <div role="group" aria-label={t("Translation")} className="flex shrink-0 flex-wrap items-center gap-3">
      <LanguagePair className="max-w-112 grow-3 basis-78" />
      <CaptureSourcePicker label={t("Listen to")} className="w-auto max-w-64 grow basis-40" />
      {showMode && (
        <SegmentedControl
          label={t("Mode")}
          value={modeOf(features)}
          options={MODES.map((mode) => ({ ...mode, label: tr(mode.label) }))}
          onChange={(mode) => void setFeatures(withMode(features, mode))}
          className="ml-auto"
        />
      )}
    </div>
  );
}
