/** Connects the interface to the backend. */
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listen } from "@/lib/events";
import { ipc, toAppError } from "@/lib/ipc";
import { showError, showNotice } from "@/lib/notify";
import type { AppEvent } from "@/types";
import { appStore, applyEvent, fromBootstrap, getBackend, patchBackend } from "./backend";
import { resetRouter } from "./router";
import { receiveSettings } from "./settings";
import { refreshSetup, watchSetup } from "./setup";

function receive(event: AppEvent) {
  if (event.type === "settings") return receiveSettings(event.settings);
  if (event.type === "notice") return showNotice(event.notice);
  const before = getBackend().status;
  patchBackend(applyEvent(getBackend(), event));
  // A session that breaks down on its own. A failed start is reported by `startSession` in the same toast.
  if (event.type === "status" && event.status.state === "failed" && before.state !== "failed" && event.status.error) {
    showError(event.status.error);
  }
}

let cleanUp: (() => void) | null = null;

/** Ends the connection. Needed before another start and in tests. */
export function disconnect() {
  cleanUp?.();
  cleanUp = null;
}

/**
 * Subscribes first and asks for the state afterwards, so no event is lost. Events that arrive
 * before the answer are kept and applied on top of it. Can be called again after a failure.
 */
export async function start(): Promise<void> {
  disconnect();
  let active = true;
  let early: AppEvent[] | null = [];
  let unlisten: UnlistenFn | undefined;
  let unwatch: (() => void) | undefined;
  cleanUp = () => {
    active = false;
    unlisten?.();
    unwatch?.();
  };
  appStore.setState({ phase: "starting" }, true);
  try {
    // `onAppEvent` does not tell when the listener is ready, and that is the point here.
    const stop = await listen<AppEvent>("lingua:event", (event) => {
      if (!active) return;
      if (early) early.push(event);
      else receive(event);
    });
    if (!active) return stop();
    unlisten = stop;
    const state = await ipc.bootstrap();
    if (!active) return;
    appStore.setState({ phase: "ready", backend: fromBootstrap(state) }, true);
    receiveSettings(state.settings);
    const waiting = early;
    early = null;
    waiting.forEach(receive);
    resetRouter(getBackend().settings.general.setupDone ? { page: "dashboard" } : { page: "setup" });
    unwatch = watchSetup();
    void refreshSetup();
  } catch (error) {
    if (!active) return;
    disconnect();
    appStore.setState({ phase: "failed", error: toAppError(error) }, true);
  }
}
