/** What LINGUA does without a model, for the question before it is deleted. */
import { joinWords } from "@/components/providers/services";
import { formatLanguage } from "@/lib/format";
import { getBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { AUTOMATIC, localChoice, type LocalJob, QUICK_TRANSLATION } from "./local-translation";

const UNTIL = "until you download a model again or choose another provider.";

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

function withoutRecognition(left: readonly LocalModel[]): string {
  const { settings, languages } = getBackend();
  const code = settings.recognition.sourceLanguage;
  const others = left.filter(({ kind }) => kind === "recognition");
  const able = others.filter((other) => code === null || other.languages.includes(code));
  if (able.length > 0) return `LINGUA then recognises speech with ${namesOf(able)}, in the languages that are left.`;
  const why =
    code !== null && others.length > 0
      ? `, and ${namesOf(others)} ${others.length === 1 ? "does" : "do"} not know ${formatLanguage(code, languages)}`
      : "";
  return `It recognises speech right now${why}. LINGUA cannot listen ${UNTIL}`;
}

/** Whether the packs translate into the chosen language. When the spoken one is detected, one that fits is enough. */
function packsReachTarget(left: readonly LocalModel[]): boolean {
  const { settings } = getBackend();
  const source = settings.recognition.sourceLanguage;
  const target = settings.translation.targetLanguage;
  const known = new Set(left.filter(({ kind }) => kind === "quick_translation").flatMap(({ languages }) => languages));
  // No pack turns one script of Chinese into the other.
  const isChinese = (code: string) => code.startsWith("zh-");
  const reach = (code: string) =>
    known.has(code) && known.has(target) && code !== target && !(isChinese(code) && isChinese(target));
  return source === null ? [...known].some(reach) : reach(source);
}

function withoutLargeModel(left: readonly LocalModel[]): string {
  return packsReachTarget(left)
    ? "LINGUA then translates with the quick translation. It sees one line at a time, and it knows only English and the languages of your packs."
    : `It translates right now. Translation stops ${UNTIL}`;
}

function withoutPack({ languages: [code = "en"] }: LocalModel, left: readonly LocalModel[]): string {
  const backend = getBackend();
  const choice = localChoice(backend, "translation");
  const lines =
    code === backend.settings.translation.targetLanguage ? "All lines" : `Lines in ${formatLanguage(code, backend.languages)}`;
  const othersGoOn = packsReachTarget(left);
  if (choice === QUICK_TRANSLATION && othersGoOn) {
    return `${lines} can then no longer be translated, because you have chosen the quick translation.`;
  }
  const other = choice === null ? providerOf("translation") : left.find(({ kind }) => kind === "translation")?.name;
  if (other) return `${lines} then wait for ${other}, so their subtitles come later.`;
  return othersGoOn ? `${lines} can then no longer be translated on this computer.` : `Translation stops ${UNTIL}`;
}

/**
 * What changes for the user, by the rules of the backend (`runtime.rs` in `lingua-local`). A chosen model has to be
 * installed. When it is deleted, the choice goes back to `AUTOMATIC`, and LINGUA takes what is left.
 */
export function deletionEffect(model: LocalModel, models: readonly LocalModel[]): string {
  const left = models.filter((other) => other.installed && other.id !== model.id);
  switch (model.kind) {
    case "recognition":
      return whyUnused("recognition", model, models) ?? withoutRecognition(left);
    case "instant_text":
      return localChoice(getBackend(), "recognition") === null
        ? unused(providerOf("recognition"))
        : "Words then appear later, and a few at a time. The finished lines stay as good as they are.";
    case "translation":
      return whyUnused("translation", model, models) ?? withoutLargeModel(left);
    case "quick_translation":
      return withoutPack(model, left);
    case "voice":
      return `The voices of ${model.name} can no longer speak, also where you have chosen one of them.`;
    case "speaker_identification":
      return "LINGUA can then no longer tell speakers apart, and every line gets the same voice.";
  }
}
