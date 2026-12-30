import { AppWindow, Captions, ChevronDown, Languages, type LucideIcon, Users, Volume2 } from "lucide-react";
import { Collapsible } from "radix-ui";
import type { ReactNode } from "react";
import { ModeControl } from "@/components/controls/mode-control";
import { OverlayControls } from "@/components/controls/overlay-controls";
import { OriginalSoundSetting, OutputDeviceSetting } from "@/components/controls/playback";
import { LatencyModeSetting } from "@/components/controls/recognition";
import { ContextLinesSetting, TranslationStyleSetting } from "@/components/controls/translation";
import { SubtitleQuickSettings } from "@/components/subtitles/SubtitleAppearance";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { useCurrentVoice } from "@/components/voices/describe";
import { SpeakerVoices } from "@/components/voices/speaker-voices";
import { VoiceControls } from "@/components/voices/voice-controls";
import { LanguageVoicePicker } from "@/components/voices/voice-picker";
import { type Message, msg, t, tr } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { updateSection, useSettings } from "@/stores/settings";
import type { LatencyMode } from "@/types";
import { type SectionName, useSection } from "./sidebar-state";

interface SectionProps {
  name: SectionName;
  title: string;
  icon: LucideIcon;
  /** The most important setting inside, visible also while the section is closed. */
  summary: ReactNode;
  /** Open until the user decides otherwise. */
  standard?: boolean;
  children: ReactNode;
}

function Section({ name, title, icon: Icon, summary, standard = false, children }: SectionProps) {
  const [isOpen, setOpen] = useSection(name, standard);
  return (
    <Collapsible.Root open={isOpen} onOpenChange={setOpen} className="border-line border-t">
      <h2>
        <Collapsible.Trigger className="group flex h-11 w-full items-center gap-2.5 px-5 text-left transition-colors duration-150 ease-out hover:bg-hover/45 focus-visible:-outline-offset-2">
          <Icon className="size-4 shrink-0 text-ink-2" aria-hidden />
          <span className="shrink-0 font-medium">{title}</span>
          <span className="min-w-0 flex-1 truncate text-right text-ink-3 text-xs">{summary}</span>
          <ChevronDown
            className="-rotate-90 size-3.5 shrink-0 text-ink-3 transition-transform duration-150 ease-out group-data-[state=open]:rotate-0"
            aria-hidden
          />
        </Collapsible.Trigger>
      </h2>
      <Collapsible.Content className="flex flex-col gap-3.5 px-5 pt-1.5 pb-5">{children}</Collapsible.Content>
    </Collapsible.Root>
  );
}

/** What people change while they watch. Everything else is in the settings. */
export function Sidebar() {
  return (
    <aside
      aria-label={t("Session controls")}
      className="fade-in-0 flex w-76 shrink-0 animate-in flex-col overflow-y-auto border-line border-l bg-surface duration-150"
    >
      <div className="px-5 pt-6 pb-5">
        <ModeControl compact />
      </div>
      <Look />
      <SubtitleWindow />
      <Voice />
      <Speakers />
      <Translation />
    </aside>
  );
}

function Look() {
  const size = useSettings((settings) => settings.subtitles.fontSize);
  const hasSubtitles = useSettings(({ features }) => features.originalSubtitles || features.translatedSubtitles);
  return (
    <Section
      name="look"
      title={t("Subtitle look")}
      icon={Captions}
      summary={t("{pixels} px", { pixels: formatNumber(size) })}
      standard={hasSubtitles}
    >
      <SubtitleQuickSettings />
    </Section>
  );
}

function SubtitleWindow() {
  const { visible, locked } = useSettings((settings) => settings.overlay);
  return (
    <Section
      name="window"
      title={t("Subtitle window")}
      icon={AppWindow}
      summary={!visible ? t("Hidden") : locked ? t("Locked") : t("Shown")}
    >
      <OverlayControls compact />
    </Section>
  );
}

function Voice() {
  const isOn = useSettings((settings) => settings.features.voice);
  return (
    <Section
      name="voice"
      title={t("Voice")}
      icon={Volume2}
      summary={isOn ? <VoiceName /> : t("Off##the voice")}
      standard={isOn}
    >
      {isOn ? (
        <>
          <Field label={t("Voice##one voice of the list")}>
            <LanguageVoicePicker preview={false} />
          </Field>
          <VoiceControls compact />
          <OriginalSoundSetting compact />
          <OutputDeviceSetting compact />
        </>
      ) : (
        <>
          <p className="text-pretty text-ink-2 text-xs">
            {t("LINGUA can speak the translation, so that you do not have to read.")}
          </p>
          <Button size="sm" className="self-start" onClick={() => void updateSection("features", { voice: true })}>
            {t("Switch voice on")}
          </Button>
        </>
      )}
      <AiVoiceNote />
    </Section>
  );
}

/** A component of its own, because it loads the list of voices. */
function VoiceName() {
  const { voice } = useCurrentVoice(useSettings((settings) => settings.translation.targetLanguage));
  return voice?.name;
}

function Speakers() {
  const count = useBackend((backend) => backend.speakers.length);
  const identify = useSettings((settings) => settings.recognition.identifySpeakers);
  return (
    <Section
      name="speakers"
      title={t("Speakers")}
      icon={Users}
      summary={!identify ? t("Off##telling speakers apart") : count > 0 && count}
    >
      <SpeakerVoices />
    </Section>
  );
}

const SPEEDS: Record<LatencyMode, Message> = {
  low_latency: msg("Fast"),
  balanced: msg("Balanced"),
  accuracy: msg("Accurate"),
};

function Translation() {
  const speed = useSettings((settings) => settings.recognition.latencyMode);
  return (
    <Section name="translation" title={t("Translation")} icon={Languages} summary={tr(SPEEDS[speed])}>
      <LatencyModeSetting compact />
      <TranslationStyleSetting compact />
      <ContextLinesSetting compact />
    </Section>
  );
}
