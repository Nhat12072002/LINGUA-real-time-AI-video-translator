/** The models that can run on this computer. All components share one list. */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { ipc, toAppError } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { appStore, forgetDownload, useBackend } from "@/stores/backend";
import { refreshSetup } from "@/stores/setup";
import { reloadVoices } from "@/stores/voices";
import type { AppError, DownloadProgress, LocalModel } from "@/types";

interface ModelList {
  /** `null` until the list has been loaded once. */
  models: readonly LocalModel[] | null;
  loading: boolean;
  error: AppError | null;
}

const EMPTY: ModelList = { models: null, loading: false, error: null };
const modelStore = create<ModelList>(() => EMPTY);
/** An answer to an older question is ignored. */
let latest = 0;

export async function loadModels(): Promise<void> {
  latest += 1;
  const run = latest;
  modelStore.setState({ loading: true });
  try {
    const models = await ipc.listLocalModels();
    if (run === latest) modelStore.setState({ models, loading: false, error: null });
  } catch (error) {
    if (run === latest) modelStore.setState({ loading: false, error: toAppError(error) });
  }
}

type Downloads = Readonly<Record<string, DownloadProgress>>;

const justInstalled = (now: Downloads, before: Downloads) =>
  Object.values(now)
    .filter(({ modelId, state }) => state === "installed" && before[modelId]?.state !== "installed")
    .map((download) => download.modelId);

appStore.subscribe(({ phase, backend: now }, { phase: phaseBefore, backend: before }) => {
  if (phase === "starting" && phaseBefore !== "starting") {
    latest += 1;
    modelStore.setState(EMPTY);
  }
  if (!now || !before || now.downloads === before.downloads) return;
  const installed = justInstalled(now.downloads, before.downloads);
  const { models, loading } = modelStore.getState();
  if (installed.length === 0 || (models === null && !loading)) return;
  // At once, so that a finished row never offers the download again for a moment.
  modelStore.setState({ models: models?.map((m) => (installed.includes(m.id) ? { ...m, installed: true } : m)) ?? null });
  void loadModels();
});

export interface LocalModels extends ModelList {
  reload: () => Promise<void>;
}

/** Loads the list when it is needed for the first time and keeps it up to date after downloads. */
export function useLocalModels(): LocalModels {
  const state = modelStore();
  const missing = state.models === null && !state.loading && state.error === null;
  useEffect(() => {
    // Several components of a page can need the list in the same moment. The first one asks for all of them.
    if (missing && !modelStore.getState().loading) void loadModels();
  }, [missing]);
  return { ...state, reload: loadModels };
}

export const useDownload = (id: string): DownloadProgress | undefined => useBackend((backend) => backend.downloads[id]);

/** Waiting, loading or being checked. A finished or failed download is over. */
export const isActive = (download: DownloadProgress | undefined): download is DownloadProgress =>
  download !== undefined && ["queued", "downloading", "verifying", "unpacking"].includes(download.state);

/** Queues downloads. They continue in the background, also when the page is closed. */
export function useStartDownloads() {
  const [starting, setStarting] = useState(false);
  const start = async (ids: readonly string[]) => {
    setStarting(true);
    await ipc.downloadModels([...ids]).catch(showError);
    setStarting(false);
  };
  return { starting, start };
}

/** Stops a download and removes the part that is already there. Resolves to false when that failed. */
export async function cancelDownload(id: string): Promise<boolean> {
  try {
    await ipc.cancelDownload(id);
    return true;
  } catch (error) {
    showError(error);
    return false;
  }
}

/**
 * Removes a model, or what a failed download has left of it. No event tells that, so everything that depends on the
 * model is asked again here. Rejects when a file is in use, so that whoever asked can show the reason.
 */
export async function deleteModel(id: string): Promise<void> {
  const models = await ipc.deleteModel(id);
  latest += 1;
  modelStore.setState({ models, loading: false, error: null });
  forgetDownload(id);
  void refreshSetup();
  void reloadVoices();
}
