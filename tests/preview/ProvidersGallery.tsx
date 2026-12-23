/** The parts of `src/components/providers` and `src/components/models`, one section of the gallery for each. */
import type { ReactNode } from "react";
import { DownloadPanel } from "@/components/models/download-panel";
import { LocalModels } from "@/components/models/local-models";
import { CapabilityMatrix } from "@/components/providers/capability-matrix";
import { ConnectionList } from "@/components/providers/connection-list";
import { ServiceChoice } from "@/components/providers/service-choice";
import { SetupNeed } from "@/components/providers/setup-need";
import { Panel } from "@/components/ui/panel";
import { useSetup } from "@/stores/setup";

function Needs() {
  const { status, missingModels } = useSetup();
  return (
    <>
      {status && (["recognition", "translation", "speech"] as const).map((job) => <SetupNeed key={job} state={status[job]} />)}
      <DownloadPanel modelIds={missingModels.length > 0 ? missingModels : ["supertonic-3", "qwen3-asr-0.6b"]} />
    </>
  );
}

/** Opened with `?gallery&section=connections`, and with a scenario for other states. */
export const PROVIDER_SECTIONS: Record<string, ReactNode> = {
  connections: <ConnectionList />,
  recognition: <Panel title="Who recognises speech" padded={false}><ServiceChoice service="recognition" /></Panel>,
  translation: <Panel title="Who translates" padded={false}><ServiceChoice service="translation" /></Panel>,
  speech: <Panel title="Who speaks" padded={false}><ServiceChoice service="speech" /></Panel>,
  matrix: <Panel title="What providers can do"><CapabilityMatrix /></Panel>,
  models: <LocalModels />,
  needs: <Needs />,
};
