import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { updateSettings, useSettings } from "@/stores/settings";
import type { Session } from "@/types";
import { PairLabel } from "@/components/pair-label";

const LIMIT = 3;

type Pair = Pick<Session, "sourceLanguage" | "targetLanguage">;
const keyOf = ({ sourceLanguage, targetLanguage }: Pair) => `${sourceLanguage}>${targetLanguage}`;

/** The languages of the last sessions, to go back to them with one click. The current pair is already on screen. */
export function RecentPairs({ sessions, className }: { sessions: readonly Session[]; className?: string }) {
  const sourceLanguage = useSettings((settings) => settings.recognition.sourceLanguage);
  const targetLanguage = useSettings((settings) => settings.translation.targetLanguage);
  const current = keyOf({ sourceLanguage, targetLanguage });
  const pairs = [...new Map(sessions.map((session): [string, Pair] => [keyOf(session), session])).entries()]
    .filter(([key]) => key !== current)
    .slice(0, LIMIT);
  if (pairs.length === 0) return null;

  const use = (pair: Pair) =>
    void updateSettings(({ recognition, translation }) => ({
      recognition: { ...recognition, sourceLanguage: pair.sourceLanguage },
      translation: { ...translation, targetLanguage: pair.targetLanguage },
    }));

  return (
    <div
      role="group"
      aria-label={t("Languages you used last")}
      className={cn("flex flex-wrap items-center gap-2 text-xs", className)}
    >
      <span className="text-ink-3">{t("Used last")}</span>
      {pairs.map(([key, pair]) => (
        <button
          key={key}
          type="button"
          onClick={() => use(pair)}
          className="flex h-7 max-w-full items-center rounded-full border border-line px-3 text-ink-2 transition-colors duration-150 ease-out hover:border-line-strong hover:bg-hover hover:text-ink"
        >
          <PairLabel source={pair.sourceLanguage} target={pair.targetLanguage} />
        </button>
      ))}
    </div>
  );
}
