/** The two kinds of translation on this computer: small packs that are quick, and a large model that knows more. */
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { useLocalModels } from "./store";

/** The id that stands for all packs of the quick translation. */
export const QUICK_TRANSLATION = "quick";

const LOCAL = "local";

export interface LocalTranslation {
  /** LINGUA decides for every line. Otherwise the user has chosen a model. */
  automatic: boolean;
  /** The large model may translate, and is installed. */
  large: LocalModel | null;
}

/** How this computer translates. `null` when a provider does it, or as long as the models are not known. */
export function useLocalTranslation(): LocalTranslation | null {
  const { connectionId, model } = useBackend((backend) => backend.settings.translation.service);
  const usual = useBackend((backend) => backend.connections.find(({ id }) => id === LOCAL)?.models.translation);
  const { models } = useLocalModels();
  if (connectionId !== LOCAL || models === null) return null;
  const chosen = model ?? usual ?? "automatic";
  return {
    automatic: chosen === "automatic",
    large:
      chosen === QUICK_TRANSLATION
        ? null
        : (models.find((entry) => entry.kind === "translation" && entry.installed) ?? null),
  };
}
