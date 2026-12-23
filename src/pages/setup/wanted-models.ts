import { useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { isActive } from "@/components/models/store";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";

export interface WantedModels {
  /** What the current choices need, and what this visit has downloaded or is downloading. */
  models: string[];
  /** What the user can leave out. */
  extras: string[];
}

/** Unlike `useSetup()` it does not forget a model as soon as it is there. */
export function useWantedModels(): WantedModels {
  const { status, optionalModels } = useSetup();
  const features = useSettings((settings) => settings.features);
  const started = useBackend(
    useShallow(({ downloads }) =>
      Object.values(downloads)
        .filter((download) => download.state === "installed" || isActive(download))
        .map((download) => download.modelId),
    ),
  );
  const missing = status ? requiredServices(features).flatMap((service) => status[service].missingModels) : [];
  const [seen, setSeen] = useState<readonly string[]>([]);
  const added = [...new Set([...missing, ...optionalModels])].filter((id) => !seen.includes(id));
  if (added.length > 0) setSeen([...seen, ...added]);
  return {
    models: seen.filter((id) => missing.includes(id) || (started.includes(id) && !optionalModels.includes(id))),
    extras: optionalModels,
  };
}
