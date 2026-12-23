import { FolderOpen, RotateCcw } from "lucide-react";
import { VoiceSensitivitySetting } from "@/components/controls/recognition";
import { LocalModels } from "@/components/models/local-models";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { Panel, SettingRow } from "@/components/ui/panel";
import { type Folder, ipc } from "@/lib/ipc";
import { showError, showSuccess } from "@/lib/notify";
import { useBackend } from "@/stores/backend";
import { resetSettings } from "@/stores/settings";
import { Column } from "./column";
import { InfoRow } from "./info-row";
import { jumpToLabel } from "./jump";

const FOLDERS: { folder: Folder; label: string; description: string }[] = [
  {
    folder: "data",
    label: "Settings and history",
    description: "The database with your settings, sessions and glossary. API keys are not in it.",
  },
  { folder: "models", label: "Downloaded models", description: "The largest folder. Delete models in the list above." },
  { folder: "logs", label: "Technical logs", description: "For error reports. Without keys and without transcripts." },
];

const FolderRow = ({ folder, label, description }: (typeof FOLDERS)[number]) => (
  <SettingRow label={label} description={description}>
    <Button
      size="sm"
      icon={FolderOpen}
      aria-label={`Open the folder: ${label}`}
      onClick={() => void ipc.openFolder(folder).catch(showError)}
    >
      Open folder
    </Button>
  </SettingRow>
);

function About() {
  const version = useBackend((backend) => backend.version);
  return (
    <Panel title="About LINGUA" padded={false}>
      <InfoRow title={`Version ${version}`}>Translates what your computer plays, while you watch.</InfoRow>
      <InfoRow title="Licences of the models">
        The models belong to their makers. The licence and the origin of each one are in the{" "}
        <button
          type="button"
          onClick={() => jumpToLabel("advanced", "Models on this computer")}
          className="rounded-sm text-ink underline decoration-line-strong underline-offset-3 hover:text-accent"
        >
          list of models
        </button>
        .
      </InfoRow>
    </Panel>
  );
}

function Reset() {
  const reset = async () => {
    if (await resetSettings()) showSuccess("All settings are back to their defaults");
  };
  return (
    <Panel title="Start over" padded={false}>
      <SettingRow
        label="Reset all settings"
        description="Your accounts, keys, models, history, glossary and favourite voices stay."
      >
        <ConfirmDialog
          trigger={
            <Button size="sm" icon={RotateCcw}>
              Reset settings
            </Button>
          }
          title="Reset all settings?"
          description="Languages, chosen providers and voices, subtitles, shortcuts and also the privacy switches go back to their defaults. Your accounts, keys, models, history, glossary and favourite voices stay. This cannot be undone."
          confirmLabel="Reset settings"
          danger
          onConfirm={reset}
        />
      </SettingRow>
    </Panel>
  );
}

export function AdvancedSection() {
  return (
    <Column>
      <Panel title="Speech detection" padded={false}>
        <VoiceSensitivitySetting />
      </Panel>
      <section aria-labelledby="local-models" className="flex flex-col gap-3 rounded-lg">
        <h2 id="local-models" className="font-semibold text-lg">
          Models on this computer
        </h2>
        <LocalModels />
      </section>
      <Panel title="Folders" padded={false}>
        {FOLDERS.map((entry) => (
          <FolderRow key={entry.folder} {...entry} />
        ))}
      </Panel>
      <About />
      <Reset />
    </Column>
  );
}
