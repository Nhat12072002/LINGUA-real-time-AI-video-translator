/** Whether recognition, translation and speech could start right now. */
import { ipc, toAppError } from "@/lib/ipc";
import type { ServiceKind, ServiceState, SetupStatus } from "@/types";
import { appStore, type Backend, getBackend, patchBackend, useBackend } from "./backend";
import { settingsSaved, useSettings } from "./settings";

let latest = 0;

/** Checks again. Happens on its own after a change of settings, connections or downloads. */
export async function refreshSetup(): Promise<void> {
  if (appStore.getState().phase !== "ready") return;
  latest += 1;
  const run = latest;
  patchBackend({ setup: { ...getBackend().setup, checking: true } });
  await settingsSaved();
  if (run !== latest) return;
  try {
    const status = await ipc.setupStatus();
    if (run === latest) patchBackend({ setup: { status, checking: false, error: null } });
  } catch (error) {
    if (run === latest) patchBackend({ setup: { status: null, checking: false, error: toAppError(error) } });
  }
}

/** What decides whether a connection can be used. The time of the last check does not. */
const usable = ({ connections }: Backend) =>
  JSON.stringify(connections.map((c) => [c.id, c.status, c.hasKey, c.endpoint, c.region, c.models]));

const installed = (backend: Backend) =>
  Object.values(backend.downloads).filter((download) => download.state === "installed").length;

/** Repeats the check whenever something changes that the answer depends on. */
export function watchSetup(): () => void {
  return appStore.subscribe(({ backend: now }, { backend: before }) => {
    if (!now || !before || now === before) return;
    const [a, b] = [now.settings, before.settings];
    const changed =
      a.recognition !== b.recognition ||
      a.translation !== b.translation ||
      a.dubbing !== b.dubbing ||
      a.privacy !== b.privacy ||
      (now.connections !== before.connections && usable(now) !== usable(before)) ||
      installed(now) > installed(before);
    if (changed) void refreshSetup();
  });
}

/** The jobs that the current mode needs. Recognition is always one of them. */
export function requiredServices(features: Backend["settings"]["features"]): ServiceKind[] {
  const needed: ServiceKind[] = ["recognition"];
  if (features.translatedSubtitles || features.voice) needed.push("translation");
  if (features.voice) needed.push("speech");
  return needed;
}

export interface Setup {
  /** `null` until the first check has finished. */
  status: SetupStatus | null;
  checking: boolean;
  error: Backend["setup"]["error"];
  /** True when everything that the current mode needs is ready. */
  ready: boolean;
  /** The needed services that are not ready, each with its `problem` and `missingModels`. */
  missing: ServiceState[];
  /** Local models that have to be downloaded for the current mode, without duplicates. */
  missingModels: string[];
  /** Local models that would help in the current mode, although it works without them. */
  optionalModels: string[];
  refresh: () => Promise<void>;
}

export function useSetup(): Setup {
  const { status, checking, error } = useBackend((backend) => backend.setup);
  const features = useSettings((settings) => settings.features);
  const needed = status ? requiredServices(features).map((kind) => status[kind]) : [];
  const missing = needed.filter((service) => !service.ready);
  return {
    status,
    checking,
    error,
    ready: status !== null && missing.length === 0,
    missing,
    missingModels: [...new Set(missing.flatMap((service) => service.missingModels))],
    optionalModels: [...new Set(needed.flatMap((service) => service.optionalModels))],
    refresh: refreshSetup,
  };
}
