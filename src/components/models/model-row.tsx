import { Check, Download } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import type { LocalModel } from "@/types";
import { DeleteModel } from "./delete-model";
import { DownloadProgress } from "./download-progress";
import { ModelFacts } from "./model-facts";
import { isActive, useDownload, useStartDownloads } from "./store";
import { UseRules } from "./use-rules";

/** One model with everything that can be done with it. */
export function ModelRow({ model, others }: { model: LocalModel; others: readonly LocalModel[] }) {
  const download = useDownload(model.id);
  const { starting, start } = useStartDownloads();
  const active = isActive(download);
  const error = download?.state === "failed" ? download.error : null;
  return (
    <li className="flex flex-col gap-3 border-line border-t px-5 py-4 first:border-t-0">
      <div className="flex items-start gap-6">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <h3 className="select-text font-medium">{model.name}</h3>
            {model.recommended && <Badge tone="accent">Recommended</Badge>}
          </div>
          <p className="mt-0.5 max-w-prose text-pretty text-ink-2 text-xs">{model.description}</p>
        </div>
        <div className="flex h-8.5 shrink-0 items-center gap-1">
          {model.installed ? (
            <>
              <span className="mr-1 inline-flex items-center gap-1.5 text-success text-xs">
                <Check className="size-4" aria-hidden />
                Installed
              </span>
              <DeleteModel model={model} others={others} />
            </>
          ) : (
            // The error has its own button to try again.
            !active &&
            !error && (
              <Button
                icon={Download}
                size="sm"
                busy={starting}
                aria-label={`Download ${model.name}`}
                onClick={() => void start([model.id])}
              >
                Download
              </Button>
            )
          )}
        </div>
      </div>
      <ModelFacts model={model} />
      {!model.installed && <UseRules models={[model]} />}
      {!model.installed && active && <DownloadProgress download={download} name={model.name} />}
      {!model.installed && error && (
        <ErrorNotice compact error={error} onRetry={() => void start([model.id])} />
      )}
    </li>
  );
}
