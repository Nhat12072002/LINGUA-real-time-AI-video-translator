/** A stand-in for the backend in tests. Never imported by the application. */
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { AppError, AppEvent, AudioLevels, Bootstrap, ErrorCode, Language, Settings } from "@/types";
import { version } from "../../package.json";
import defaults from "./defaults.json";

type Handler = (args: Record<string, unknown>) => unknown;

/** Fresh copies, so that a test cannot change the values of the next one. */
export const defaultSettings = () => structuredClone(defaults.settings) as Settings;
export const allLanguages = () => structuredClone(defaults.languages) as Language[];

export function emptyBootstrap(change: Partial<Bootstrap> = {}): Bootstrap {
  return {
    version,
    settings: defaultSettings(),
    languages: allLanguages(),
    providers: [],
    connections: [],
    status: structuredClone(defaults.status) as Bootstrap["status"],
    segments: [],
    speakers: [],
    ...change,
  };
}

export function appError(code: ErrorCode, message: string, hint: string | null = null): AppError {
  return { code, message, hint, retryable: false };
}

/**
 * Answers the given commands. A handler that throws an `AppError` rejects the
 * call. A command without a handler fails the test with its name.
 */
export function mockBackend(handlers: Record<string, Handler>, windowLabel = "main") {
  const calls: { command: string; args: Record<string, unknown> }[] = [];
  mockWindows(windowLabel);
  mockIPC(
    (command, args) => {
      const plain = (args ?? {}) as Record<string, unknown>;
      calls.push({ command, args: plain });
      const handler = handlers[command];
      if (handler) return handler(plain);
      if (command.startsWith("plugin:")) return null;
      throw new Error(`The test does not expect the command "${command}".`);
    },
    { shouldMockEvents: true },
  );
  return {
    calls,
    /** Arguments of every call of one command. */
    argsOf: (command: string) => calls.filter((c) => c.command === command).map((c) => c.args),
    emit: (event: AppEvent) => emit("lingua:event", event),
    emitLevels: (levels: AudioLevels) => emit("lingua:levels", levels),
  };
}
