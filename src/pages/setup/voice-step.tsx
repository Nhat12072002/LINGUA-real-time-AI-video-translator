import { withMode } from "@/components/controls/mode";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Switch } from "@/components/ui/switch";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { LanguageVoicePicker } from "@/components/voices/voice-picker";
import { type Message, msg, t, tr } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { useLanguage } from "@/stores/hooks";
import { useSection, useSettings } from "@/stores/settings";
import type { OriginalAudio } from "@/types";

const ORIGINAL: Record<OriginalAudio, Message> = {
  keep: msg("The sound of the video stays as it is."),
  duck: msg("The video gets quieter while it speaks."),
  mute: msg("The video is silent meanwhile."),
};

export function VoiceStep() {
  const [features, setFeatures] = useSection("features");
  const original = useSettings((settings) => settings.audio.originalAudio);
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = inSentence(useLanguage(target)?.name ?? target);
  return (
    <Panel padded={false}>
      <SettingRow
        label={t("Speak the translation")}
        description={t("A voice reads every line in {language}, a moment after it was said. {original}", {
          language,
          original: tr(ORIGINAL[original]),
        })}
      >
        <Switch
          checked={features.voice}
          onChange={(on) => void setFeatures(withMode(features, on ? "subtitles_and_voice" : "live_subtitles"))}
        />
      </SettingRow>
      {features.voice && (
        <SettingRow label={t("Voice##one voice of the list")} description={t("Automatic takes a voice that speaks your language.")} stacked>
          <LanguageVoicePicker className="max-w-120" />
        </SettingRow>
      )}
      <AiVoiceNote className="border-line border-t px-5 py-3.5" />
    </Panel>
  );
}
