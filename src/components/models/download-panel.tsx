import { Check, CircleAlert, Download, HardDrive } from "lucide-react";
import { useState } from "react";
import { cn } from "@/lib/cn";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Progress, Skeleton } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { formatBytes, formatSpeed } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { describeDownload, formatRemaining, MODEL_JOBS, type SetProgress, sumUp } from "./describe";
import { cancelDownload, isActive, useDownload, useLocalModels, useStartDownloads } from "./store";

const countModels = (count: number) => (count === 1 ? "1 model" : `${count} models`);

/**
 * The models with these ids and every one that was asked for before. `useSetup().missingModels` gets
 * shorter with each finished download, and the panel must not forget what it has already loaded.
 */
export function useModelSet(ids: readonly string[]) {
  const [known, setKnown] = useState(ids);
  const added = ids.filter((id) => !known.includes(id));
  if (added.length > 0) setKnown([...known, ...added]);
  const { models, error, reload } = useLocalModels();
  const downloads = useBackend((backend) => backend.downloads);
  const wanted = models?.filter((model) => known.includes(model.id)) ?? null;
  return { models: wanted, sum: sumUp(wanted ?? [], downloads), error, reload };
}

function State({ model }: { model: LocalModel }) {
  const download = useDownload(model.id);
  if (model.installed) {
    return (
      <span className="inline-flex items-center gap-1.5 text-success">
        <Check className="size-3.5" aria-hidden /> Installed
      </span>
    );
  }
  if (download?.state === "failed") {
    return (
      <span className="inline-flex items-center gap-1.5 text-danger">
        <CircleAlert className="size-3.5" aria-hidden /> Failed
      </span>
    );
  }
  if (isActive(download)) {
    const loading = download.state === "downloading" && download.totalBytes > 0;
    return (
      <span className="inline-flex items-center gap-1.5 text-ink-2 [&_svg]:size-3.5">
        {download.state !== "queued" && <Spinner />}
        {loading ? `${Math.floor((download.downloadedBytes / download.totalBytes) * 100)} %` : describeDownload(download)}
      </span>
    );
  }
  return <span className="text-ink-2">{formatBytes(model.downloadBytes)}</span>;
}

export function TotalProgress({ sum }: { sum: SetProgress }) {
  const { loadedBytes, totalBytes, bytesPerSecond } = sum;
  const remaining = formatRemaining(totalBytes - loadedBytes, bytesPerSecond);
  return (
    <div>
      <Progress value={totalBytes === 0 ? null : loadedBytes / totalBytes} label="Download" />
      <p className="mt-1.5 flex flex-wrap justify-between gap-x-4 text-ink-2 text-xs tabular-nums">
        <span>
          {formatBytes(loadedBytes)} of {formatBytes(totalBytes)}
          {bytesPerSecond > 0 && ` · ${formatSpeed(bytesPerSecond)}`}
        </span>
        {remaining && <span>{remaining}</span>}
      </p>
    </div>
  );
}

function headline({ active, installed, failed }: SetProgress, count: number): string {
  if (installed === count) return count === 1 ? "The model is ready" : "All models are ready";
  if (active > 0) return `Downloading ${countModels(count)}`;
  if (failed.length > 0) return `${countModels(failed.length)} could not be downloaded`;
  return `LINGUA needs ${countModels(count - installed)}`;
}

export interface DownloadPanelProps {
  /** Ids of the models, mostly `useSetup().missingModels`. */
  modelIds: readonly string[];
  /** Takes the place of "LINGUA needs 3 models". */
  title?: string;
  className?: string;
}

/** Downloads a set of models with one click and shows how far it is. Nothing is drawn for an empty set. */
export function DownloadPanel({ modelIds, title, className }: DownloadPanelProps) {
  const { models, sum, error, reload } = useModelSet(modelIds);
  const { starting, start } = useStartDownloads();

  if (models === null) {
    if (error) return <ErrorNotice error={error} onRetry={() => void reload()} className={className} />;
    return modelIds.length > 0 && <Skeleton className={cn("fade-in-0 h-40 rounded-lg delay-300", className)} />;
  }
  if (models.length === 0) return null;

  const open = models.filter((model) => !model.installed);
  const done = open.length === 0;
  const busy = sum.active > 0;
  const missingBytes = sum.totalBytes - sum.loadedBytes;
  const cancelAll = () => open.forEach((model) => void cancelDownload(model.id));

  return (
    <section
      aria-label="Download of models"
      className={cn("rounded-lg border border-line bg-surface p-5 shadow-panel", className)}
    >
      <div className="flex flex-wrap items-start gap-x-4 gap-y-3">
        <span
          className={cn(
            "flex size-9 shrink-0 items-center justify-center rounded-md border border-line bg-raised shadow-raised [&_svg]:size-4.5",
            done ? "text-success" : "text-ink-2",
          )}
        >
          {done ? <Check aria-hidden /> : <HardDrive aria-hidden />}
        </span>
        <div className="min-w-0 flex-1 basis-60">
          <h3 className="font-semibold text-md" aria-live="polite">
            {title && !busy && !done && sum.failed.length === 0 ? title : headline(sum, models.length)}
            {!done && !busy && <span className="text-ink-2">, {formatBytes(missingBytes)}</span>}
          </h3>
          <p className="text-pretty text-ink-2 text-xs">
            {done
              ? "Works on this computer, without an account and without internet."
              : busy
                ? "You can keep using LINGUA meanwhile. If you cancel, the unfinished part is removed."
                : "Works on this computer, without an account and without internet. You download it once."}
          </p>
        </div>
        {!done &&
          (busy ? (
            <Button onClick={cancelAll}>Cancel download</Button>
          ) : (
            <Button variant="primary" icon={Download} busy={starting} onClick={() => void start(open.map((m) => m.id))}>
              {sum.failed.length > 0 ? "Try again" : "Download"}
            </Button>
          ))}
      </div>
      {busy && (
        <div className="mt-4">
          <TotalProgress sum={sum} />
        </div>
      )}
      <ul className="mt-4 -mb-2 flex flex-col">
        {models.map((model) => (
          <li key={model.id} className="flex min-h-9 items-center gap-3 border-line border-t text-xs">
            <span className="min-w-0 truncate text-ink">{model.name}</span>
            <span className="min-w-0 flex-1 truncate text-ink-3">{MODEL_JOBS[model.kind]}</span>
            <span className="flex shrink-0 tabular-nums">
              <State model={model} />
            </span>
          </li>
        ))}
      </ul>
      {!busy &&
        sum.failed.map(
          (download) =>
            download.error && <ErrorNotice key={download.modelId} compact error={download.error} className="mt-3" />,
        )}
    </section>
  );
}
