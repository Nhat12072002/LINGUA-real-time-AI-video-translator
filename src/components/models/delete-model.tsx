import { Trash2 } from "lucide-react";
import { useState } from "react";
import { IconButton } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { sentenceGap, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatBytes } from "@/lib/format";
import type { LocalModel } from "@/types";
import { deletionEffect } from "./deletion-effect";
import { deleteModel, useLocalModels } from "./store";

export function DeleteModel({ model }: { model: LocalModel }) {
  const [open, setOpen] = useState(false);
  const { models } = useLocalModels();
  const name = fromBackend(model.name);
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={setOpen}
      trigger={<IconButton icon={Trash2} label={t("Delete {name}", { name })} onClick={() => setOpen(true)} />}
      title={t("Delete {name}?", { name })}
      description={
        open && (
          <>
            {deletionEffect(model, models ?? [])}
            {sentenceGap()}
            {t("This frees {size}. You can download the model again at any time.", {
              size: formatBytes(model.downloadBytes),
            })}
          </>
        )
      }
      confirmLabel={t("Delete model")}
      danger
      onConfirm={() => deleteModel(model.id)}
    />
  );
}
