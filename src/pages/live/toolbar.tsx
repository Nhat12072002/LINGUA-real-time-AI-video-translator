import { AudioLines, Captions, MessagesSquare } from "lucide-react";
import { CaptureSourcePicker } from "@/components/controls/capture-source";
import { modeOf, withMode } from "@/components/controls/mode";
import { LanguagePair } from "@/components/language-pair";
import { type Segment, SegmentedControl } from "@/components/ui/segmented-control";
import { useSection } from "@/stores/settings";
import type { OperatingMode } from "@/types";

const MODES: Segment<OperatingMode>[] = [
  { value: "live_subtitles", label: "Subtitles", icon: Captions },
  { value: "voice_dubbing", label: "Voice", icon: AudioLines },
  { value: "subtitles_and_voice", label: "Both", icon: MessagesSquare },
];

/** What is translated into what, where it comes from, and what comes out. Everything also works during a session. */
export function Toolbar({ showMode }: { showMode: boolean }) {
  const [features, setFeatures] = useSection("features");
  return (
    <div role="group" aria-label="Translation" className="flex shrink-0 flex-wrap items-center gap-3">
      <LanguagePair className="max-w-112 grow-3 basis-78" />
      <CaptureSourcePicker label="Listen to" className="w-auto max-w-64 grow basis-40" />
      {showMode && (
        <SegmentedControl
          label="Mode"
          value={modeOf(features)}
          options={MODES}
          onChange={(mode) => void setFeatures(withMode(features, mode))}
          className="ml-auto"
        />
      )}
    </div>
  );
}
