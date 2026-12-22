/** Start and stop of a session, with every error shown to the user. */
import { useEffect, useState } from "react";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import type { EngineStatus } from "@/types";
import { applyEvent, getBackend, patchBackend, useBackend } from "./backend";
import { settingsSaved } from "./settings";

const receive = (status: EngineStatus) => patchBackend(applyEvent(getBackend(), { type: "status", status }));

/**
 * The answer of a command and the events travel separately. An event is newer than
 * the answer in every case that matters, so the answer counts only without an event.
 */
async function run(command: () => Promise<EngineStatus>, shown: EngineStatus): Promise<boolean> {
  const before = getBackend().status;
  receive(shown);
  try {
    const answer = await command();
    if (getBackend().status === shown) receive(answer);
    return true;
  } catch (error) {
    if (getBackend().status === shown) receive(before);
    else if (getBackend().status.state === shown.state) {
      // The command failed and no event will finish the change. A failed stop still listens, and must say so.
      receive({ ...getBackend().status, state: before.state === "failed" ? "idle" : before.state });
    }
    showError(error);
    return false;
  }
}

/** Starts listening. Resolves to false when that failed; the user has been told why. */
export async function startSession(): Promise<boolean> {
  const { status } = getBackend();
  if (status.state !== "idle" && status.state !== "failed") return false;
  return run(
    async () => {
      await settingsSaved();
      return ipc.startSession();
    },
    { ...status, state: "starting", detail: null, error: null },
  );
}

/** Stops at once, also while the session is still starting. */
export async function stopSession(): Promise<boolean> {
  const { status } = getBackend();
  if (status.state !== "listening" && status.state !== "starting") return false;
  return run(ipc.stopSession, { ...status, state: "stopping", detail: null });
}

export interface SessionControl {
  status: EngineStatus;
  /** Sound is being captured. */
  running: boolean;
  starting: boolean;
  stopping: boolean;
  /** Starting, running or stopping. */
  active: boolean;
  start: () => Promise<boolean>;
  stop: () => Promise<boolean>;
}

/** The state of the session and its two actions. For the running time use `useElapsed` or `<SessionClock/>`. */
export function useSession(): SessionControl {
  const status = useBackend((backend) => backend.status);
  const { state } = status;
  return {
    status,
    running: state === "listening",
    starting: state === "starting",
    stopping: state === "stopping",
    active: state === "starting" || state === "listening" || state === "stopping",
    start: startSession,
    stop: stopSession,
  };
}

/**
 * Milliseconds since the session started, 0 without one. Renders once per second,
 * which is why it is not part of `useSession`: a whole page should not do that.
 */
export function useElapsed(): number {
  const startedAt = useBackend(({ status }) =>
    status.state === "listening" || status.state === "stopping" ? status.startedAt : null,
  );
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (startedAt === null) return;
    // The next full second of the session, so that the clock never skips one.
    let timer = 0;
    const tick = () => {
      setNow(Date.now());
      timer = window.setTimeout(tick, 1000 - ((Date.now() - startedAt) % 1000));
    };
    tick();
    return () => window.clearTimeout(timer);
  }, [startedAt]);
  return startedAt === null ? 0 : Math.max(0, now - startedAt);
}
