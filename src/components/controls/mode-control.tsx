import { AudioLines, Captions, type LucideIcon, MessagesSquare } from "lucide-react";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import { useLanguage } from "@/stores/hooks";
import { useSection, useSettings } from "@/stores/settings";
import type { OperatingMode, OutputFeatures } from "@/types";
import { ChoiceCards } from "./choice-cards";
import { isLastOne, modeOf, withMode } from "./mode";
import { type CompactProps, Setting } from "./setting";

const MODES: { value: OperatingMode; label: string; icon: LucideIcon; description: string }[] = [
  {
    value: "live_subtitles",
    label: "Subtitles",
    icon: Captions,
    description: "Read along in a window above the video.",
  },
  {
    value: "voice_dubbing",
    label: "Voice",
    icon: AudioLines,
    description: "Hear the translation instead of reading it.",
  },
  {
    value: "subtitles_and_voice",
    label: "Both",
    icon: MessagesSquare,
    description: "Hear the translation and read along.",
  },
];

/**
 * What a session produces: three modes to start from, and one switch for each result.
 * Both show the same three settings, so a switch also changes the marked mode.
 */
export function ModeControl({ compact }: CompactProps) {
  const [features, setFeatures] = useSection("features");
  const language = useLanguage(useSettings((settings) => settings.translation.targetLanguage));
  const mode = modeOf(features);
  const setMode = (next: OperatingMode) => void setFeatures(withMode(features, next));
  const target = language?.name ?? "the target language";

  const results: { name: keyof OutputFeatures; label: string; description: string }[] = [
    { name: "originalSubtitles", label: "Original subtitles", description: "What is said, in the language of the video." },
    { name: "translatedSubtitles", label: "Translated subtitles", description: `What is said, in ${target}.` },
    { name: "voice", label: "Translated voice", description: `LINGUA speaks the translation in ${target}.` },
  ];
  const switches = results.map(({ name, label, description }) => {
    const last = isLastOne(features, name);
    return (
      <Setting
        key={name}
        compact={compact}
        inline
        label={label}
        description={description}
        note={last && "The last one stays on. Switch on another one first."}
      >
        <Switch checked={features[name]} disabled={last} onChange={(on) => void setFeatures({ [name]: on })} />
      </Setting>
    );
  });

  if (compact) {
    return (
      <div className="flex flex-col gap-3">
        <SegmentedControl
          label="Mode"
          value={mode}
          options={MODES.map(({ value, label }) => ({ value, label }))}
          onChange={setMode}
          size="sm"
          stretch
        />
        {switches}
      </div>
    );
  }
  return (
    <>
      <div className="border-line border-b p-5">
        <ChoiceCards
          label="Mode"
          value={mode}
          onChange={setMode}
          options={MODES.map(({ icon: Icon, value, label, description }) => ({
            value,
            label,
            description,
            picture: <Icon className="size-5" aria-hidden />,
          }))}
          className="grid-cols-3"
        />
      </div>
      <div>{switches}</div>
    </>
  );
}
