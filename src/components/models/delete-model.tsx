import { Trash2 } from "lucide-react";
import { useState } from "react";
import { IconButton } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { formatBytes } from "@/lib/format";
import type { LocalModel } from "@/types";
import { deletionEffect } from "./deletion-effect";
import { deleteModel, useLocalModels } from "./store";

export function DeleteModel({ model }: { model: LocalModel }) {
  const [open, setOpen] = useState(false);
  const { models } = useLocalModels();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={setOpen}
      trigger={<IconButton icon={Trash2} label={`Delete ${model.name}`} onClick={() => setOpen(true)} />}
      title={`Delete ${model.name}?`}
      description={
        open && (
          <>
            {deletionEffect(model, models ?? [])} This frees {formatBytes(model.downloadBytes)}. You can download the model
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
