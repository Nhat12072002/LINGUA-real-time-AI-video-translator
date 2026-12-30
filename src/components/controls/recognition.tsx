/** How LINGUA listens: where it cuts, what it takes for speech, and what it shows meanwhile. */
import { useLocalTranslation } from "@/components/models/local-translation";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { type Message, msg, sentences, t, tr } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { useSection } from "@/stores/settings";
import type { LatencyMode } from "@/types";
import { type CompactProps, Setting } from "./setting";

interface Speed {
  value: LatencyMode;
  label: Message;
  meaning: Message;
  /** Who translates when this computer does it and may choose the model. */
  local: Message;
}

const SPEEDS: Speed[] = [
  {
    value: "low_latency",
    label: msg("Fast"),
    meaning: msg("Translates short pieces. Subtitles come sooner, but long sentences are cut more often."),
    local: msg(
      "The quick models translate every language that has a pack on this computer, and the large model writes the others. The quick models get colloquial Vietnamese, Chinese, Japanese and Korean wrong more often.",
    ),
  },
  {
    value: "balanced",
    label: msg("Balanced"),
    meaning: msg("Waits for a short pause, and cuts very long sentences."),
    local: msg("The quick models translate the languages they are good at, and the large model writes the others."),
  },
  {
    value: "accuracy",
    label: msg("Accurate"),
    meaning: msg(
      "Waits for whole sentences, and takes the richest voice. The translation is better, and it comes later.",
    ),
    local: msg("The large model writes every line."),
  },
];

export function LatencyModeSetting({ compact }: CompactProps) {
  const [{ latencyMode }, setRecognition] = useSection("recognition");
  const translation = useLocalTranslation();
  const speed = SPEEDS.find(({ value }) => value === latencyMode);
  // With only one kind of model there is no choice to explain.
  const hasChoice = translation?.automatic && translation.large;
  const meaning = speed && sentences(tr(speed.meaning), hasChoice && tr(speed.local));
  return (
    <Setting compact={compact} label={t("Speed or accuracy")} description={meaning} note={compact && meaning}>
      <SegmentedControl
        value={latencyMode}
        options={SPEEDS.map(({ value, label }) => ({ value, label: tr(label) }))}
        onChange={(choice) => void setRecognition({ latencyMode: choice })}
        stretch={compact}
        size={compact ? "sm" : "md"}
      />
    </Setting>
  );
}

const percent = (value: number) => t("{percent}%", { percent: value });

/** The backend counts the other way round: a low threshold hears more. */
const toPercent = (threshold: number) => Math.round((1 - threshold) * 100);

export function VoiceSensitivitySetting({ compact }: CompactProps) {
  const [{ voiceThreshold }, setRecognition] = useSection("recognition");
  return (
    <Setting
      compact={compact}
      label={t("Voice sensitivity")}
      description={t("Raise it when quiet voices are missed. Lower it when music or noise is taken for speech.")}
    >
      <Slider
        value={toPercent(voiceThreshold)}
        min={10}
        max={90}
        step={5}
        onChange={(value) => void setRecognition({ voiceThreshold: (100 - value) / 100 })}
        format={percent}
      />
    </Setting>
  );
}

export function LivePreviewSetting({ compact }: CompactProps) {
  const [{ livePreview }, setRecognition] = useSection("recognition");
  // The last check knows more than the provider: a compatible server can run on this computer as well.
  const service = useBackend(({ setup }) => setup.status?.recognition.provider);
  const cloud = service?.isLocal === false;
  return (
    <Setting
      compact={compact}
      inline
      label={t("Live text")}
      description={t(
        "Shows a sentence while it is still being spoken. With the quick translation you see its translation as well.",
      )}
      note={
        cloud &&
        t("Only with recognition on this computer, because {service} would charge for every attempt.", {
          service: service.name,
        })
      }
    >
      <Switch
        checked={livePreview && !cloud}
        disabled={cloud}
        onChange={(on) => void setRecognition({ livePreview: on })}
      />
    </Setting>
  );
}

export function SpeakersSetting({ compact }: CompactProps) {
  const [{ identifySpeakers }, setRecognition] = useSection("recognition");
  return (
    <Setting
      compact={compact}
      inline
      label={t("Tell speakers apart")}
      description={t(
        "Recognises voices, so that every speaker can have a name and a voice. This always happens on this computer.",
      )}
    >
      <Switch checked={identifySpeakers} onChange={(on) => void setRecognition({ identifySpeakers: on })} />
    </Setting>
  );
}
