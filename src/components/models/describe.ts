/** Turns download progress into sentences and sums. */
import { formatBytes, formatDuration, formatSpeed } from "@/lib/format";
import type { DownloadProgress, LocalModel, LocalModelKind } from "@/types";
import { isActive } from "./store";

const MINUTE = 60_000;

/** The job of a kind of model, as a person would call it. */
export const MODEL_JOBS: Record<LocalModelKind, string> = {
  recognition: "Speech recognition",
  instant_text: "Instant text",
  translation: "Translation",
  quick_translation: "Quick translation",
  voice: "Voices",
  speaker_identification: "Telling speakers apart",
};

/** What a model adds when LINGUA works without it. */
export const EXTRAS: Partial<Record<LocalModelKind, string>> = {
  instant_text: "Shows words while they are spoken",
  quick_translation: "Translates before a sentence has ended",
  voice: "Speaks the translation nearly at once",
  speaker_identification: "Gives every speaker a colour and a voice",
};

/** Full minutes, because a countdown of seconds would jump with every change of the speed. */
export function formatRemaining(bytes: number, bytesPerSecond: number): string | null {
  if (bytesPerSecond <= 0) return null;
  const ms = (bytes / bytesPerSecond) * 1000;
  return ms < MINUTE ? "Less than a minute left" : `About ${formatDuration(Math.ceil(ms / MINUTE) * MINUTE)} left`;
}

/** Whether a model can work with a language. An empty list stands for all of them, `null` for one that is detected. */
export const knows = ({ languages }: Pick<LocalModel, "languages">, code: string | null) =>
  code === null || languages.length === 0 || languages.includes(code);

const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");

export function describeDownload({ state, downloadedBytes, totalBytes, bytesPerSecond }: DownloadProgress): string {
  switch (state) {
    case "queued":
      return "Waiting to start";
    case "downloading":
      if (bytesPerSecond === 0 && downloadedBytes === 0) return "Starting";
      return join(
        `${formatBytes(downloadedBytes)} of ${formatBytes(totalBytes)}`,
        bytesPerSecond > 0 ? formatSpeed(bytesPerSecond) : null,
        formatRemaining(totalBytes - downloadedBytes, bytesPerSecond),
      );
    case "verifying":
      return "Checking the files";
    case "unpacking":
      return "Unpacking";
    case "installed":
      return "Installed";
    case "cancelled":
      return "Cancelled";
    case "failed":
      return "The download failed";
  }
}

/** 0 to 1, or `null` while nobody can say how long it takes. */
export function progressOf({ state, downloadedBytes, totalBytes }: DownloadProgress): number | null {
  if (state === "verifying" || state === "unpacking" || totalBytes === 0) return null;
  return downloadedBytes / totalBytes;
}

export const totalSize = (models: readonly LocalModel[]) =>
  models.reduce((sum, model) => sum + model.downloadBytes, 0);

export interface SetProgress {
  totalBytes: number;
  loadedBytes: number;
  bytesPerSecond: number;
  /** Models that are waiting or loading. */
  active: number;
  /** Models that nobody loads: the download has failed, was cancelled or has not started. */
  idle: number;
  failed: DownloadProgress[];
  installed: number;
}

/** Several downloads as one. Downloads run one after the other, so their speeds can be added. */
export function sumUp(models: readonly LocalModel[], downloads: Readonly<Record<string, DownloadProgress>>): SetProgress {
  const sum: SetProgress = {
    totalBytes: totalSize(models),
    loadedBytes: 0,
    bytesPerSecond: 0,
    active: 0,
    idle: 0,
    failed: [],
    installed: 0,
  };
  for (const model of models) {
    const download = downloads[model.id];
    if (model.installed) {
      sum.installed += 1;
      sum.loadedBytes += model.downloadBytes;
    } else if (download?.state === "failed") {
      sum.failed.push(download);
    } else if (isActive(download)) {
      sum.active += 1;
      sum.loadedBytes += download.downloadedBytes;
      sum.bytesPerSecond += download.bytesPerSecond;
    }
  }
  sum.idle = models.length - sum.active - sum.installed;
  return sum;
}
