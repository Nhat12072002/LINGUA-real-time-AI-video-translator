/** What LINGUA does without a model, for the question before it is deleted. */
import { joinWords } from "@/components/providers/services";
import { formatLanguage } from "@/lib/format";
import { getBackend } from "@/stores/backend";
import { requiredServices } from "@/stores/setup";
import type { LocalModel } from "@/types";
import { knows } from "./describe";
import { AUTOMATIC, localChoice, type LocalJob, QUICK_TRANSLATION } from "./local-translation";

const UNTIL = "until you download a model again or choose another provider.";
const OTHER_LANGUAGES = "LINGUA does not use it for the languages that you have chosen.";
const PREVIEW_OFF = "LINGUA does not use it right now, because the live preview is off.";
const TRANSLATION_OFF = "LINGUA does not use it right now, because the translated subtitles and the voice are off.";

const namesOf = (models: readonly LocalModel[]) => joinWords(models.map(({ name }) => name));

function providerOf(job: LocalJob): string {
  const { settings, connections } = getBackend();
  const { connectionId } = settings[job].service;
  return connections.find(({ id }) => id === connectionId)?.name ?? "another provider";
}

const unused = (chosen: string) => `LINGUA does not use it right now, because you have chosen ${chosen}.`;

/** `null` when LINGUA may use the model. */
function whyUnused(job: LocalJob, model: LocalModel, models: readonly LocalModel[]): string | null {
  const choice = localChoice(getBackend(), job);
  if (choice === null) return unused(providerOf(job));
  if (choice === AUTOMATIC || choice === model.id) return null;
  if (choice === QUICK_TRANSLATION) return unused("the quick translation");
  return unused(models.find(({ id }) => id === choice)?.name ?? "another model");
}

function withoutRecognition(model: LocalModel, left: readonly LocalModel[]): string {
  const { settings, languages } = getBackend();
  const code = settings.recognition.sourceLanguage;
  if (!knows(model, code)) return OTHER_LANGUAGES;
  const others = left.filter(({ kind }) => kind === "recognition");
  const able = others.filter((other) => knows(other, code));
  if (able.length > 0) return `LINGUA then recognises speech with ${namesOf(able)}, in the languages that are left.`;
  const why = code !== null && others.length > 0 ? `, and no other model on this computer knows ${formatLanguage(code, languages)}` : "";
  return `It recognises speech right now${why}. LINGUA cannot listen ${UNTIL}`;
}

function withoutInstantText(model: LocalModel): string {
  const { sourceLanguage, livePreview } = getBackend().settings.recognition;
  if (localChoice(getBackend(), "recognition") === null) return unused(providerOf("recognition"));
  if (!livePreview) return PREVIEW_OFF;
  if (!knows(model, sourceLanguage)) return OTHER_LANGUAGES;
  return "Words then appear later, and a few at a time. The finished lines stay as good as they are.";
}

/** The languages that the packs translate into the chosen one. Only one that may be spoken counts. */
function quickLanguages(models: readonly LocalModel[]): string[] {
  const { settings } = getBackend();
  const { sourceLanguage: source } = settings.recognition;
  const { targetLanguage: target } = settings.translation;
  const known = new Set(models.filter(({ kind }) => kind === "quick_translation").flatMap(({ languages }) => languages));
  // No pack turns one script of Chinese into the other.
  const isChinese = (code: string) => code.startsWith("zh-");
  const reaches = (code: string) => code !== target && !(isChinese(code) && isChinese(target));
  return known.has(target) ? [...known].filter((code) => reaches(code) && (source === null || source === code)) : [];
}

function withoutLargeModel(left: readonly LocalModel[]): string {
  return quickLanguages(left).length > 0
    ? "LINGUA then translates with the quick translation. It sees one line at a time, and it knows only English and the languages of your packs."
    : `It translates right now. Translation stops ${UNTIL}`;
}

function withoutPack(pack: LocalModel, left: readonly LocalModel[]): string {
  const { settings, languages } = getBackend();
  const others = quickLanguages(left);
  const lost = quickLanguages([...left, pack]).filter((code) => !others.includes(code));
  if (lost.length === 0) return OTHER_LANGUAGES;

  const lines = others.length === 0 ? "All lines" : `Lines in ${joinWords(lost.map((code) => formatLanguage(code, languages)))}`;
  const choice = localChoice(getBackend(), "translation");
  if (choice === QUICK_TRANSLATION && others.length > 0) {
    return `${lines} can then no longer be translated, because you have chosen the quick translation.`;
  }
  const translator = choice === null ? providerOf("translation") : left.find(({ kind }) => kind === "translation")?.name;
  if (!translator) {
    return others.length > 0 ? `${lines} can then no longer be translated on this computer.` : `Translation stops ${UNTIL}`;
  }
  // Where somebody else writes the finished lines, the packs only show what comes before them.
  const { livePreview, latencyMode } = settings.recognition;
  const finishes = choice === QUICK_TRANSLATION || (choice === AUTOMATIC && latencyMode !== "accuracy");
  return livePreview || finishes ? `${lines} then wait for ${translator}, so their subtitles come later.` : PREVIEW_OFF;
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
      return translates ? (whyUnused("translation", model, models) ?? withoutLargeModel(left)) : TRANSLATION_OFF;
    case "quick_translation":
      return translates ? withoutPack(model, left) : TRANSLATION_OFF;
    case "voice":
      return `The voices of ${model.name} can no longer speak, also where you have chosen one of them.`;
    case "speaker_identification":
      return "LINGUA can then no longer tell speakers apart, and every line gets the same voice.";
  }
}
