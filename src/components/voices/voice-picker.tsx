import { ChevronDown, TriangleAlert, WandSparkles } from "lucide-react";
import { Popover as Radix } from "radix-ui";
import { useState } from "react";
import { FieldBoundary, useFieldProps } from "@/components/ui/field";
import { controlLook } from "@/components/ui/input";
import { cn } from "@/lib/cn";
import { useLanguage, useProviderName } from "@/stores/hooks";
import { useSettings } from "@/stores/settings";
import { automaticVoice, chooseVoice, speaks, useVoice, useVoices } from "@/stores/voices";
import type { VoiceRef } from "@/types";
import { useConnection, useCurrentVoice, useSpeechService } from "./describe";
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
  // Where the user can choose a model, the voices speak the languages of that model.
  const hasModels = (useSpeechService(connectionId)?.models ?? []).length > 0;
  const listed = useVoice(chosen);
  const languageName = useLanguage(language)?.name ?? language;
  const problem = (text: string, modelId: string | null = null): VoiceProblem => ({ text, modelId });

  if (voices === null) return null;
  if (!connection) return problem("The provider of this voice was removed. Choose another voice.");
  if (listed && !listed.installed) return problem("This voice has to be downloaded first.", listed.modelId);
  if (listed && !speaks(listed, language)) {
    return problem(`This voice does not speak ${languageName}${hasModels ? " with the chosen model" : ""}.`);
  }
  if (listed || (!chosen && automaticVoice(voices, service, language))) return null;

  // The voices of a provider that cannot be used are not in the list.
  const isOnline = connection.kind !== "local" && connection.kind !== "windows";
  if (connection.status === "needs_setup") return problem(`${provider} is not set up yet, so it cannot speak.`);
  if (connection.kind === "open_ai_compatible") {
    return chosen ? null : problem(`${provider} does not list its voices. Type the id of one.`);
  }
  if (isOnline && localOnly) return problem(`${provider} is an online service, and you have switched those off.`);
  if (connection.status === "failed") return problem(`${provider} does not answer, so its voices are not known.`);
  if (chosen) return problem(`${provider} does not offer this voice any more.`);
  const missing = voices.find((voice) => voice.connectionId === service && !voice.installed && speaks(voice, language));
  if (missing) return problem(`A voice for ${languageName} has to be downloaded first.`, missing.modelId);
  const ways = hasModels ? "another model for the voice, another provider" : "another provider for the voice";
  return problem(`${provider} has no voice for ${languageName}. Choose ${ways}, or another language.`);
}

/** Chooses a voice for one language. The list opens next to the control, also in a narrow sidebar or a dialog. */
export function VoicePicker({ onChange, placeholder = "Choose a voice", label, disabled, className, ...list }: VoicePickerProps) {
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
        <span className={cn("min-w-0 truncate", !value && !automatic && "text-ink-3")}>
          {value ? name : automatic ? "Automatic" : placeholder}
        </span>
        {!value && automatic === true && current && <span className="min-w-0 truncate text-ink-3 text-xs">{current.name}</span>}
        <ChevronDown className="ml-auto size-3.5 shrink-0 text-ink-3" aria-hidden />
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          aria-label="Choose a voice"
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
