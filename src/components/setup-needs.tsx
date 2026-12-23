import { Download } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Panel } from "@/components/ui/panel";
import { Progress } from "@/components/ui/progress";
import { formatBytes, formatSpeed } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { useAsync } from "@/lib/useAsync";
import { useBackend } from "@/stores/backend";
import { useSetup } from "@/stores/setup";

/** What has to happen before the first start: a download, or a choice in the settings. */
export function SetupNeeds() {
  const { missing, missingModels, refresh } = useSetup();
  const downloads = useBackend((backend) => backend.downloads);
  const models = useAsync(ipc.listLocalModels, []);
  if (missing.length === 0) return null;
  const needed = (models.data ?? []).filter((model) => missingModels.includes(model.id));
  const others = missing.filter((service) => service.missingModels.length === 0 && service.problem);
  const busy = needed.some((model) => {
    const state = downloads[model.id]?.state;
    return state === "queued" || state === "downloading" || state === "verifying";
  });
  const total = needed.reduce((sum, model) => sum + model.downloadBytes, 0);
  return (
    <>
      {others.map((service) => service.problem && (
        <ErrorNotice key={service.service} error={service.problem} onRetry={() => void refresh()} />
      ))}
      {needed.length > 0 && (
        <Panel
          title={needed.length === 1 ? "LINGUA needs one model" : `LINGUA needs ${needed.length} models`}
          description="They run on this computer, so nothing you watch leaves it. The download happens once."
          actions={
            <Button
              variant="primary"
              icon={Download}
              busy={busy}
              onClick={() => ipc.downloadModels(needed.map((model) => model.id)).catch(showError)}
            >
              Download {formatBytes(total)}
            </Button>
          }
        >
          <ul className="flex flex-col gap-3">
            {needed.map((model) => {
              const progress = downloads[model.id];
              return (
                <li key={model.id} className="flex flex-col gap-1.5">
                  <div className="flex justify-between gap-4">
                    <span className="font-medium">{model.name}</span>
                    <span className="text-ink-2 tabular-nums">
                      {progress?.state === "downloading"
                        ? `${formatBytes(progress.downloadedBytes)} of ${formatBytes(model.downloadBytes)}, ${formatSpeed(progress.bytesPerSecond)}`
                        : progress?.state === "verifying"
                          ? "Checking the files"
                          : progress?.state === "queued"
                            ? "Waiting"
                            : formatBytes(model.downloadBytes)}
                    </span>
                  </div>
                  {progress && progress.state !== "installed" && progress.state !== "cancelled" && (
                    <Progress
                      label={model.name}
                      value={progress.totalBytes > 0 ? progress.downloadedBytes / progress.totalBytes : null}
                      tone={progress.state === "failed" ? "danger" : "accent"}
                    />
                  )}
                  {progress?.error && <p className="text-danger text-xs">{progress.error.message}</p>}
                </li>
              );
            })}
          </ul>
        </Panel>
      )}
    </>
  );
}
