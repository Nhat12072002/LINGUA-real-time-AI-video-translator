import { LoaderCircle, Play, Square } from "lucide-react";
import type { CSSProperties } from "react";
import { colorOf } from "@/components/avatar";
import { IconButton } from "@/components/ui/button";
import { t } from "@/i18n";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { playSample, speaks, stopSample, useSampleState } from "@/stores/voices";
import type { Voice } from "@/types";
import { ModelDownload } from "./model-download";

export interface VoicePreviewButtonProps {
  voice: Voice;
  /** The language of the sample. A voice that does not speak it uses its own first language. */
  language: string;
  /** Without it LINGUA takes a sentence of its own. */
  text?: string | null;
  size?: "sm" | "md";
  tabIndex?: number;
  className?: string;
}

/** The language in which a voice can be heard. */
export const sampleLanguage = (voice: Voice, wanted: string) =>
  speaks(voice, wanted) ? wanted : (voice.languages[0] ?? wanted);

/**
 * Plays a real sample of the provider, and stops it. Starting one voice ends the one before.
 * A voice that is not on this computer yet offers its download instead.
 */
export function VoicePreviewButton({ voice, language, text = null, size = "sm", tabIndex, className }: VoicePreviewButtonProps) {
  const state = useSampleState(voice);
  if (!voice.installed && voice.modelId) {
    return <ModelDownload modelId={voice.modelId} compact size={size} tabIndex={tabIndex} className={className} />;
  }
  const look = cn("rounded-full", size === "sm" ? "[&_svg]:size-2.5" : "[&_svg]:size-3.5", className);
  if (state === "idle") {
    return (
      <IconButton
        icon={Play}
        label={t("Listen to {name}", { name: voice.name })}
        variant="secondary"
        size={size}
        tabIndex={tabIndex}
        onClick={onFirstClick(() => void playSample(voice, sampleLanguage(voice, language), text))}
        // Each voice has a colour of its own, which makes a long list easier to look through.
        style={{ "--voice": colorOf(voice.name) } as CSSProperties}
        className={cn(
          "border-(--voice)/35 bg-(--voice)/16 text-(--voice) shadow-none hover:bg-(--voice)/28 [&_svg]:translate-x-px [&_svg]:fill-current",
          look,
        )}
      />
    );
  }
  const loading = state === "loading";
  return (
    <IconButton
      icon={loading ? LoaderCircle : Square}
      label={loading ? t("Cancel the sample of {name}", { name: voice.name }) : t("Stop {name}", { name: voice.name })}
      variant="secondary"
      size={size}
      tabIndex={tabIndex}
      onClick={onFirstClick(() => void stopSample())}
      // Teal means that sound is live right now.
      className={cn(look, loading ? "[&_svg]:size-3.5 [&_svg]:animate-spin" : "border-teal/50 bg-teal/13 text-teal hover:bg-teal/20 [&_svg]:fill-current")}
    />
  );
}
