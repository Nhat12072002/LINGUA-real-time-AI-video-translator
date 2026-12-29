import { ErrorNotice } from "@/components/ui/error-notice";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { showError } from "@/lib/notify";
import type { LocalModel } from "@/types";
import { deleteModel, useDownload, useStartDownloads } from "./store";

export interface FailedDownloadProps {
  model: LocalModel;
  /** Names the model, for a place that shows the failures of several models together. */
  named?: boolean;
  className?: string;
}

/** Why a download has failed. Its files keep their full size on the disk until they are complete or removed. */
export function FailedDownload({ model, named, className }: FailedDownloadProps) {
  const download = useDownload(model.id);
  const { start } = useStartDownloads();
  if (model.installed || download?.state !== "failed" || !download.error) return null;
  const { error } = download;
  const needsName = named && !error.message.includes(model.name);
  const name = fromBackend(model.name);
  const problem = fromBackend(error.message);
  return (
    <ErrorNotice
      compact
      error={needsName ? { ...error, message: t("{name}: {problem}", { name, problem }) } : error}
      onRetry={() => void start([model.id])}
      action={{ label: t("Remove"), onClick: () => void deleteModel(model.id).catch(showError) }}
      className={className}
    />
  );
}
