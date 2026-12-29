/** Turns download progress into sentences and sums. */
import { type Message, msg, t } from "@/i18n";
import { formatBytes, formatDuration, formatSpeed } from "@/lib/format";
import type { DownloadProgress, LocalModel, LocalModelKind } from "@/types";
import { isActive } from "./store";

const MINUTE = 60_000;

/** The job of a kind of model, as a person would call it. */
export const MODEL_JOBS: Record<LocalModelKind, Message> = {
  recognition: msg("Speech recognition"),
  instant_text: msg("Instant text"),
  translation: msg("Translation"),
  quick_translation: msg("Quick translation"),
  voice: msg("Voices"),
  speaker_identification: msg("Telling speakers apart"),
};

/** What a model adds when LINGUA works without it. */
export const EXTRAS: Partial<Record<LocalModelKind, Message>> = {
  instant_text: msg("Shows words while they are spoken"),
  quick_translation: msg("Translates before a sentence has ended"),
  voice: msg("Speaks the translation nearly at once"),
  speaker_identification: msg("Gives every speaker a colour and a voice"),
};

/** Full minutes, because a countdown of seconds would jump with every change of the speed. */
export function formatRemaining(bytes: number, bytesPerSecond: number): string | null {
  if (bytesPerSecond <= 0) return null;
  const ms = (bytes / bytesPerSecond) * 1000;
  if (ms < MINUTE) return t("Less than a minute left");
  return t("About {time} left", { time: formatDuration(Math.ceil(ms / MINUTE) * MINUTE) });
}

/** Whether a model can work with a language. An empty list stands for all of them, `null` for one that is detected. */
export const knows = ({ languages }: Pick<LocalModel, "languages">, code: string | null) =>
  code === null || languages.length === 0 || languages.includes(code);

const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");

export function describeDownload({ state, downloadedBytes, totalBytes, bytesPerSecond }: DownloadProgress): string {
  switch (state) {
    case "queued":
      return t("Waiting to start");
    case "downloading":
      if (bytesPerSecond === 0 && downloadedBytes === 0) return t("Starting");
      return join(
        t("{loaded} of {total}", { loaded: formatBytes(downloadedBytes), total: formatBytes(totalBytes) }),
        bytesPerSecond > 0 ? formatSpeed(bytesPerSecond) : null,
        formatRemaining(totalBytes - downloadedBytes, bytesPerSecond),
      );
    case "verifying":
      return t("Checking the files");
    case "unpacking":
      return t("Unpacking");
    case "installed":
      return t("Installed");
    case "cancelled":
      return t("Cancelled");
    case "failed":
      return t("The download failed");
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
