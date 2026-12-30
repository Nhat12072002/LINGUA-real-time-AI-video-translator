/** What LINGUA does without a model, for the question before it is deleted. */
import { connectionName, joinWords } from "@/components/providers/services";
import { msg, sentences, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { inSentence } from "@/i18n/names";
import { formatLanguage } from "@/lib/format";
import { getBackend } from "@/stores/backend";
import { requiredServices } from "@/stores/setup";
import type { LocalModel } from "@/types";
import { knows } from "./describe";
import { AUTOMATIC, localChoice, type LocalJob, QUICK_TRANSLATION, quickLanguages } from "./local-translation";

const TRANSLATION_STOPS = msg("Translation stops until you download a model again or choose another provider.");
const OTHER_LANGUAGES = msg("LINGUA does not use it for the languages that you have chosen.");
const PREVIEW_OFF = msg("LINGUA does not use it right now, because live text is off.");
const TRANSLATION_OFF = msg(
  "LINGUA does not use it right now, because the translated subtitles and the voice are off.",
);

const namesOf = (models: readonly LocalModel[]) => joinWords(models.map(({ name }) => fromBackend(name)));

const languageName = (code: string) => inSentence(formatLanguage(code, getBackend().languages));

/** `null` when the chosen connection does not exist any more. */
function providerOf(job: LocalJob): string | null {
  const { settings, connections } = getBackend();
  const { connectionId } = settings[job].service;
  const connection = connections.find(({ id }) => id === connectionId);
  return connection ? connectionName(connection) : null;
}

const unused = (chosen: string | null) =>
  chosen === null
    ? t("LINGUA does not use it right now, because you have chosen another provider.")
    : t("LINGUA does not use it right now, because you have chosen {name}.", { name: chosen });

/** `null` when LINGUA may use the model. */
function whyUnused(job: LocalJob, model: LocalModel, models: readonly LocalModel[]): string | null {
  const choice = localChoice(getBackend(), job);
  if (choice === null) return unused(providerOf(job));
  if (choice === AUTOMATIC || choice === model.id) return null;
  if (choice === QUICK_TRANSLATION) {
    return t("LINGUA does not use it right now, because you have chosen the quick translation.");
  }
  const chosen = models.find(({ id }) => id === choice);
  return chosen
    ? unused(fromBackend(chosen.name))
    : t("LINGUA does not use it right now, because you have chosen another model.");
}

function withoutRecognition(model: LocalModel, left: readonly LocalModel[]): string {
  const code = getBackend().settings.recognition.sourceLanguage;
  if (!knows(model, code)) return tr(OTHER_LANGUAGES);
  const others = left.filter(({ kind }) => kind === "recognition");
  const able = others.filter((other) => knows(other, code));
  if (able.length > 0) {
    return t("LINGUA then recognises speech with {models}, in the languages that are still supported.", { models: namesOf(able) });
  }
  return sentences(
    code !== null && others.length > 0
      ? t("LINGUA uses it for speech recognition, and no other model on this computer knows {language}.", {
          language: languageName(code),
        })
      : t("LINGUA uses it for speech recognition."),
    t("LINGUA cannot listen until you download a model again or choose another provider."),
  );
}

function withoutInstantText(model: LocalModel): string {
  const { sourceLanguage, livePreview } = getBackend().settings.recognition;
  if (localChoice(getBackend(), "recognition") === null) return unused(providerOf("recognition"));
  if (!livePreview) return tr(PREVIEW_OFF);
  if (!knows(model, sourceLanguage)) return tr(OTHER_LANGUAGES);
  return t("Words then appear later, and a few at a time. The finished lines stay as good as they are.");
}

function withoutLargeModel(left: readonly LocalModel[]): string {
  return quickLanguages(left, getBackend().settings).length > 0
    ? t(
        "LINGUA then translates with the quick translation. It sees one line at a time, and it knows only English and the languages of your packs.",
      )
    : sentences(t("LINGUA uses it for the translation."), tr(TRANSLATION_STOPS));
}

function withoutPack(pack: LocalModel, left: readonly LocalModel[]): string {
  const { settings } = getBackend();
  const others = quickLanguages(left, settings);
  const lost = quickLanguages([...left, pack], settings).filter((code) => !others.includes(code));
  if (lost.length === 0) return tr(OTHER_LANGUAGES);

  // No other pack is left, so all lines change, and no language has to be named.
  const isLast = others.length === 0;
  const languages = joinWords(lost.map(languageName));
  const choice = localChoice(getBackend(), "translation");
  if (choice === QUICK_TRANSLATION && !isLast) {
    return t(
      "Lines in {languages} can then no longer be translated, because you have chosen the quick translation.",
      { languages },
    );
  }
  const large = left.find(({ kind }) => kind === "translation");
  const translator = choice === null ? providerOf("translation") : fromBackend(large?.name);
  if (!translator) {
    return isLast
      ? tr(TRANSLATION_STOPS)
      : t("Lines in {languages} can then no longer be translated on this computer.", { languages });
  }
  // Where somebody else writes the finished lines, the packs only show what comes before them.
  const { livePreview, latencyMode } = settings.recognition;
  const finishes = choice === QUICK_TRANSLATION || (choice === AUTOMATIC && latencyMode !== "accuracy");
  if (!livePreview && !finishes) return tr(PREVIEW_OFF);
  return isLast
    ? t("All lines then wait for {translator}, so their subtitles come later.", { translator })
    : t("Lines in {languages} then wait for {translator}, so their subtitles come later.", { languages, translator });
}

/**
 * What changes for the user, by the rules of the backend: `runtime.rs` in `lingua-local` for the choice of the models,
 * `sketch.rs` in `lingua-engine` for the preview of a translation. A chosen model has to be installed. When it is
 * deleted, the choice goes back to `AUTOMATIC`, and LINGUA takes what is left.
 */
export function deletionEffect(model: LocalModel, models: readonly LocalModel[]): string {
  const left = models.filter((other) => other.installed && other.id !== model.id);
  const translates = requiredServices(getBackend().settings.features).includes("translation");
  switch (model.kind) {
    case "recognition":
      return whyUnused("recognition", model, models) ?? withoutRecognition(model, left);
    case "instant_text":
      return withoutInstantText(model);
    case "translation":
      return translates ? (whyUnused("translation", model, models) ?? withoutLargeModel(left)) : tr(TRANSLATION_OFF);
    case "quick_translation":
      return translates ? withoutPack(model, left) : tr(TRANSLATION_OFF);
    case "voice":
      return t("The voices of {name} can no longer speak, also where you have chosen one of them.", {
        name: fromBackend(model.name),
      });
    case "speaker_identification":
      return t("LINGUA can then no longer tell speakers apart, and every line gets the same voice.");
  }
}
