import { TriangleAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { joinWords } from "@/components/providers/services";
import { ExternalLink } from "@/components/ui/external-link";
import { Popover } from "@/components/ui/popover";
import { interfaceLanguage, t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { formatBytes, formatLanguage } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { knows } from "./describe";

const STEPS = [1, 2, 3, 4, 5];

/** A value from 1 to 5 as small bars. */
export function Rating({ label, value }: { label: string; value: number }) {
  return (
    <span
      role="img"
      aria-label={t("{label}: {value} of 5", { label, value })}
      className="inline-flex items-center gap-1.5"
    >
      <span aria-hidden>{label}</span>
      <span aria-hidden className="flex gap-0.5">
        {STEPS.map((step) => (
          <span key={step} className={cn("h-2.5 w-1 rounded-full", step <= value ? "bg-ink-2" : "bg-line-strong")} />
        ))}
      </span>
    </span>
  );
}

/** A button that lists the languages. Their number would differ from the description, which counts those LINGUA lacks. */
export function LanguageList({ codes }: { codes: readonly string[] }) {
  const languages = useBackend((backend) => backend.languages);
  const names = codes
    .map((code) => formatLanguage(code, languages))
    .sort((a, b) => a.localeCompare(b, interfaceLanguage()));
  const [first] = names;
  if (first === undefined) return <span>{t("Any language")}</span>;
  if (names.length === 1) return <span>{t("{language} only", { language: inSentence(first) })}</span>;
  return (
    <Popover
      label={t("Languages")}
      className="w-80"
      trigger={
        <button
          type="button"
          className="rounded-sm underline decoration-line-strong underline-offset-3 transition-colors duration-150 hover:text-ink"
        >
          {t("Languages")}
        </button>
      }
    >
      <p className="mb-1.5 font-medium">{t("Knows these languages")}</p>
      <p className="select-text text-ink-2 text-xs">{joinWords(names, "plain")}</p>
    </Popover>
  );
}

/** The language that is chosen right now, when the model does not know it. */
function useUnknownLanguage(model: LocalModel): string | null {
  return useBackend(({ settings, languages }) => {
    const listens = model.kind === "recognition" || model.kind === "instant_text";
    const code = listens ? settings.recognition.sourceLanguage : settings.translation.targetLanguage;
    return code === null || knows(model, code) ? null : formatLanguage(code, languages);
  });
}

/** Two violet links in every row would draw more attention than the button. */
const quiet = "text-ink-3 transition-colors duration-150 hover:text-ink";

/** Size, languages, licence and origin in one quiet line. */
export function ModelFacts({ model }: { model: LocalModel }) {
  const unknown = useUnknownLanguage(model);
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-ink-3 text-xs">
      <span className="tabular-nums">{formatBytes(model.downloadBytes)}</span>
      <LanguageList codes={model.languages} />
      {unknown && (
        <span className="inline-flex items-center gap-1 text-warning">
          <TriangleAlert className="size-3.5" aria-hidden />
          {t("Does not know {language}", { language: inSentence(unknown) })}
        </span>
      )}
      <Rating label={t("Speed")} value={model.speed} />
      <Rating label={t("Quality")} value={model.quality} />
      {model.licenseUrl ? (
        <ExternalLink href={model.licenseUrl} className={quiet}>{model.license}</ExternalLink>
      ) : (
        <span>{model.license}</span>
      )}
      <ExternalLink href={model.sourceUrl} className={quiet}>{t("Model page")}</ExternalLink>
    </div>
  );
}
