import { DownloadPanel } from "@/components/models/download-panel";
import type { WantedModels } from "./wanted-models";

/** Everything that the current choices need, and what makes LINGUA better. */
export const Downloads = ({ wanted: { models, extras } }: { wanted: WantedModels }) => (
  <DownloadPanel modelIds={models} optionalIds={extras} />
);
