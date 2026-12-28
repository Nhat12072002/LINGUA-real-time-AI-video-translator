/**
 * What the user has chosen on this computer. It has two kinds of translation: small packs that are quick, and a large
 * model that knows more.
 */
import { LOCAL_CONNECTION } from "@/components/providers/services";
import { type Backend, useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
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
