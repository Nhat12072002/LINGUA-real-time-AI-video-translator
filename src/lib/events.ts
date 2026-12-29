/** Events of the backend. See `AppEvent` and `AudioLevels` in `lingua-types`. */
import { listen as listenAnywhere } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { AppEvent, AudioLevels } from "@/types";

/** Only what is meant for this window. The overlay does not need the 20 levels per second of the main window. */
export const listen = <T>(name: string, handler: (payload: T) => void) =>
  listenAnywhere<T>(name, (event) => handler(event.payload), { target: getCurrentWindow().label });

/** Listens until the returned function is called, also when that happens before the listener is ready. */
function subscribe<T>(name: string, handler: (payload: T) => void): () => void {
  const ready = listen(name, handler);
  return () => {
    void ready.then((stop) => stop());
  };
}

export const onAppEvent = (handler: (event: AppEvent) => void) => subscribe("lingua:event", handler);

/** The user has pressed the shortcut of the overlay while it says that the subtitles are hidden. They stay. */
export const onStay = (handler: () => void) => subscribe("lingua:stay", handler);

/** About 20 times per second while a session runs. Draw it, do not put it into React state. */
export const onLevels = (handler: (levels: AudioLevels) => void) => subscribe("lingua:levels", handler);
