import { FolderOpen, RotateCcw } from "lucide-react";
import { VoiceSensitivitySetting } from "@/components/controls/recognition";
import { LocalModels } from "@/components/models/local-models";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { Panel, SettingRow } from "@/components/ui/panel";
import { type Message, msg, rich, t, tr } from "@/i18n";
import { chosenLanguage } from "@/i18n/languages";
import { showLanguage } from "@/i18n/load";
import { type Folder, ipc } from "@/lib/ipc";
import { showError, showSuccess } from "@/lib/notify";
import { useBackend } from "@/stores/backend";
import { resetSettings } from "@/stores/settings";
import { Column } from "./column";
import { InfoRow } from "./info-row";
import { jumpToLabel } from "./jump";

const FOLDERS: { folder: Folder; label: Message; description: Message }[] = [
  {
    folder: "data",
    label: msg("Settings and history"),
    description: msg("The database with your settings, sessions and glossary. API keys are not in it."),
  },
  {
    folder: "models",
    label: msg("Downloaded models"),
    description: msg("The largest folder. Delete models in the list above."),
  },
  {
    folder: "logs",
    label: msg("Technical logs"),
    description: msg("For error reports. Without keys and without transcripts."),
  },
];

const FolderRow = ({ folder, label, description }: (typeof FOLDERS)[number]) => (
  <SettingRow label={tr(label)} description={tr(description)}>
    <Button
      size="sm"
      icon={FolderOpen}
      aria-label={t("Open the folder: {name}", { name: tr(label) })}
      onClick={() => void ipc.openFolder(folder).catch(showError)}
    >
      {t("Open folder")}
    </Button>
  </SettingRow>
);

function About() {
  const version = useBackend((backend) => backend.version);
  return (
    <Panel title={t("About LINGUA")} padded={false}>
      <InfoRow title={t("Version {version}", { version })}>
        {t("Translates what your computer plays, while you watch.")}
      </InfoRow>
      <InfoRow title={t("Licences of the models")}>
        {rich("The models belong to their makers. The licence and the origin of each one are in the {list}.", {
          list: (
            <button
              type="button"
              onClick={() => jumpToLabel("advanced", "Models on this computer")}
              className="rounded-sm text-ink underline decoration-line-strong underline-offset-3 hover:text-accent"
            >
              {t("list of models")}
            </button>
          ),
        })}
      </InfoRow>
    </Panel>
  );
}

function Reset() {
  const reset = async () => {
    if (!(await resetSettings())) return;
    // The display language is reset as well.
    await showLanguage(chosenLanguage(null));
    showSuccess(t("All settings are back to their defaults"));
  };
  return (
    <Panel title={t("Start over")} padded={false}>
      <SettingRow
        label={t("Reset all settings")}
        description={t("Your accounts, keys, models, history, glossary and favourite voices stay.")}
      >
        <ConfirmDialog
          trigger={
            <Button size="sm" icon={RotateCcw}>
              {t("Reset settings")}
            </Button>
          }
          title={t("Reset all settings?")}
          description={t(
            "The display language, the languages of the translation, chosen providers and voices, subtitles, shortcuts and also the privacy switches go back to their defaults. Your accounts, keys, models, history, glossary and favourite voices stay. This cannot be undone.",
          )}
          confirmLabel={t("Reset settings")}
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
      <Panel title={t("Speech detection")} padded={false}>
        <VoiceSensitivitySetting />
      </Panel>
      <section aria-labelledby="local-models" className="flex flex-col gap-3 rounded-lg">
        <h2 id="local-models" className="font-semibold text-lg">
          {t("Models on this computer")}
        </h2>
        <LocalModels />
      </section>
      <Panel title={t("Folders")} padded={false}>
        {FOLDERS.map((entry) => (
          <FolderRow key={entry.folder} {...entry} />
        ))}
      </Panel>
      <About />
      <Reset />
    </Column>
  );
}
