import { withMode } from "@/components/controls/mode";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Switch } from "@/components/ui/switch";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { LanguageVoicePicker } from "@/components/voices/voice-picker";
import { useLanguage } from "@/stores/hooks";
import { useSection, useSettings } from "@/stores/settings";
import type { OriginalAudio } from "@/types";

const ORIGINAL: Record<OriginalAudio, string> = {
  keep: "The sound of the video stays as it is.",
  duck: "The video gets quieter while it speaks.",
  mute: "The video is silent meanwhile.",
};

export function VoiceStep() {
  const [features, setFeatures] = useSection("features");
  const original = useSettings((settings) => settings.audio.originalAudio);
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = useLanguage(target)?.name ?? target;
  return (
    <Panel padded={false}>
      <SettingRow
        label="Speak the translation"
        description={`A voice reads every line in ${language}, a moment after it was said. ${ORIGINAL[original]}`}
      >
        <Switch
          checked={features.voice}
          onChange={(on) => void setFeatures(withMode(features, on ? "subtitles_and_voice" : "live_subtitles"))}
        />
      </SettingRow>
      {features.voice && (
        <SettingRow label="Voice" description="Automatic takes the first voice that knows your language." stacked>
          <LanguageVoicePicker className="max-w-120" />
        </SettingRow>
      )}
      <AiVoiceNote className="border-line border-t px-5 py-3.5" />
    </Panel>
  );
}
