import { useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { isActive } from "@/components/models/store";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";

/**
 * The models that the current choices need, and the ones that this visit has downloaded or is downloading.
 * Unlike `useSetup().missingModels` it contains the model that tells speakers apart when everything else is
 * ready: a translation works without it, but the setup should offer it.
 */
export function useWantedModels(): string[] {
  const { status } = useSetup();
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
  const added = [...new Set(missing)].filter((id) => !seen.includes(id));
  if (added.length > 0) setSeen([...seen, ...added]);
  return seen.filter((id) => missing.includes(id) || started.includes(id));
}
