import { Trash2 } from "lucide-react";
import { useState } from "react";
import { IconButton } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { formatBytes, formatLanguage } from "@/lib/format";
import { getBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { deleteModel } from "./store";

/** What the user loses. `others` are the installed models that can do the same job. */
export function deletionEffect({ kind, name, languages: [language] }: LocalModel, others: readonly LocalModel[]): string {
  const { settings, languages } = getBackend();
  const { recognition, translation } = settings;
  const other = others.map((model) => model.name).join(" and ");
  switch (kind) {
    case "recognition":
      if (other) return `LINGUA then recognises speech with ${other}, in the languages that are left.`;
      return recognition.service.connectionId === "local"
        ? "It recognises speech right now. LINGUA cannot listen until you download a model again or choose another provider."
        : "LINGUA can then no longer recognise speech on this computer.";
    case "instant_text":
      return "Words then appear later, and a few at a time. The finished lines stay as good as they are.";
    case "translation":
      if (other) return `LINGUA then translates with ${other}.`;
      return translation.service.connectionId === "local"
        ? "It translates right now. Translation stops until you download a model again or choose another provider."
        : "LINGUA can then no longer translate on this computer.";
    case "quick_translation": {
      const lines = language ? `Lines in ${formatLanguage(language, languages)}` : "Some lines";
      return other
        ? `${lines} then wait for ${other}, so their subtitles come later.`
        : `${lines} can then no longer be translated on this computer.`;
    }
    case "voice":
      return `The voices of ${name} can no longer speak, also where you have chosen one of them.`;
    case "speaker_identification":
      return "LINGUA can then no longer tell speakers apart, and every line gets the same voice.";
  }
}

export function DeleteModel({ model, others }: { model: LocalModel; others: readonly LocalModel[] }) {
  const [open, setOpen] = useState(false);
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={setOpen}
      trigger={<IconButton icon={Trash2} label={`Delete ${model.name}`} onClick={() => setOpen(true)} />}
      title={`Delete ${model.name}?`}
      description={
        open && (
          <>
            {deletionEffect(model, others)} This frees {formatBytes(model.downloadBytes)}. You can download the model
            again at any time.
          </>
        )
      }
      confirmLabel="Delete model"
      danger
      onConfirm={() => deleteModel(model.id)}
    />
  );
}
