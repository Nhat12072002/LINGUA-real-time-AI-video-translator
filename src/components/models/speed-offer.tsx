import { Check, Download, Zap } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { sentenceGap, sentences, t } from "@/i18n";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { useSetup } from "@/stores/setup";
import type { LocalModel, LocalModelKind } from "@/types";
import { decline, useDeclined } from "./declined";
import { TotalProgress, useModelSet } from "./download-panel";
import { cancelDownload, useLocalModels, useStartDownloads } from "./store";

const FAST: readonly LocalModelKind[] = ["instant_text", "quick_translation", "voice"];

function describe(offered: readonly LocalModel[]): string {
  const [writes, translates, speaks] = FAST.map((kind) => offered.some((model) => model.kind === kind));
  const helpers = [];
  if (writes && translates) {
    helpers.push(
      t("Two helpers write and translate while somebody is still speaking, so that you read along with the video."),
    );
  } else if (writes) {
    helpers.push(t("Another model writes the words down while somebody is still speaking."));
  } else if (translates) {
    helpers.push(t("A small model for your languages translates the first words before a sentence has ended."));
  }
  if (speaks) helpers.push(t("A small voice speaks the translation nearly at once."));
  return sentences(...helpers);
}

/**
 * Offers the models that work while somebody is still speaking, and a voice that does not have to be waited for.
 * LINGUA runs without them, so this appears only when nothing that is needed is missing.
 */
export function SpeedOffer({ className }: { className?: string }) {
  const { ready, optionalModels } = useSetup();
  const declined = useDeclined();
  const { models: all } = useLocalModels();
  const offered = all?.filter(({ id, kind }) => FAST.includes(kind) && optionalModels.includes(id) && !declined.includes(id));
  const { models, sum } = useModelSet(ready ? (offered ?? []).map(({ id }) => id) : []);
  const { starting, start } = useStartDownloads();
  const open = models?.filter((model) => !model.installed && !declined.includes(model.id)) ?? [];
  const done = sum.installed > 0 && open.length === 0;
  if (!done && open.length === 0) return null;

  const ids = open.map((model) => model.id);
  const failed = sum.failed[0]?.error;
  const Icon = done ? Check : Zap;
  return (
    <section
      aria-label={t("Faster translation")}
      className={cn("rounded-lg border border-accent/30 bg-accent/8 px-4 py-3", className)}
    >
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <Icon className={cn("size-4.5 shrink-0", done ? "text-success" : "text-accent")} aria-hidden />
        <p className="min-w-0 flex-1 basis-72 text-pretty">
          <span className="font-medium">{done ? t("LINGUA is faster now.") : t("LINGUA can be faster.")}</span>
          {sentenceGap()}
          <span className="text-ink-2">{done ? t("You notice it from your next translation on.") : describe(open)}</span>
        </p>
        {!done &&
          (sum.active > 0 ? (
            <Button size="sm" onClick={onFirstClick(() => ids.forEach((id) => void cancelDownload(id)))}>
              {t("Cancel download")}
            </Button>
          ) : (
            <div className="flex gap-2">
              <Button size="sm" variant="ghost" onClick={() => decline(ids)}>
                {t("No, thanks")}
              </Button>
              {!failed && (
                <Button size="sm" variant="primary" icon={Download} busy={starting} onClick={onFirstClick(() => void start(ids))}>
                  {t("Download {size}", { size: formatBytes(sum.totalBytes - sum.loadedBytes) })}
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
        <ErrorNotice compact error={failed} className="mt-3" onRetry={() => void start(ids)} />
      )}
    </section>
  );
}
