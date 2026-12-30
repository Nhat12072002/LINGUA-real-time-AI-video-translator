import { Scale } from "lucide-react";
import { useState } from "react";
import { Flag } from "@/components/flag";
import { isLastOne } from "@/components/controls/mode";
import { Setting } from "@/components/controls/setting";
import { chooseService, connectionName, describeService, isLocal } from "@/components/providers/services";
import { SetupNeed } from "@/components/providers/setup-need";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Panel } from "@/components/ui/panel";
import { Skeleton } from "@/components/ui/progress";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { useCurrentVoice, voiceFacts } from "@/components/voices/describe";
import { filterVoices } from "@/components/voices/filter";
import { VoicePreviewButton } from "@/components/voices/preview-button";
import { VoiceComparisonDialog } from "@/components/voices/voice-comparison";
import { LanguageVoicePicker, useVoiceProblem, VoicePicker } from "@/components/voices/voice-picker";
import { t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { useBackend } from "@/stores/backend";
import { useLanguage, useProviderName } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSection, useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import { chooseVoice, refOf, sameVoice, useAutomaticVoice, useVoices } from "@/stores/voices";
import type { Voice, VoiceRef } from "@/types";

export interface CurrentVoiceProps {
  /** The language that the library shows. */
  language: string;
  onShowLanguage: (language: string) => void;
  /** The voices of the speakers stand next to this, with the switch for them. */
  speakersShown: boolean;
}

/** Who speaks a language, and everything that decides about it. */
export function CurrentVoice({ language, onShowLanguage, speakersShown }: CurrentVoiceProps) {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const targetName = inSentence(useLanguage(target)?.name ?? target);
  const shown = useLanguage(language);
  const { chosen, voice } = useCurrentVoice(language);
  const problem = useVoiceProblem(chosen, language);
  return (
    <Panel
      title={t("Voice for {language}", { language: inSentence(shown?.name ?? language) })}
      actions={<Flag country={shown?.flag} />}
    >
      <div className="flex flex-col gap-3.5">
        {!problem && <WhoSpeaks language={language} />}
        <Choice language={language} />
        {!chosen && <ProviderOfAutomaticVoice />}
        {voice && !problem && <Compare voice={voice} language={language} />}
        {language !== target && (
          <div className="text-ink-2 text-xs">
            <p>{t("You translate into {language} at the moment.", { language: targetName })}</p>
            <Button size="sm" variant="ghost" className="-ml-2.5 text-accent hover:text-accent" onClick={() => onShowLanguage(target)}>
              {t("Show the voice for {language}", { language: targetName })}
            </Button>
          </div>
        )}
        <div className="flex flex-col gap-3 border-line border-t pt-3.5">
          <SpeakSwitch />
          {!speakersShown && <SpeakersSwitch />}
        </div>
      </div>
    </Panel>
  );
}

function WhoSpeaks({ language }: { language: string }) {
  const { voices } = useVoices();
  const { voice, connectionId } = useCurrentVoice(language);
  const provider = useProviderName(connectionId);
  if (!voice) {
    if (voices) return null;
    return (
      <div className="fade-in fill-mode-backwards flex animate-in items-center gap-3 delay-300">
        <Skeleton className="size-8.5 rounded-full" />
        <div className="flex-1 space-y-2">
          <Skeleton className="h-4 w-1/2" />
          <Skeleton className="h-3 w-3/4" />
        </div>
      </div>
    );
  }
  return (
    <div className="flex items-start gap-3">
      <VoicePreviewButton voice={voice} language={language} size="md" className="mt-0.5" />
      <div className="min-w-0 flex-1">
        <p className="wrap-anywhere line-clamp-2 font-semibold text-lg leading-5.5" title={voice.name}>
          {voice.name}
        </p>
        <p className="text-pretty text-ink-2 text-xs">
          {[...voiceFacts(voice).map((fact) => fact.replaceAll(" ", "\u00a0")), provider].join("\u00a0· ")}
        </p>
      </div>
    </div>
  );
}

/** Starts with the current voice and other favourites, so that one click is enough to hear a difference. */
function Compare({ voice, language }: { voice: Voice; language: string }) {
  const { voices } = useVoices();
  const [open, setOpen] = useState(false);
  const [compared, setCompared] = useState<VoiceRef[]>([]);
  const start = () => {
    const rivals = filterVoices(voices ?? [], { language, favorites: true, available: true });
    setCompared([voice, ...rivals.filter((other) => !sameVoice(other, voice))].slice(0, 3).map(refOf));
    setOpen(true);
  };
  return (
    <>
      <Button icon={Scale} onClick={start}>
        {t("Compare with other voices")}
      </Button>
      <VoiceComparisonDialog open={open} onOpenChange={setOpen} voices={compared} onChange={setCompared} language={language} />
    </>
  );
}

/** The voice that the engine takes while the chosen one cannot speak: of the same provider, else of the general one. */
function useSubstitute(chosen: VoiceRef | null, language: string): Voice | undefined {
  const service = useSettings((settings) => settings.dubbing.service.connectionId);
  const general = useAutomaticVoice(service, language);
  const own = useAutomaticVoice(chosen?.connectionId ?? service, language);
  return chosen ? (own ?? general) : undefined;
}

/** The picker, and the shortest way out when the voice cannot speak. */
function Choice({ language }: { language: string }) {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const { chosen, connectionId } = useCurrentVoice(language);
  const problem = useVoiceProblem(chosen, language);
  const { status } = useSetup();
  // The check is only about the target language.
  const state = language === target ? status?.speech : undefined;
  // The last answer can be about the provider that was selected before.
  const answer = !state?.provider || state.provider.connectionId === connectionId ? state : undefined;
  const substitute = useSubstitute(chosen, language);
  // A missing model is offered by the picker itself.
  if (answer && !answer.ready && answer.missingModels.length === 0 && !problem?.modelId) {
    return (
      <>
        <VoicePicker
          automatic
          label={t("Voice##one voice of the list")}
          language={language}
          value={chosen}
          onChange={(next) => void chooseVoice(language, next)}
        />
        <SetupNeed state={answer} />
      </>
    );
  }
  return (
    <div>
      <LanguageVoicePicker language={language} label={t("Voice##one voice of the list")} preview={false} />
      {problem && substitute && state?.ready !== false && (
        <p className="mt-1.5 text-pretty text-ink-2 text-xs">
          {t("Until then, {name} speaks.", { name: substitute.name })}
        </p>
      )}
      {problem && !problem.modelId && (
        <Button size="sm" className="mt-2" onClick={() => navigate({ page: "settings", section: "speech" })}>
          {t("Open voice providers")}
        </Button>
      )}
    </div>
  );
}

/** A chosen voice brings its provider. Only without one the user decides whose voices LINGUA takes. */
function ProviderOfAutomaticVoice() {
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  const selected = useSettings((settings) => settings.dubbing.service.connectionId);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const options = connections.flatMap((connection) => {
    const provider = providers.find(({ kind }) => kind === connection.kind);
    if (!describeService(provider, "speech")) return [];
    const local = isLocal(connection, provider);
    const blocked = localOnly && !local;
    const place = local ? t("On this computer") : t("Cloud");
    const description = blocked
      ? t("Not allowed by your privacy settings")
      : connection.status === "needs_setup"
        ? t("Not set up yet")
        : place;
    return [{ value: connection.id, label: connectionName(connection), description, disabled: blocked }];
  });
  return (
    <Field label={t("Automatic takes a voice of")} help={t("Your favourites come first.")}>
      <Select
        value={selected}
        options={options}
        placeholder={t("Choose a provider")}
        onChange={(connectionId) => void chooseService("speech", { connectionId, model: null })}
      />
    </Field>
  );
}

function SpeakSwitch() {
  const [features, setFeatures] = useSection("features");
  const last = isLastOne(features, "voice");
  const note = last
    ? t("Stays on, because the subtitles are switched off.")
    : features.voice
      ? t("LINGUA speaks the translation.")
      : t("Off. LINGUA shows only subtitles.");
  return (
    <Setting compact inline label={t("Translated voice")} note={note}>
      <Switch checked={features.voice} disabled={last} onChange={(voice) => void setFeatures({ voice })} />
    </Setting>
  );
}

/** With this on, the voice above speaks only for a part of the people. */
function SpeakersSwitch() {
  const [{ autoAssign }, setDubbing] = useSection("dubbing");
  const identify = useSettings((settings) => settings.recognition.identifySpeakers);
  const { models } = useVoices();
  const needsModel = models.some(({ kind, installed }) => kind === "speaker_identification" && !installed);
  // Speakers that nobody tells apart all get the same voice.
  if (!identify || needsModel) return null;
  const note = autoAssign
    ? t("LINGUA gives every speaker a voice that fits. The one above comes first.")
    : t("Off. The voice above speaks for everybody.");
  return (
    <Setting compact inline label={t("A voice for every speaker")} note={note}>
      <Switch checked={autoAssign} onChange={(next) => void setDubbing({ autoAssign: next })} />
    </Setting>
  );
}
