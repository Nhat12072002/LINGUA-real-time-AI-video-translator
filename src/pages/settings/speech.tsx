import { VolumeOff } from "lucide-react";
import { Caution } from "@/components/controls/setting";
import { CapabilityMatrix } from "@/components/providers/capability-matrix";
import { ServiceChoice } from "@/components/providers/service-choice";
import { isLocal, useConnection, useProvider } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { useCurrentVoice } from "@/components/voices/describe";
import { VoiceControls } from "@/components/voices/voice-controls";
import { LanguageVoicePicker } from "@/components/voices/voice-picker";
import { useLanguage } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { updateSection, useSection, useSettings } from "@/stores/settings";
import { chooseVoice } from "@/stores/voices";
import { Column } from "./column";
import { SeeAlso } from "./see-also";

/** Every setting below works on its own, but nobody hears it. */
function VoiceIsOff() {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg border border-line bg-surface px-5 py-3.5 shadow-panel">
      <VolumeOff className="size-4 shrink-0 text-ink-2" aria-hidden />
      <p className="min-w-0 flex-1 basis-60 text-pretty text-ink-2">
        The translated voice is switched off. You can set everything up here first.
      </p>
      <Button size="sm" onClick={() => void updateSection("features", { voice: true })}>
        Switch the voice on
      </Button>
    </div>
  );
}

/** A chosen voice belongs to its provider, so it counts more than the choice in the list. */
function OtherProviderSpeaks({ target, language }: { target: string; language: string }) {
  const { chosen, voice } = useCurrentVoice(target);
  const selected = useConnection(useSettings(({ dubbing }) => dubbing.service.connectionId));
  const speaking = useConnection(chosen?.connectionId);
  const provider = useProvider(speaking?.kind);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  if (!chosen || !selected || !speaking || speaking.id === selected.id) return null;
  // The backend falls back to the selected provider then.
  if (localOnly && !isLocal(speaking, provider)) return null;
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-line border-b px-5 py-3.5 text-xs">
      <div className="min-w-0 flex-1 basis-60">
        <Caution>
          {speaking.name} speaks {language}, because you have chosen its voice “{voice?.name ?? chosen.voiceId}”.
        </Caution>
      </div>
      <Button size="sm" onClick={() => void chooseVoice(target, null)}>
        Use a voice of {selected.name}
      </Button>
    </div>
  );
}

const seconds = (ms: number) => (ms === 0 ? "Off" : `${(ms / 1000).toFixed(ms % 1000 === 0 ? 0 : 2).replace(/0$/, "")} s`);

/** A line needs a little time after the wait, or nothing would ever be spoken. */
const SHORTEST_LAG = 2000;
const shortestLag = (delayMs: number) => Math.ceil((delayMs + SHORTEST_LAG) / 1000) * 1000;

/** The tracks end at the same place as those of `VoiceControls`. */
const ALIGNED = "[&_output]:min-w-13!";

function Timing() {
  const [{ delayMs, catchUp, maxLagMs }, setDubbing] = useSection("dubbing");
  const least = shortestLag(delayMs);
  return (
    <Panel title="Keeping up with the video" padded={false}>
      <SettingRow
        label="Wait before speaking"
        description="Raise it when the voice comes before the picture, for example with a wireless screen."
        className={ALIGNED}
      >
        <Slider
          value={delayMs}
          min={0}
          max={10_000}
          step={250}
          format={seconds}
          onChange={(next) => void setDubbing({ delayMs: next, maxLagMs: Math.max(maxLagMs, shortestLag(next)) })}
        />
      </SettingRow>
      <SettingRow label="Catch up" description="Speaks a little faster when the voice falls behind the video.">
        <Switch checked={catchUp} onChange={(on) => void setDubbing({ catchUp: on })} />
      </SettingRow>
      <SettingRow
        label="Skip lines that are too late"
        description="A line that would start later than this after the original is not spoken. Its subtitle stays."
        className={ALIGNED}
      >
        <Slider
          value={Math.max(maxLagMs, least)}
          min={least}
          max={60_000}
          step={1000}
          format={(ms) => `${Math.round(ms / 1000)} s`}
          onChange={(next) => void setDubbing({ maxLagMs: next })}
        />
      </SettingRow>
    </Panel>
  );
}

export function SpeechSection() {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const voiceOn = useSettings((settings) => settings.features.voice);
  const identify = useSettings((settings) => settings.recognition.identifySpeakers);
  const [{ autoAssign }, setDubbing] = useSection("dubbing");
  const language = useLanguage(target)?.name ?? target;
  return (
    <Column>
      {!voiceOn && <VoiceIsOff />}
      <Panel title="Who speaks" padded={false}>
        <OtherProviderSpeaks target={target} language={language} />
        <ServiceChoice service="speech" />
      </Panel>
      <Panel
        title="Voice"
        padded={false}
        actions={
          <Button size="sm" onClick={() => navigate({ page: "voices" })}>
            Open the voice library
          </Button>
        }
      >
        <SettingRow label={`Voice for ${language}`} description="Every target language has a voice of its own.">
          <LanguageVoicePicker preview={false} />
        </SettingRow>
        <SettingRow
          label="A voice for every speaker"
          description={
            identify
              ? "LINGUA picks a voice that fits the original speaker. Voices you choose yourself stay."
              : "This has no effect now, because LINGUA does not tell speakers apart."
          }
        >
          <Switch checked={autoAssign} onChange={(on) => void setDubbing({ autoAssign: on })} />
        </SettingRow>
        <div className="border-line border-t">
          <VoiceControls />
        </div>
      </Panel>
      <AiVoiceNote className="px-1" />
      <Timing />
      <SeeAlso labels={["Tell speakers apart", "Play the voice on", "Original sound", "Models on this computer", "Providers"]} />
      <Panel title="Compare voice providers">
        <CapabilityMatrix service="speech" />
      </Panel>
    </Column>
  );
}
