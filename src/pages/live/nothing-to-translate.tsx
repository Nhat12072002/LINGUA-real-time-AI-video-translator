import { Info } from "lucide-react";
import { translateInto } from "@/components/language-pair";
import { useLocalModels } from "@/components/models/store";
import { languagesOf, nameSpoken } from "@/components/providers/language-support";
import { useConnection, useProvider } from "@/components/providers/services";
import { isOriginalOnly, isSpeaking, isTargetLanguage } from "@/components/transcript/line";
import { Button } from "@/components/ui/button";
import { sentenceGap, sentences, t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { formatLanguage } from "@/lib/format";
import { type Backend, useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices } from "@/stores/setup";
import type { TranscriptSegment } from "@/types";

/** One line in the language of the user is nothing special in a foreign film. */
const ENOUGH_LINES = 3;

/** Decides nothing: nobody was understood, or somebody still speaks, and until the end the language is only a guess. */
const isUndecided = (line: TranscriptSegment) => isSpeaking(line) || line.originalText.trim() === "";

/**
 * The language that the speakers use and the user reads, as soon as enough lines in a row have shown it. A single text,
 * so that nothing is drawn again for every word that arrives.
 */
function sharedLanguage({ status, settings, lineIds, lines }: Backend): string | null {
  if (status.state !== "listening" || !requiredServices(settings.features).includes("translation")) return null;
  const { sourceLanguage } = settings.recognition;
  const { targetLanguage } = settings.translation;
  // From now on every line is translated, whatever was spoken before.
  if (sourceLanguage !== null && sourceLanguage !== targetLanguage) return null;
  let count = 0;
  for (let index = lineIds.length - 1; index >= 0; index -= 1) {
    const line = lines[lineIds[index] ?? ""];
    if (!line || isUndecided(line)) continue;
    // A line in another language counts before it is translated: while it waits, there is something to translate.
    // Every line keeps the language into which it should have been translated.
    if (!isOriginalOnly(line) || !isTargetLanguage(line) || line.targetLanguage !== targetLanguage) return null;
    count += 1;
    if (count === ENOUGH_LINES) return targetLanguage;
  }
  return null;
}

/** What helps instead: the language that the user has chosen last, else English. `null` when neither would. */
function useOffer(spoken: string): string | null {
  const languages = useBackend((backend) => backend.languages);
  const recent = useSettings((settings) => settings.general.recentLanguages);
  const { connectionId, model } = useSettings((settings) => settings.translation.service);
  const provider = useProvider(useConnection(connectionId)?.kind);
  const { models } = useLocalModels();
  const written = provider ? languagesOf(provider, "translation", models ?? [], model) : null;
  const helps = (code: string) =>
    // The other script of Chinese would be the same words again.
    nameSpoken([code, spoken], languages).length > 1 &&
    // An empty list means that it depends on the model.
    (!written?.length || written.includes(code));
  return [...recent, "en"].find(helps) ?? null;
}

/** A film in the language of the user has no translation and no voice. Without this notice LINGUA would look broken. */
export function NothingToTranslate() {
  const language = useBackend(sharedLanguage);
  return language && <Notice language={language} />;
}

function Notice({ language }: { language: string }) {
  const languages = useBackend((backend) => backend.languages);
  const offer = useOffer(language);
  const nameOf = (code: string) => inSentence(formatLanguage(code, languages));
  return (
    <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-3 rounded-lg border border-line bg-surface px-4 py-2.5">
      <Info className="size-4 shrink-0 text-ink-2" aria-hidden />
      <p role="status" className="min-w-0 flex-1 basis-72 text-pretty">
        <span className="font-medium">{t("This is already {language}.", { language: nameOf(language) })}</span>
        {sentenceGap()}
        <span className="text-ink-2">
          {sentences(
            t("There is nothing to translate and nothing to speak."),
            offer === null && t("Choose another language above."),
          )}
        </span>
      </p>
      {offer !== null && (
        <Button size="sm" onClick={() => translateInto(offer)}>
          {t("Translate to {language}", { language: nameOf(offer) })}
        </Button>
      )}
    </div>
  );
}
