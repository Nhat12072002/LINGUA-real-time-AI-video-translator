import { Scale, MicVocal, RotateCw, SearchX } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { joinWords } from "@/components/providers/services";
import { Button, IconButton } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { plural, t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { useBackend } from "@/stores/backend";
import { useLanguage } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import { findVoice, refreshVoices, sameVoice, speaks, useVoices } from "@/stores/voices";
import type { Voice, VoiceRef } from "@/types";
import { AiVoiceNote } from "./ai-voice-note";
import { useCurrentVoice, useHasSpeechModels } from "./describe";
import { filterVoices, NO_FILTER, type VoiceFilter } from "./filter";
import { COMPARISON_LIMIT, VoiceComparisonDialog } from "./voice-comparison";
import { VoiceFilters } from "./voice-filters";
import { VoiceGrid, VoiceGridSkeleton } from "./voice-grid";

export interface VoiceLibraryProps {
  /** The language of the filter, when something beside the library shows the same one. `null` is every language. */
  shownLanguage?: string | null;
  onShownLanguageChange?: (language: string | null) => void;
}

/**
 * All voices with search, filters and comparison. Fills the height of its parent: use it in `<Page layout="fill">`.
 * The cards are about the language of the filter, which starts with the target language.
 */
export function VoiceLibrary({ shownLanguage, onShownLanguageChange }: VoiceLibraryProps) {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const [own, setOwn] = useState<VoiceFilter>({ ...NO_FILTER, language: target });
  const filter = useMemo(() => (shownLanguage === undefined ? own : { ...own, language: shownLanguage }), [own, shownLanguage]);
  const language = filter.language ?? target;
  const { voices, error, loading } = useVoices();
  const connections = useBackend((backend) => backend.connections);
  const current = useCurrentVoice(language);
  const found = useMemo(() => filterVoices(voices ?? [], filter, connections), [voices, filter, connections]);

  const [compared, setCompared] = useState<readonly VoiceRef[]>([]);
  const [comparing, setComparing] = useState(false);
  const toggle = useCallback(
    ({ connectionId, voiceId }: Voice) =>
      setCompared((all) => {
        const voice = { connectionId, voiceId };
        return all.some((other) => sameVoice(other, voice)) ? all.filter((other) => !sameVoice(other, voice)) : [...all, voice];
      }),
    [],
  );
  // A comparison speaks one language, and the voices in it may not know the new one.
  useEffect(() => setCompared([]), [filter.language]);
  const setFilter = (next: VoiceFilter) => {
    setOwn(next);
    if (next.language !== filter.language) onShownLanguageChange?.(next.language);
  };
  const languageName = inSentence(useLanguage(language)?.name ?? language);
  const comparison = (voice: Voice) => {
    if (compared.some((other) => sameVoice(other, voice))) return { compared: true };
    if (!voice.installed) return { compareProblem: t("Download this voice to compare it") };
    if (!speaks(voice, language)) return { compareProblem: t("It does not speak {language}", { language: languageName }) };
    if (compared.length < COMPARISON_LIMIT) return { compareProblem: null };
    return { compareProblem: t("You can compare up to {limit} voices", { limit: COMPARISON_LIMIT }) };
  };

  if (!voices) {
    if (error) return <ErrorNotice error={error} onRetry={() => void refreshVoices()} />;
    return <VoiceGridSkeleton />;
  }
  if (voices.length === 0) {
    return (
      <EmptyState
        icon={MicVocal}
        title={t("No voices yet")}
        description={t("Connect a provider that can speak, or download the voices that run on this computer.")}
        action={
          <div className="flex gap-2">
            <Button variant="ghost" busy={loading} onClick={() => void refreshVoices()}>
              {t("Look again")}
            </Button>
            <OpenProviders />
          </div>
        }
        className="h-full"
      />
    );
  }
  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      <VoiceFilters voices={voices} value={filter} onChange={setFilter} />
      <div className="flex min-h-7 shrink-0 items-center gap-3">
        <p role="status" className="shrink-0 text-ink-2 text-xs tabular-nums">
          {plural(found.length, "{count} voice", "{count} voices")}
        </p>
        <AiVoiceNote className="min-w-0 flex-1" />
        <IconButton
          icon={RotateCw}
          label={t("Ask the providers for new voices")}
          size="sm"
          busy={loading}
          onClick={() => void refreshVoices()}
        />
      </div>
      {found.length > 0 ? (
        <VoiceGrid
          voices={found}
          language={language}
          onCompare={toggle}
          comparison={comparison}
          automatic={current.chosen ? undefined : current.voice}
          className="-mr-3 flex-1 pr-3"
        />
      ) : (
        <NothingFound voices={voices} filter={filter} languageName={languageName} onChange={setFilter} />
      )}
      {compared.length > 0 && (
        <div className="flex shrink-0 items-center gap-3 rounded-lg border border-line bg-raised py-2 pr-2 pl-4 shadow-raised">
          <Scale className="size-4 shrink-0 text-accent" aria-hidden />
          <p role="status" className="min-w-0 flex-1 truncate">
            {joinWords(compared.map((ref) => findVoice(voices, ref)?.name ?? ref.voiceId), "plain")}
            {compared.length === 1 && <span className="text-ink-2"> – {t("choose one more voice to compare")}</span>}
          </p>
          <Button size="sm" variant="ghost" onClick={() => setCompared([])}>
            {t("Clear")}
          </Button>
          <Button size="sm" variant="primary" disabled={compared.length < 2} onClick={() => setComparing(true)}>
            {t("Compare")}
          </Button>
        </div>
      )}
      <VoiceComparisonDialog
        open={comparing}
        onOpenChange={setComparing}
        voices={compared}
        onChange={setCompared}
        language={language}
      />
    </div>
  );
}

const OpenProviders = () => (
  <Button onClick={() => navigate({ page: "settings", section: "speech" })}>{t("Open voice providers")}</Button>
);

interface NothingFoundProps {
  voices: readonly Voice[];
  filter: VoiceFilter;
  languageName: string;
  onChange: (filter: VoiceFilter) => void;
}

/** Says which part of the search is the reason, and leads out of it. */
function NothingFound({ voices, filter, languageName, onChange }: NothingFoundProps) {
  const { language } = filter;
  const hasModels = useHasSpeechModels(useSettings(({ dubbing }) => dubbing.service.connectionId));
  if (language !== null && !voices.some((voice) => speaks(voice, language))) {
    return (
      <EmptyState
        icon={MicVocal}
        title={t("No voice speaks {language}", { language: languageName })}
        description={
          hasModels
            ? t("Another model for the voice or another provider may have one.")
            : t("Another provider may have one.")
        }
        action={
          <div className="flex gap-2">
            <Button variant="ghost" onClick={() => onChange({ ...filter, language: null })}>
              {t("Show all languages")}
            </Button>
            <OpenProviders />
          </div>
        }
        className="flex-1"
      />
    );
  }
  const onlyFavorites = JSON.stringify({ ...filter, language: null }) === JSON.stringify({ ...NO_FILTER, favorites: true });
  return (
    <EmptyState
      icon={SearchX}
      title={onlyFavorites ? t("No favourites yet") : t("No voice fits these filters")}
      description={
        onlyFavorites ? t("Mark a voice with the star, and you find it here.") : t("Try fewer filters or another word.")
      }
      action={
        <Button onClick={() => onChange({ ...NO_FILTER, language })}>
          {onlyFavorites ? t("Show all voices") : t("Clear filters")}
        </Button>
      }
      className="flex-1"
    />
  );
}
