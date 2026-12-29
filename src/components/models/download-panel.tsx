import { Check, CircleAlert, Download, HardDrive } from "lucide-react";
import { Fragment, useId, useState } from "react";
import { cn } from "@/lib/cn";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Progress, Skeleton } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { plural, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { onFirstClick } from "@/lib/click";
import { formatBytes, formatSpeed } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { decline, useDeclined } from "./declined";
import { describeDownload, EXTRAS, formatRemaining, MODEL_JOBS, type SetProgress, sumUp, totalSize } from "./describe";
import { cancelDownload, isActive, useDownload, useLocalModels, useStartDownloads } from "./store";
import { UseRules } from "./use-rules";

/**
 * The models with these ids, and the ones from before that were downloaded meanwhile. `useSetup().missingModels`
 * gets shorter with each finished download, and the panel must not forget what it has already loaded.
 */
export function useModelSet(ids: readonly string[]) {
  const [known, setKnown] = useState(ids);
  const added = ids.filter((id) => !known.includes(id));
  if (added.length > 0) setKnown([...known, ...added]);
  const { models, error, reload } = useLocalModels();
  const downloads = useBackend((backend) => backend.downloads);
  const isLoaded = (id: string) => known.includes(id) && (downloads[id]?.state === "installed" || isActive(downloads[id]));
  const wanted = models?.filter(({ id }) => ids.includes(id) || isLoaded(id)) ?? null;
  return { models: wanted, sum: sumUp(wanted ?? [], downloads), error, reload };
}

function State({ model }: { model: LocalModel }) {
  const download = useDownload(model.id);
  if (model.installed) {
    return (
      <span className="inline-flex items-center gap-1.5 text-success">
        <Check className="size-3.5" aria-hidden /> {t("Installed")}
      </span>
    );
  }
  if (download?.state === "failed") {
    return (
      <span className="inline-flex items-center gap-1.5 text-danger">
        <CircleAlert className="size-3.5" aria-hidden /> {t("Failed")}
      </span>
    );
  }
  if (isActive(download)) {
    const loading = download.state === "downloading" && download.totalBytes > 0;
    return (
      <span className="inline-flex items-center gap-1.5 text-ink-2 [&_svg]:size-3.5">
        {download.state !== "queued" && <Spinner />}
        {loading
          ? t("{percent} %", { percent: Math.floor((download.downloadedBytes / download.totalBytes) * 100) })
          : describeDownload(download)}
      </span>
    );
  }
  return <span className="text-ink-2">{formatBytes(model.downloadBytes)}</span>;
}

export function TotalProgress({ sum }: { sum: SetProgress }) {
  const { loadedBytes, totalBytes, bytesPerSecond, idle } = sum;
  // Nobody knows when a model arrives that is not on its way.
  const remaining = idle === 0 ? formatRemaining(totalBytes - loadedBytes, bytesPerSecond) : null;
  return (
    <div>
      <Progress
        value={totalBytes === 0 ? null : loadedBytes / totalBytes}
        label={t("Download##the progress of a download")}
      />
      <p className="mt-1.5 flex flex-wrap justify-between gap-x-4 text-ink-2 text-xs tabular-nums">
        <span>
          {t("{loaded} of {total}", { loaded: formatBytes(loadedBytes), total: formatBytes(totalBytes) })}
          {bytesPerSecond > 0 && ` · ${formatSpeed(bytesPerSecond)}`}
        </span>
        {remaining && <span>{remaining}</span>}
      </p>
    </div>
  );
}

interface RowProps {
  model: LocalModel;
  /** The user can leave it out. */
  optional: boolean;
  wanted: boolean;
}

function Row({ model, optional, wanted }: RowProps) {
  const id = useId();
  const purpose = tr((optional && EXTRAS[model.kind]) || MODEL_JOBS[model.kind]);
  const name = fromBackend(model.name);
  const frame = "flex min-w-0 flex-1 items-center gap-3";
  const text = (
    <>
      <span className="min-w-0 truncate text-ink">{purpose}</span>
      <span className="min-w-0 flex-1 truncate text-ink-3">{name}</span>
    </>
  );
  return (
    <li className="flex min-h-9 items-center gap-3 border-line border-t text-xs">
      {optional ? (
        <>
          <Checkbox
            id={id}
            label={t("{purpose}: {name}", { purpose, name })}
            checked={wanted}
            onChange={(on) => decline([model.id], on)}
          />
          <label htmlFor={id} className={cn(frame, "self-stretch")}>
            {text}
          </label>
        </>
      ) : (
        <span className={frame}>{text}</span>
      )}
      <span className="flex shrink-0 tabular-nums">
        <State model={model} />
      </span>
    </li>
  );
}

function headline({ active, installed, failed }: SetProgress, count: number, needed: readonly LocalModel[]): string {
  if (installed > 0 && installed === count) return count === 1 ? t("The model is ready") : t("All models are ready");
  if (active > 0) return plural(count, "Downloading {count} model", "Downloading {count} models");
  if (failed.length > 0) {
    return plural(failed.length, "{count} model could not be downloaded", "{count} models could not be downloaded");
  }
  if (needed.length === 0) return t("Extras for LINGUA");
  return plural(needed.length, "LINGUA needs {count} model, {size}", "LINGUA needs {count} models, {size}", {
    size: formatBytes(totalSize(needed)),
  });
}

function explain({ active, installed }: SetProgress, count: number, needed: readonly LocalModel[]): string {
  if (active > 0) return t("You can keep using LINGUA meanwhile. If you cancel, the unfinished part is removed.");
  if (needed.length === 0 && installed < count) {
    return t("It works without them, and you can still add them in the settings later.");
  }
  return installed === count && installed > 0
    ? t("Works on this computer, without an account and without internet.")
    : t("Works on this computer, without an account and without internet. You download it once.");
}

export interface DownloadPanelProps {
  /** Ids of the models that are needed, mostly `useSetup().missingModels`. */
  modelIds: readonly string[];
  /** Ids of models that LINGUA works without, mostly `useSetup().optionalModels`. The user can leave them out. */
  optionalIds?: readonly string[];
  className?: string;
}

/** Downloads a set of models with one click and shows how far it is. Nothing is drawn for an empty set. */
export function DownloadPanel({ modelIds, optionalIds = [], className }: DownloadPanelProps) {
  const { models, error, reload } = useModelSet([...modelIds, ...optionalIds]);
  const { starting, start } = useStartDownloads();
  const downloads = useBackend((backend) => backend.downloads);
  const declined = useDeclined();

  if (models === null) {
    if (error) return <ErrorNotice error={error} onRetry={() => void reload()} className={className} />;
    return modelIds.length > 0 && <Skeleton className={cn("fade-in-0 h-40 rounded-lg delay-300", className)} />;
  }
  if (models.length === 0) return null;

  const isExtra = ({ id, installed }: LocalModel) => !installed && optionalIds.includes(id) && !modelIds.includes(id);
  const chosen = models.filter((model) => !isExtra(model) || !declined.includes(model.id) || isActive(downloads[model.id]));
  const sum = sumUp(chosen, downloads);
  const open = chosen.filter((model) => !model.installed);
  const needed = open.filter((model) => !isExtra(model));
  const busy = sum.active > 0;
  const done = sum.installed > 0 && open.length === 0;
  const canChoose = !busy && !done;
  const shown = [
    ...models.filter((model) => !isExtra(model)),
    ...(canChoose ? models : chosen).filter(isExtra),
  ];
  const firstExtra = canChoose ? shown.findIndex(isExtra) : -1;
  const cancelAll = () => open.forEach((model) => void cancelDownload(model.id));

  return (
    <section
      aria-label={t("Download of models")}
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
            {headline(sum, chosen.length, needed)}
          </h3>
          <p className="text-pretty text-ink-2 text-xs">{explain(sum, chosen.length, needed)}</p>
        </div>
        {!done &&
          (busy ? (
            <Button onClick={onFirstClick(cancelAll)}>{t("Cancel download")}</Button>
          ) : (
            <Button
              variant={needed.length > 0 ? "primary" : "secondary"}
              icon={Download}
              busy={starting}
              disabled={open.length === 0}
              onClick={onFirstClick(() => void start(open.map((model) => model.id)))}
            >
              {sum.failed.length > 0
                ? t("Try again")
                : open.length > 0
                  ? t("Download {size}", { size: formatBytes(sum.totalBytes - sum.loadedBytes) })
                  : t("Download")}
            </Button>
          ))}
      </div>
      {busy && (
        <div className="mt-4">
          <TotalProgress sum={sum} />
        </div>
      )}
      <ul className="mt-4 -mb-2 flex flex-col">
        {shown.map((model, index) => (
          <Fragment key={model.id}>
            {index > 0 && index === firstExtra && (
              <li className="border-line border-t pt-3 pb-1.5 text-ink-2 text-xs">
                {t("Extras. LINGUA works without them.")}
              </li>
            )}
            <Row model={model} optional={canChoose && isExtra(model)} wanted={chosen.includes(model)} />
          </Fragment>
        ))}
      </ul>
      <UseRules models={open} className="mt-4" />
      {!busy &&
        sum.failed.map(
          (download) =>
            download.error && <ErrorNotice key={download.modelId} compact error={download.error} className="mt-3" />,
        )}
    </section>
  );
}
