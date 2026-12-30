/** The mirror of the backend. Only `start.ts`, `settings.ts`, `session.ts` and `setup.ts` write to it. */
import { create } from "zustand";
import { nameLanguages } from "@/i18n/names";
import type {
  AppError,
  AppEvent,
  Bootstrap,
  DownloadProgress,
  EngineMetrics,
  EngineStatus,
  PipelineActivity,
  PreviewState,
  SetupStatus,
  TranscriptSegment,
  VoiceRef,
} from "@/types";

export interface SetupState {
  /** `null` until the first check has finished. The last answer stays while a new check runs. */
  status: SetupStatus | null;
  checking: boolean;
  error: AppError | null;
}

export interface Backend extends Omit<Bootstrap, "segments"> {
  /** When a session began or ended last, on the clock of `performance.now()`. */
  switchedAt: number;
  activity: PipelineActivity;
  /** `null` until a session has measured something. */
  metrics: EngineMetrics | null;
  /** Lines of the running session, or of the last one, ordered by `sequence`. */
  lineIds: readonly string[];
  lines: Readonly<Record<string, TranscriptSegment>>;
  /** The session the lines belong to. */
  lineSession: string | null;
  /** By model id. A cancelled download disappears, a finished or failed one stays until its files are deleted. */
  downloads: Readonly<Record<string, DownloadProgress>>;
  /** The voice sample that is loading or playing, or the line whose voice is played again. */
  preview: { voice: VoiceRef; segmentId: string | null; state: Exclude<PreviewState, "stopped"> } | null;
  setup: SetupState;
}

export type AppState =
  | { phase: "starting"; error?: undefined; backend?: undefined }
  | { phase: "failed"; error: AppError; backend?: undefined }
  | { phase: "ready"; error?: undefined; backend: Backend };

export const appStore = create<AppState>(() => ({ phase: "starting" }));

const QUIET: PipelineActivity = {
  hearingSpeech: false,
  transcribing: 0,
  translating: 0,
  generatingVoice: 0,
  playingVoice: false,
};

/** Starting, running or stopping. */
export const isActive = ({ state }: EngineStatus) => state !== "idle" && state !== "failed";

/** The backend state outside of React. Throws before the start has finished, which is a defect. */
export function getBackend(state: AppState = appStore.getState()): Backend {
  if (state.phase !== "ready") throw new Error("The backend was used before the application had started.");
  return state.backend;
}

export function patchBackend(change: Partial<Backend>) {
  appStore.setState((state) => (state.phase === "ready" ? { backend: { ...state.backend, ...change } } : state));
}

/** The user has deleted a session, or all of them with `null`. A running one cannot be deleted. It has an id. */
export function forgetSession(id: string | null) {
  const { backend } = appStore.getState();
  if (!backend || backend.status.sessionId !== null) return;
  appStore.setState((current) =>
    current.phase === "ready" && (id === null || current.backend.lineSession === id)
      ? { backend: { ...current.backend, lines: {}, lineIds: [], speakers: [], metrics: null } }
      : current,
  );
}

/** The user has deleted the files of a model, or what a failed download has left. */
export function forgetDownload(id: string) {
  const { [id]: _, ...downloads } = getBackend().downloads;
  patchBackend({ downloads });
}

/** Reads the mirror of the backend. Works everywhere inside the shell and the pages. */
export const useBackend = <T>(selector: (backend: Backend) => T): T =>
  appStore((state) => selector(getBackend(state)));

export function fromBootstrap({ segments, ...rest }: Bootstrap): Backend {
  const sorted = segments.toSorted((a, b) => a.sequence - b.sequence);
  return {
    ...rest,
    languages: nameLanguages(rest.languages),
    switchedAt: -Infinity,
    activity: QUIET,
    metrics: null,
    lineIds: sorted.map((line) => line.id),
    lines: Object.fromEntries(sorted.map((line) => [line.id, line])),
    lineSession: rest.status.sessionId ?? sorted[0]?.sessionId ?? null,
    downloads: {},
    preview: null,
    setup: { status: null, checking: false, error: null },
  };
}

function withStatus(backend: Backend, status: EngineStatus): Partial<Backend> {
  const change: Partial<Backend> = { status };
  if (!isActive(status)) change.activity = QUIET;
  if (isActive(status) !== isActive(backend.status)) change.switchedAt = performance.now();
  if (status.sessionId !== null && status.sessionId !== backend.lineSession) {
    Object.assign(change, { lineSession: status.sessionId, lineIds: [], lines: {}, speakers: [], metrics: null });
  }
  return change;
}

function withLine(backend: Backend, line: TranscriptSegment): Partial<Backend> {
  // A correction in the history changes a line of another session. It does not belong here.
  if (line.sessionId !== backend.lineSession) return {};
  const known = backend.lines[line.id];
  if (known && known.revision >= line.revision) return {};
  const lines = { ...backend.lines, [line.id]: line };
  if (known) return { lines };
  // New lines nearly always belong at the end, so the search starts there.
  const position = backend.lineIds.findLastIndex((id) => (lines[id]?.sequence ?? 0) < line.sequence) + 1;
  return { lines, lineIds: backend.lineIds.toSpliced(position, 0, line.id) };
}

/** What one event changes. Settings and notices are handled in `start.ts`. */
export function applyEvent(backend: Backend, event: AppEvent): Partial<Backend> {
  switch (event.type) {
    case "status":
      return withStatus(backend, event.status);
    case "activity":
      return { activity: event.activity };
    case "segment":
      return withLine(backend, event.segment);
    case "segment_removed": {
      if (!backend.lines[event.segmentId]) return {};
      const { [event.segmentId]: _, ...lines } = backend.lines;
      return { lines, lineIds: backend.lineIds.filter((id) => id !== event.segmentId) };
    }
    case "speakers": {
      const other = event.speakers.some((speaker) => speaker.sessionId !== backend.lineSession);
      return other ? {} : { speakers: event.speakers };
    }
    case "metrics":
      return { metrics: event.metrics };
    case "connections":
      return { connections: event.connections };
    case "download": {
      const { [event.progress.modelId]: _, ...others } = backend.downloads;
      const gone = event.progress.state === "cancelled";
      return { downloads: gone ? others : { ...others, [event.progress.modelId]: event.progress } };
    }
    case "voice_preview": {
      const { voice, segmentId, state } = event;
      return { preview: state === "stopped" ? null : { voice, segmentId, state } };
    }
    case "settings":
    case "notice":
      return {};
  }
}
