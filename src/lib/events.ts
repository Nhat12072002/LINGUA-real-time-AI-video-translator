/** Events of the backend. See `AppEvent` and `AudioLevels` in `lingua-types`. */
import { listen } from "@tauri-apps/api/event";
import type { AppEvent, AudioLevels } from "@/types";

/** Listens until the returned function is called, also when that happens before the listener is ready. */
function subscribe<T>(name: string, handler: (payload: T) => void): () => void {
  const ready = listen<T>(name, (event) => handler(event.payload));
  return () => {
    void ready.then((stop) => stop());
  };
}

export const onAppEvent = (handler: (event: AppEvent) => void) => subscribe("lingua:event", handler);

/** About 20 times per second while a session runs. Draw it, do not put it into React state. */
export const onLevels = (handler: (levels: AudioLevels) => void) => subscribe("lingua:levels", handler);
