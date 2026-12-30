import { memo, type ReactNode } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { useProviderName } from "@/stores/hooks";
import type { Voice } from "@/types";
import { voiceFacts } from "./describe";
import { FavoriteButton } from "./favorite-button";
import { VoicePreviewButton } from "./preview-button";

export interface VoiceRowProps {
  voice: Voice;
  /** The language of the sample. */
  language: string;
  /** Drawn at the end, after the star. */
  end?: ReactNode;
  /** Inside a list that has its own keys the buttons are only for the mouse. */
  mouseOnly?: boolean;
  /** The user typed the id of this voice. The provider does not list it, so nothing more is known. */
  typed?: boolean;
  className?: string;
}

/** A voice in one compact row: listen, name, facts, favourite. For lists, pickers and the dashboard. */
export const VoiceRow = memo(function VoiceRow({ voice, language, end, mouseOnly, typed, className }: VoiceRowProps) {
  const provider = useProviderName(voice.connectionId);
  const tabIndex = mouseOnly ? -1 : undefined;
  return (
    <div className={cn("group flex h-11.5 min-w-0 items-center gap-2.5", className)}>
      <VoicePreviewButton voice={voice} language={language} tabIndex={tabIndex} />
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm">{typed ? t("Use “{name}”", { name: voice.name }) : voice.name}</p>
        <p className="truncate text-2xs text-ink-3">
          {typed ? t("Voice id on {provider}", { provider }) : [...voiceFacts(voice), provider].join(" · ")}
        </p>
      </div>
      {!typed && (
        <FavoriteButton
          voice={voice}
          tabIndex={tabIndex}
          className={cn(
            !voice.favorite &&
              "opacity-0 focus-visible:opacity-100 group-hover:opacity-100 group-data-[active=true]:opacity-100",
          )}
        />
      )}
      {end}
    </div>
  );
});
