/** Devices and applications of this computer, and what a capture source means among them. */
import { useEffect } from "react";
import { ipc } from "@/lib/ipc";
import { type AsyncData, useAsync } from "@/lib/useAsync";
import type { AudioApp, AudioDevice, CaptureSource } from "@/types";

/** Asks again whenever the user comes back to LINGUA, because that is when something was plugged in or started. */
function useFresh<T>(load: () => Promise<T>): AsyncData<T> {
  const result = useAsync(load, []);
  const { reload } = result;
  useEffect(() => {
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [reload]);
  return result;
}

export const useAudioDevices = (): AsyncData<AudioDevice[]> => useFresh(ipc.listAudioDevices);
export const useAudioApps = (): AsyncData<AudioApp[]> => useFresh(ipc.listAudioApps);

/** The running application that a saved choice stands for. After a restart it has another process id. */
export function findApp(
  apps: readonly AudioApp[],
  { processId, executable }: Extract<CaptureSource, { type: "application" }>,
): AudioApp | undefined {
  const same = apps.filter((app) => app.executable.toLowerCase() === executable.toLowerCase());
  return same.find((app) => app.processId === processId) ?? same[0];
}
