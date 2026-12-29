import { Check, Globe, Info, Scale, WandSparkles } from "lucide-react";
import { memo, type ReactNode } from "react";
import { Badge } from "@/components/ui/badge";
import { Button, IconButton } from "@/components/ui/button";
import { Popover } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { useLanguage, useProviderName } from "@/stores/hooks";
import { useSettings } from "@/stores/settings";
import { chooseVoice, sameVoice, speaks } from "@/stores/voices";
import type { Voice } from "@/types";
import { toWords, useConnection, useLanguageNames, voiceFacts } from "./describe";
import { FavoriteButton } from "./favorite-button";
import { ModelDownload } from "./model-download";
import { VoicePreviewButton } from "./preview-button";

const TRAITS_SHOWN = 3;
const LANGUAGES_SHOWN = 2;

export interface VoiceCardProps {
  voice: Voice;
  /** The language the card is about: for the sample and for "Use for …". */
  language: string;
  /** Adds a button that puts the voice into a comparison, or takes it out. */
  onCompare?: (voice: Voice) => void;
  /** It is part of the comparison. */
  compared?: boolean;
  /** Why it cannot be added right now. */
  compareProblem?: string | null;
  /** LINGUA takes this voice for the language, because the user has chosen none. */
  automatic?: boolean;
  className?: string;
}

/** One voice of the library, with everything that helps to choose it. */
export const VoiceCard = memo(function VoiceCard({
  voice,
  language,
  onCompare,
  compared = false,
  compareProblem = null,
  automatic = false,
  className,
}: VoiceCardProps) {
  const provider = useProviderName(voice.connectionId);
  const inUse = useSettings(({ dubbing }) => sameVoice(dubbing.voices[language], voice));
  const names = useLanguageNames(voice, language);
  const facts = voiceFacts(voice);
  return (
    <article
      aria-label={voice.name}
      className={cn(
        "flex min-w-0 flex-col rounded-lg border bg-surface p-4 shadow-panel transition-[border-color,translate] duration-150 ease-out hover:-translate-y-0.5",
        inUse || automatic ? "border-accent/60" : "border-line hover:border-line-strong",
        className,
      )}
    >
      <header className="flex items-start gap-3">
        <VoicePreviewButton voice={voice} language={language} size="md" />
        <div className="min-w-0 flex-1">
          <h3 className="wrap-anywhere line-clamp-2 font-semibold text-md leading-5" title={voice.name}>
            {voice.name}
          </h3>
          <p className="truncate text-ink-2 text-xs">{provider}</p>
        </div>
        <div className="-mt-1 -mr-1.5 -ml-1.5 flex shrink-0">
          {onCompare && (
            <IconButton
              icon={Scale}
              label={compareProblem ?? (compared ? "Remove from the comparison" : "Compare with other voices")}
              pressed={compared}
              disabled={compareProblem !== null}
              size="sm"
              onClick={() => onCompare(voice)}
              className={cn("text-ink-3", compared && "bg-accent/14 text-accent hover:bg-accent/20 hover:text-accent")}
            />
          )}
          <FavoriteButton voice={voice} />
        </div>
      </header>

      <div className="mt-3 flex flex-1 flex-col gap-2">
        {voice.description && (
          <p dir="auto" className="line-clamp-2 text-pretty text-ink-2 text-xs">
            {voice.description}
          </p>
        )}
        {(automatic || facts.length > 0 || voice.tags.length > 0) && (
          <ul className="flex flex-wrap gap-1 *:flex" aria-label="About this voice">
            {automatic && (
              <li>
                <Badge tone="accent" icon={WandSparkles}>
                  Automatic choice
                </Badge>
              </li>
            )}
            {facts.map((fact) => (
              <li key={fact}>
                <Badge className="text-ink">{fact}</Badge>
              </li>
            ))}
            {voice.tags.slice(0, automatic ? 1 : TRAITS_SHOWN).map((tag) => (
              <li key={tag} className="min-w-0">
                <Badge className="max-w-40">
                  <span className="truncate">{toWords(tag)}</span>
                </Badge>
              </li>
            ))}
          </ul>
        )}
        <p className="flex min-w-0 items-center gap-1.5 text-ink-3 text-xs">
          <Globe className="size-3.5 shrink-0" aria-hidden />
          <span className="truncate">{names.slice(0, LANGUAGES_SHOWN).join(", ") || "Many languages"}</span>
          {names.length > LANGUAGES_SHOWN && <span className="shrink-0">+{names.length - LANGUAGES_SHOWN} more</span>}
        </p>
      </div>

      <footer className="mt-3.5 flex min-h-7 items-center gap-2">
        <div className="min-w-0 flex-1">
          <Action voice={voice} language={language} inUse={inUse} />
        </div>
        {voice.license && <span className="max-w-24 truncate text-2xs text-ink-3" title={`Licence: ${voice.license}`}>{voice.license}</span>}
        <Popover
          label={`Details of ${voice.name}`}
          align="end"
          trigger={<IconButton icon={Info} label={`Details of ${voice.name}`} size="sm" className="-mr-1.5 text-ink-3" />}
          className="w-80"
        >
          <VoiceDetails voice={voice} language={language} />
        </Popover>
      </footer>
    </article>
  );
});

/** What the user can do with the voice right now, or why nothing. */
function Action({ voice, language, inUse }: { voice: Voice; language: string; inUse: boolean }) {
  const name = useLanguage(language)?.name ?? language;
  // Also for the chosen voice, because another one speaks until it is there.
  if (!voice.installed && voice.modelId) return <ModelDownload modelId={voice.modelId} />;
  if (inUse) {
    return (
      <div className="flex min-w-0 items-center gap-1">
        <span className="flex min-w-0 items-center gap-1.5 font-medium text-accent text-xs">
          <Check className="size-3.5 shrink-0" aria-hidden />
          <span className="truncate">In use for {name}</span>
        </span>
        <Button size="sm" variant="ghost" onClick={() => void chooseVoice(language, null)} title="LINGUA then chooses the voice">
          Stop using
        </Button>
      </div>
    );
  }
  if (!speaks(voice, language)) return <p className="truncate text-ink-3 text-xs">Does not speak {name}</p>;
  return (
    <Button size="sm" onClick={() => void chooseVoice(language, voice)} className="max-w-full">
      <span className="truncate">Use for {name}</span>
    </Button>
  );
}

const Fact = ({ name, children }: { name: string; children: ReactNode }) => (
  <div>
    <dt className="text-2xs text-ink-3">{name}</dt>
    <dd className="select-text text-pretty text-xs">{children}</dd>
  </div>
);

/** Everything that is known about a voice, without limits. */
function VoiceDetails({ voice, language }: { voice: Voice; language: string }) {
  const connection = useConnection(voice.connectionId);
  const provider = useProviderName(voice.connectionId);
  const names = useLanguageNames(voice, language);
  const facts = voiceFacts(voice);
  // Several accounts can belong to one provider, and one model on this computer has several voices.
  const source = voice.providerName && voice.providerName !== provider ? `${voice.providerName}, ${provider}` : provider;
  return (
    <div className="flex flex-col gap-3">
      <div>
        <h4 className="font-semibold">{voice.name}</h4>
        {voice.description && (
          <p dir="auto" className="mt-0.5 select-text text-pretty text-ink-2 text-xs">
            {voice.description}
          </p>
        )}
      </div>
      <dl className="flex flex-col gap-2.5">
        <Fact name="From">
          {source}
          {connection?.kind === "local" || connection?.kind === "windows" ? ". Works without internet." : ""}
        </Fact>
        {facts.length > 0 && <Fact name="Voice">{facts.join(", ")}</Fact>}
        {voice.tags.length > 0 && <Fact name="Traits">{voice.tags.map(toWords).join(", ")}</Fact>}
        {voice.styles.length > 0 && <Fact name="Speaking styles">{voice.styles.map(toWords).join(", ")}</Fact>}
        <Fact name="Languages">{names.join(", ") || "Every language of its model"}</Fact>
        {voice.license && <Fact name="Licence">{voice.license}</Fact>}
      </dl>
    </div>
  );
}
