import { Check, Download, Zap } from "lucide-react";
import { create } from "zustand";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import { TotalProgress, useModelSet } from "./download-panel";
import { cancelDownload, useStartDownloads } from "./store";

/** Until LINGUA is started again. The models stay in the settings. */
const useDeclined = create<{ declined: boolean }>(() => ({ declined: false }));

/**
 * Offers the packs that translate while somebody is still speaking. LINGUA works without them, so this
 * appears only when nothing that is needed is missing.
 */
export function QuickOffer({ className }: { className?: string }) {
  const { ready, status } = useSetup();
  const translates = useSettings(({ features }) => features.translatedSubtitles || features.voice);
  const { declined } = useDeclined();
  const { models, sum } = useModelSet(ready && translates ? (status?.translation.missingModels ?? []) : []);
  const { starting, start } = useStartDownloads();
  const open = models?.filter((model) => !model.installed) ?? [];
  if (!models || models.length === 0 || (declined && sum.active === 0)) return null;

  const done = open.length === 0;
  const failed = sum.failed[0]?.error;
  const Icon = done ? Check : Zap;
  return (
    <section
      aria-label="Quick translation"
      className={cn("rounded-lg border border-accent/30 bg-accent/8 px-4 py-3", className)}
    >
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <Icon className={cn("size-4.5 shrink-0", done ? "text-success" : "text-accent")} aria-hidden />
        <p className="min-w-0 flex-1 basis-72 text-pretty">
          <span className="font-medium">
            {done ? "The quick translation is ready." : "Read along while people are still speaking."}
          </span>{" "}
          <span className="text-ink-2">
            {done
              ? "Your next translation uses it."
              : "A small model for your languages translates the first words before the sentence has ended."}
          </span>
        </p>
        {!done &&
          (sum.active > 0 ? (
            <Button size="sm" onClick={() => open.forEach((model) => void cancelDownload(model.id))}>
              Cancel download
            </Button>
          ) : (
            <div className="flex gap-2">
              <Button size="sm" variant="ghost" onClick={() => useDeclined.setState({ declined: true })}>
                Not now
              </Button>
              {!failed && (
                <Button
                  size="sm"
                  variant="primary"
                  icon={Download}
                  busy={starting}
                  onClick={() => void start(open.map((model) => model.id))}
                >
                  Download {formatBytes(sum.totalBytes - sum.loadedBytes)}
                </Button>
              )}
            </div>
          ))}
      </div>
      {sum.active > 0 && (
        <div className="mt-3">
          <TotalProgress sum={sum} />
        </div>
      )}
      {failed && sum.active === 0 && (
        <ErrorNotice compact error={failed} className="mt-3" onRetry={() => void start(open.map((model) => model.id))} />
      )}
    </section>
  );
}
