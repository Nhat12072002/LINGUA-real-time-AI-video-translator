import { DownloadPanel } from "@/components/models/download-panel";
import { useSetup } from "@/stores/setup";

/** Everything that the current choices need. A translation can start without the model that tells speakers apart. */
export function Downloads({ models }: { models: string[] }) {
  const { ready } = useSetup();
  // A changed set starts again, so that a model which is not needed any more disappears.
  return (
    <DownloadPanel key={models.join()} modelIds={models} title={ready ? "Optional: tell speakers apart" : undefined} />
  );
}
