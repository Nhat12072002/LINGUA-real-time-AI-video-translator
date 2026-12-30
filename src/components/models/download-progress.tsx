import { X } from "lucide-react";
import { useState } from "react";
import { cn } from "@/lib/cn";
import { IconButton } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { t } from "@/i18n";
import type { DownloadProgress as Download } from "@/types";
import { describeDownload, progressOf } from "./describe";
import { cancelDownload } from "./store";

export interface DownloadProgressProps {
  download: Download;
  /** Name of the model, for screen readers. */
  name: string;
  className?: string;
}

/** Bar, numbers and "cancel" of one active download. */
export function DownloadProgress({ download, name, className }: DownloadProgressProps) {
  const [cancelling, setCancelling] = useState(false);
  const cancel = async () => {
    setCancelling(true);
    // The files are removed after the command has returned. The row disappears with the last event.
    if (!(await cancelDownload(download.modelId))) setCancelling(false);
  };
  return (
    <div className={cn("flex items-center gap-2", className)}>
      <div className="min-w-0 flex-1">
        <Progress value={progressOf(download)} label={t("Download of {name}", { name })} />
        <p className="mt-1.5 truncate text-ink-2 text-xs tabular-nums">
          {cancelling ? t("Cancelling") : describeDownload(download)}
        </p>
      </div>
      <IconButton
        icon={X}
        size="sm"
        label={t("Cancel the download of {name}. The loaded part is removed", { name })}
        busy={cancelling}
        onClick={() => void cancel()}
      />
    </div>
  );
}
