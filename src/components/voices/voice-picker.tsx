import { ChevronDown, TriangleAlert, WandSparkles } from "lucide-react";
import { Popover as Radix } from "radix-ui";
import { useState } from "react";
import { FieldBoundary, useFieldProps } from "@/components/ui/field";
import { controlLook } from "@/components/ui/input";
import { sentences, t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { useLanguage, useProviderName } from "@/stores/hooks";
import { useSettings } from "@/stores/settings";
import { chooseVoice, speaks, useAutomaticVoice, useVoice, useVoices } from "@/stores/voices";
import type { VoiceRef } from "@/types";
import { useConnection, useCurrentVoice, useHasSpeechModels } from "./describe";
import { ModelDownload } from "./model-download";
import { VoicePreviewButton } from "./preview-button";
import { VoiceList, type VoiceListProps } from "./voice-list";

export interface VoicePickerProps extends Omit<VoiceListProps, "onChoose"> {
  onChange: (voice: VoiceRef | null) => void;
  /** Shown when no voice is chosen and "Automatic" is not a choice. */
  placeholder?: string;
  label?: string;
  disabled?: boolean;
  className?: string;
}

/** Why the voice for a language cannot speak right now, as a sentence, and the model that would help. */
export interface VoiceProblem {
  text: string;
  modelId: string | null;
}

/** `null` as the voice means the automatic choice. The answer is `null` when nothing is wrong. */
export function useVoiceProblem(chosen: VoiceRef | null, language: string): VoiceProblem | null {
  const { voices } = useVoices();
  const service = useSettings(({ dubbing }) => dubbing.service.connectionId);
  const localOnly = useSettings(({ privacy }) => privacy.localOnly);
  const connectionId = chosen?.connectionId ?? service;
  const connection = useConnection(connectionId);
  const provider = useProviderName(connectionId);
  const hasModels = useHasSpeechModels(connectionId);
  const listed = useVoice(chosen);
  const automatic = useAutomaticVoice(service, language);
  const languageName = inSentence(useLanguage(language)?.name ?? language);
  const problem = (text: string, modelId: string | null = null): VoiceProblem => ({ text, modelId });

  if (voices === null) return null;
  if (!connection) return problem(t("The provider of this voice was removed. Choose another voice."));
  if (listed && !listed.installed) return problem(t("This voice has to be downloaded first."), listed.modelId);
  if (listed && !speaks(listed, language)) {
    return problem(
      hasModels
        ? t("This voice does not speak {language} with the chosen model.", { language: languageName })
        : t("This voice does not speak {language}.", { language: languageName }),
    );
  }
  if (listed || (!chosen && automatic)) return null;

  // The voices of a provider that cannot be used are not in the list.
  const isOnline = connection.kind !== "local" && connection.kind !== "windows";
  if (connection.status === "needs_setup") {
    return problem(t("{provider} is not set up yet, so it cannot speak.", { provider }));
  }
  if (connection.kind === "open_ai_compatible") {
    return chosen ? null : problem(t("{provider} does not list its voices. Type the id of one.", { provider }));
  }
  if (isOnline && localOnly) {
    return problem(t("{provider} is an online service, and you have switched those off.", { provider }));
  }
  if (connection.status === "failed") {
    return problem(t("{provider} does not answer, so its voices are not known.", { provider }));
  }
  if (chosen) return problem(t("{provider} does not offer this voice any more.", { provider }));
  const missing = voices.find((voice) => voice.connectionId === service && !voice.installed && speaks(voice, language));
  if (missing) {
    return problem(t("A voice for {language} has to be downloaded first.", { language: languageName }), missing.modelId);
  }
  const noVoice = t("{provider} has no voice for {language}.", { provider, language: languageName });
  const help = hasModels
    ? t("Choose another model for the voice, another provider, or another language.")
    : t("Choose another provider for the voice, or another language.");
  return problem(sentences(noVoice, help));
}

/** Chooses a voice for one language. The list opens next to the control, also in a narrow sidebar or a dialog. */
export function VoicePicker({
  onChange,
  placeholder = t("Choose a voice"),
  label,
  disabled,
  className,
  ...list
}: VoicePickerProps) {
  const field = useFieldProps({ label, showsValue: true });
  const [open, setOpen] = useState(false);
  const { value, automatic, language } = list;
  const voice = useVoice(value);
  const { voices, error } = useVoices();
  const { voice: current } = useCurrentVoice(language);
  const found = useVoiceProblem(value, language);
  // An empty picker without "Automatic" waits for a choice, and nothing is wrong with that.
  const problem = value || automatic ? found : null;
  // A provider can name its voices with long codes. While the list is loading, the code would only confuse.
  const name = voice?.name ?? (voices === null && !error ? "…" : value?.voiceId);
  return (
    // Modal, because the wheel does not scroll a list inside a dialog otherwise.
    <Radix.Root open={open} onOpenChange={setOpen} modal>
      <Radix.Trigger
        {...field}
        role="combobox"
        aria-expanded={open}
        disabled={disabled}
        className={cn(
          controlLook,
          "flex h-8.5 w-full min-w-0 items-center gap-2 rounded-md pr-2.5 pl-3 text-left text-sm",
          className,
        )}
      >
        {problem && (
          <span title={problem.text} className="shrink-0">
            <TriangleAlert className="size-4 text-warning" aria-label={problem.text} />
          </span>
        )}
        {!value && automatic && <WandSparkles className="size-4 shrink-0 text-ink-2" aria-hidden />}
        {/* The name of the automatic voice behind it may be cut off, but not the word itself. */}
        <span className={cn("truncate", value || !automatic ? "min-w-0" : "shrink-0", !value && !automatic && "text-ink-3")}>
          {value ? name : automatic ? t("Automatic") : placeholder}
        </span>
        {!value && automatic === true && current && <span className="min-w-0 truncate text-ink-3 text-xs">{current.name}</span>}
        <ChevronDown className="ml-auto size-3.5 shrink-0 text-ink-3" aria-hidden />
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          aria-label={t("Choose a voice")}
          align="start"
          sideOffset={6}
          collisionPadding={8}
          className="fade-in-0 zoom-in-98 z-50 flex max-h-[min(420px,var(--radix-popover-content-available-height))] w-(--radix-popover-trigger-width) min-w-80 animate-in flex-col overflow-hidden rounded-lg bg-popup shadow-popup duration-120 focus-visible:outline-none"
        >
          <FieldBoundary>
            <VoiceList
              {...list}
              onChoose={(next) => {
                onChange(next);
                setOpen(false);
              }}
            />
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export interface LanguageVoicePickerProps {
  /** Without it: the target language of the settings. */
  language?: string;
  label?: string;
  /** The button to hear the voice. Switch it off next to `VoiceControls`, which has one. */
  preview?: boolean;
  className?: string;
}

/** The voice for a target language, saved in the settings, with a button to hear it and a word about what is wrong. */
export function LanguageVoicePicker({ language: wanted, label, preview = true, className }: LanguageVoicePickerProps) {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = wanted ?? target;
  const { chosen, voice } = useCurrentVoice(language);
  const problem = useVoiceProblem(chosen, language);
  return (
    <div className={cn("w-full min-w-0", className)}>
      <div className="flex min-w-0 items-center gap-1.5">
        <VoicePicker
          automatic
          label={label}
          language={language}
          value={chosen}
          onChange={(next) => void chooseVoice(language, next)}
        />
        {preview && voice?.installed && <VoicePreviewButton voice={voice} language={language} size="md" />}
      </div>
      {problem && <p className="mt-1.5 text-pretty text-warning text-xs">{problem.text}</p>}
      {problem?.modelId && <ModelDownload modelId={problem.modelId} className="mt-2" />}
    </div>
  );
}
