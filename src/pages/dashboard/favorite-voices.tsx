import { Star } from "lucide-react";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Panel } from "@/components/ui/panel";
import { Skeleton } from "@/components/ui/progress";
import { VoiceRow } from "@/components/voices/voice-row";
import { t } from "@/i18n";
import { useSettings } from "@/stores/settings";
import { refreshVoices, speaks, useVoices, voiceKey } from "@/stores/voices";
import { More } from "./more";

const LIMIT = 4;

/** The starred voices, the ones for the current language first. */
export function FavoriteVoices() {
  const { voices, error } = useVoices();
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const favorites = voices?.filter((voice) => voice.favorite) ?? [];
  const useful = favorites.filter((voice) => speaks(voice, target));
  const shown = [...useful, ...favorites.filter((voice) => !speaks(voice, target))].slice(0, LIMIT);
  return (
    <Panel title={t("Favourite voices")} padded={false} actions={<More label={t("Library")} to={{ page: "voices" }} />}>
      <div className="px-5 py-2">
        {error && <ErrorNotice compact error={error} onRetry={() => void refreshVoices()} className="my-2" />}
        {!voices && !error && <Skeleton className="fade-in-0 fill-mode-backwards my-2 h-9 animate-in delay-300" />}
        {voices && shown.length === 0 && (
          <p className="flex gap-3 py-2 text-pretty text-ink-2 text-xs">
            <Star className="mt-0.5 size-4 shrink-0 text-ink-3" aria-hidden />
            {t("Listen to the voices in the library and give the ones you like a star. You find them here again.")}
          </p>
        )}
        {shown.map((voice) => (
          <VoiceRow key={voiceKey(voice)} voice={voice} language={speaks(voice, target) ? target : (voice.languages[0] ?? target)} />
        ))}
      </div>
    </Panel>
  );
}
