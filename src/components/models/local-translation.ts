/**
 * What the user has chosen on this computer. It has two kinds of translation: small packs that are quick, and a large
 * model that knows more.
 */
import { LOCAL_CONNECTION } from "@/components/providers/services";
import { type Backend, useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import type { LocalModel, Settings } from "@/types";
import { useLocalModels } from "./store";

/** The id that stands for all packs of the quick translation. */
export const QUICK_TRANSLATION = "quick";

/** LINGUA takes the installed model that fits best. */
export const AUTOMATIC = "automatic";

export type LocalJob = "recognition" | "translation";

/** The id of a model, `QUICK_TRANSLATION` or `AUTOMATIC`. `null` when a provider does the job. */
export function localChoice({ settings, connections }: Backend, job: LocalJob): string | null {
  const { connectionId, model } = settings[job].service;
  if (connectionId !== LOCAL_CONNECTION) return null;
  return model ?? connections.find(({ id }) => id === connectionId)?.models[job] ?? AUTOMATIC;
}

export interface LocalTranslation {
  /** LINGUA decides for every line. Otherwise the user has chosen a model. */
  automatic: boolean;
  /** The large model may translate, and is installed. */
  large: LocalModel | null;
}

/** How this computer translates. `null` when a provider does it, or as long as the models are not known. */
export function useLocalTranslation(): LocalTranslation | null {
  const chosen = useBackend((backend) => localChoice(backend, "translation"));
  const { models } = useLocalModels();
  if (chosen === null || models === null) return null;
  return {
    automatic: chosen === AUTOMATIC,
    large:
      chosen === QUICK_TRANSLATION
        ? null
        : (models.find((entry) => entry.kind === "translation" && entry.installed) ?? null),
  };
}

/** The languages that the packs translate into the chosen one. Only one that may be spoken counts. */
export function quickLanguages(
  models: readonly LocalModel[],
  { recognition, translation }: Pick<Settings, "recognition" | "translation">,
): string[] {
  const { sourceLanguage: source } = recognition;
  const { targetLanguage: target } = translation;
  const known = new Set(models.filter(({ kind }) => kind === "quick_translation").flatMap(({ languages }) => languages));
  // No pack turns one script of Chinese into the other.
  const isChinese = (code: string) => code.startsWith("zh-");
  const reaches = (code: string) => code !== target && !(isChinese(code) && isChinese(target));
  return known.has(target) ? [...known].filter((code) => reaches(code) && (source === null || source === code)) : [];
}

/** Built differently from English, so the quick models lose the meaning of a line more often. */
const FAR_FROM_ENGLISH = ["zh-Hans", "zh-Hant", "ja", "ko", "th", "hi"];

/** The same rule as `quick_is_good_enough` in the backend. */
const isGoodEnough = (source: string, target: string) =>
  source !== "vi" && !FAR_FROM_ENGLISH.includes(source) && !FAR_FROM_ENGLISH.includes(target);

/**
 * Whether LINGUA leaves finished lines to the packs although the large model is installed. That depends on the speed
 * and on the languages, by the rules of `automatic.rs` in `lingua-local`.
 */
export function usePrefersQuick(): boolean {
  const local = useLocalTranslation();
  const { models } = useLocalModels();
  const recognition = useSettings((settings) => settings.recognition);
  const translation = useSettings((settings) => settings.translation);
  if (!local?.automatic || local.large === null || recognition.latencyMode === "accuracy") return false;
  const installed = models?.filter((model) => model.installed) ?? [];
  return quickLanguages(installed, { recognition, translation }).some(
    (spoken) => recognition.latencyMode === "low_latency" || isGoodEnough(spoken, translation.targetLanguage),
  );
}
