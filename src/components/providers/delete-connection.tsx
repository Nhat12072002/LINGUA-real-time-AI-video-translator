import { Trash2 } from "lucide-react";
import { useState } from "react";
import { IconButton } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { plural, sentences, t } from "@/i18n";
import { ipc } from "@/lib/ipc";
import { getBackend } from "@/stores/backend";
import { updateSettings } from "@/stores/settings";
import type { Connection, Settings, SettingsPatch } from "@/types";
import { capitalize, jobsOf, LOCAL_CONNECTION, nameJobs } from "./services";

/** Gives the jobs of a connection to the models on this computer and forgets its voices. */
export function withoutConnection(settings: Settings, id: string): SettingsPatch {
  const jobs = jobsOf(settings, id);
  const service = { connectionId: LOCAL_CONNECTION, model: null };
  const { dubbing } = settings;
  const voices = Object.fromEntries(Object.entries(dubbing.voices).filter(([, voice]) => voice?.connectionId !== id));
  const lostVoice = Object.keys(voices).length < Object.keys(dubbing.voices).length;
  return {
    ...(jobs.includes("recognition") && { recognition: { ...settings.recognition, service } }),
    ...(jobs.includes("translation") && { translation: { ...settings.translation, service } }),
    ...((jobs.includes("speech") || lostVoice) && {
      dubbing: { ...dubbing, voices, service: jobs.includes("speech") ? service : dubbing.service },
    }),
  };
}

function consequences(connection: Connection): string {
  const { settings } = getBackend();
  const jobs = jobsOf(settings, connection.id);
  const hasVoices = Object.values(settings.dubbing.voices).some((voice) => voice?.connectionId === connection.id);
  return sentences(
    jobs.length > 0
      ? capitalize(
          plural(
            jobs.length,
            "{jobs} uses it now and will change to the models on this computer.",
            "{jobs} use it now and will change to the models on this computer.",
            { jobs: nameJobs(jobs) },
          ),
        )
      : t("No job uses it right now."),
    hasVoices && t("Where you have chosen one of its voices, LINGUA will choose another one."),
    connection.hasKey
      ? t("Its key is deleted from the Windows Credential Manager. To use it again, you have to enter the key again.")
      : t("To use it again, you have to add it again."),
  );
}

async function deleteConnection(id: string) {
  await ipc.deleteConnection(id);
  if (Object.keys(withoutConnection(getBackend().settings, id)).length > 0) {
    await updateSettings((settings) => withoutConnection(settings, id));
  }
}

export function DeleteConnection({ connection }: { connection: Connection }) {
  const [open, setOpen] = useState(false);
  const { name } = connection;
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={setOpen}
      trigger={<IconButton icon={Trash2} label={t("Delete {name}", { name })} onClick={() => setOpen(true)} />}
      title={t("Delete {name}?", { name })}
      description={open && consequences(connection)}
      confirmLabel={t("Delete provider")}
      danger
      onConfirm={() => deleteConnection(connection.id)}
    />
  );
}
