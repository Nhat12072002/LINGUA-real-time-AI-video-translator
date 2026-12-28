import { useState } from "react";
import { isActive, useLocalModels } from "@/components/models/store";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";

export interface WantedModels {
  /** What the current choices need, and what this visit has downloaded or is downloading. */
  models: string[];
  /** What the user can leave out. */
  extras: string[];
}

/** Whether a model is there or on its way. One that was deleted, or whose download has failed, is not. */
export function useModelArrives(): (id: string) => boolean {
  const { models } = useLocalModels();
  const downloads = useBackend((backend) => backend.downloads);
  return (id) => isActive(downloads[id]) || (models?.some((model) => model.id === id && model.installed) ?? false);
}

/** Unlike `useSetup()` it does not forget a model as soon as it is there. */
export function useWantedModels(): WantedModels {
  const { status, optionalModels } = useSetup();
  const features = useSettings((settings) => settings.features);
  const arrives = useModelArrives();
  const missing = status ? requiredServices(features).flatMap((service) => status[service].missingModels) : [];
  const [seen, setSeen] = useState<readonly string[]>([]);
  const added = [...new Set([...missing, ...optionalModels])].filter((id) => !seen.includes(id));
  if (added.length > 0) setSeen([...seen, ...added]);
  return {
    models: seen.filter((id) => missing.includes(id) || (arrives(id) && !optionalModels.includes(id))),
    extras: optionalModels,
  };
}
