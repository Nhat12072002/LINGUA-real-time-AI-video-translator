import { Download, RotateCw, X } from "lucide-react";
import { Button, IconButton } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { Tooltip } from "@/components/ui/tooltip";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { cancelDownload, downloadModel, useVoices } from "@/stores/voices";

type Phase =
  | { name: "missing" }
  /** `part` is `null` while the end is not known. */
  | { name: "working"; text: string; part: number | null }
  | { name: "finishing" }
  | { name: "failed"; message: string };

function usePhase(modelId: string): Phase {
  const download = useBackend((backend) => backend.downloads[modelId]);
  const { loading } = useVoices();
  switch (download?.state) {
    case "queued":
      return { name: "working", text: t("Waiting"), part: 0 };
    case "downloading": {
      const part = download.totalBytes > 0 ? download.downloadedBytes / download.totalBytes : 0;
      return { name: "working", text: t("Downloading, {percent}%", { percent: Math.floor(part * 100) }), part };
    }
    case "verifying":
      return { name: "working", text: t("Checking the files"), part: null };
    case "unpacking":
      return { name: "working", text: t("Unpacking"), part: null };
    case "failed":
      return { name: "failed", message: fromBackend(download.error?.message) ?? t("The download failed.") };
    case "installed":
      // The list of voices is asked for again. If that fails, another download ends at once and repeats it.
      return loading ? { name: "finishing" } : { name: "missing" };
    default:
      return { name: "missing" };
  }
}

/** Name and size of a model, as far as the catalogue is known. */
function useModel(modelId: string) {
  const { models } = useVoices();
  const model = models.find(({ id }) => id === modelId);
  return model && { name: fromBackend(model.name), size: formatBytes(model.downloadBytes) };
}

/** A circle that fills. It has the size of an icon. */
function Ring({ part }: { part: number | null }) {
  const length = 2 * Math.PI * 6;
  return (
    <svg viewBox="0 0 16 16" fill="none" strokeWidth="2" className={cn("size-4 -rotate-90", part === null && "animate-spin")} aria-hidden>
      <circle cx="8" cy="8" r="6" className="stroke-line-strong" />
      <circle
        cx="8"
        cy="8"
        r="6"
        strokeLinecap="round"
        strokeDasharray={length}
        strokeDashoffset={length * (1 - Math.max(0.04, part ?? 0.3))}
        className="stroke-accent transition-[stroke-dashoffset] duration-200"
      />
    </svg>
  );
}

export interface ModelDownloadProps {
  modelId: string;
  /** Only an icon, for a row. */
  compact?: boolean;
  /** Of the icon. */
  size?: "sm" | "md";
  tabIndex?: number;
  className?: string;
}

/** Downloads the model of a voice and shows how far it is. One model can bring several voices, and all of them show it. */
export function ModelDownload({ modelId, compact, size: iconSize = "sm", tabIndex, className }: ModelDownloadProps) {
  const phase = usePhase(modelId);
  const model = useModel(modelId);
  const start = onFirstClick(() => downloadModel(modelId));
  const cancel = onFirstClick(() => cancelDownload(modelId));
  const offer = model ? t("Download {name} ({size})", model) : t("Download the voice");

  if (compact) {
    const icon = { size: iconSize, variant: "secondary", tabIndex, className: cn("rounded-full", className) } as const;
    switch (phase.name) {
      case "working": {
        const label = t("{state}. Click to cancel", { state: phase.text });
        return (
          <Tooltip label={label}>
            <Button {...icon} aria-label={label} onClick={cancel} className={cn(icon.className, "px-0", iconSize === "sm" ? "w-7" : "w-8.5")}>
              <Ring part={phase.part} />
            </Button>
          </Tooltip>
        );
      }
      case "finishing":
        return <IconButton icon={Download} label={t("Getting the voices ready")} busy {...icon} />;
      case "failed":
        return (
          <IconButton
            icon={RotateCw}
            label={t("{problem} Click to try again", { problem: phase.message })}
            onClick={start}
            {...icon}
            className={cn(icon.className, "text-danger")}
          />
        );
      default:
        return <IconButton icon={Download} label={offer} onClick={start} {...icon} />;
    }
  }

  switch (phase.name) {
    case "working":
      return (
        <div className={cn("flex h-7 min-w-0 items-center gap-2", className)}>
          <div className="min-w-0 flex-1">
            <p className="truncate text-2xs text-ink-2 tabular-nums">{phase.text}</p>
            <Progress
              value={phase.part}
              label={model ? t("Download of {name}", { name: model.name }) : t("Download of the voice")}
              className="mt-0.5 h-1"
            />
          </div>
          <IconButton icon={X} label={t("Cancel the download")} size="sm" onClick={cancel} />
        </div>
      );
    case "finishing":
      return (
        <p role="status" className={cn("flex h-7 items-center gap-2 text-ink-2 text-xs", className)}>
          <Spinner className="[&_svg]:size-3.5" /> {t("Getting the voices ready")}
        </p>
      );
    case "failed":
      return (
        <div className={cn("flex min-w-0 items-center gap-2", className)}>
          <Button size="sm" icon={RotateCw} onClick={start}>
            {t("Try again")}
          </Button>
          <p className="line-clamp-2 min-w-0 text-2xs text-danger" title={phase.message}>
            {phase.message}
          </p>
        </div>
      );
    default:
      return (
        <Button size="sm" icon={Download} onClick={start} aria-label={offer} className={className}>
          {t("Download")}
          {model && <span className="font-normal text-ink-2 tabular-nums">{model.size}</span>}
        </Button>
      );
  }
}
