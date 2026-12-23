/** Starts the stores with a stand-in backend, for tests of components and pages. Never imported by the application. */
import { emptyBootstrap, mockBackend } from "@/test/backend";
import { start } from "@/stores/start";
import type { Bootstrap, EngineState, EngineStatus, SetupStatus, TranscriptSegment } from "@/types";

export function exampleLine(change: Partial<TranscriptSegment> = {}): TranscriptSegment {
  return {
    id: "a",
    sessionId: "s1",
    sequence: 1,
    revision: 1,
    startMs: 0,
    endMs: 1500,
    originalText: "What are you doing here?",
    translatedText: null,
    sourceLanguage: "en",
    targetLanguage: "vi",
    speakerId: null,
    transcriptionStatus: "final",
    translationStatus: "pending",
    voiceStatus: "off",
    words: [],
    error: null,
    latency: { recognitionMs: null, translationMs: null, voiceMs: null, subtitleDelayMs: null, voiceDelayMs: null },
    createdAt: 0,
    updatedAt: 0,
    ...change,
  };
}

const local = (model: string) => ({ connectionId: "local", name: "This computer", model, isLocal: true });

/** A status that fits the state. The session has the id `s1`. */
export function exampleStatus(state: EngineState, change: Partial<EngineStatus> = {}): EngineStatus {
  const running = state === "listening" || state === "stopping";
  return {
    state,
    sessionId: state === "idle" ? null : "s1",
    startedAt: running ? Date.now() : null,
    capture: running
      ? { source: { type: "system" }, label: "All applications", excludesOwnVoice: true, warning: null }
      : null,
    detail: null,
    error: null,
    offline: false,
    features: { originalSubtitles: true, translatedSubtitles: true, voice: false },
    detectedLanguage: null,
    recognition: running ? local("Cohere Transcribe 2 Nano") : null,
    translation: running ? local("Hy-MT3 1.8B") : null,
    speech: null,
    ...change,
  };
}

export function readySetup(): SetupStatus {
  const ready = { ready: true, problem: null, missingModels: [], optionalModels: [] };
  return {
    recognition: { ...ready, service: "recognition", provider: local("Cohere Transcribe 2 Nano") },
    translation: { ...ready, service: "translation", provider: local("Hy-MT3 1.8B") },
    speech: { ...ready, service: "speech", provider: local("Supertonic 3") },
  };
}

type Commands = Parameters<typeof mockBackend>[0];

/**
 * Mocks the backend, starts the stores and waits until they are ready. The first-run setup counts as done.
 * `update_settings` answers like the backend: it returns all settings with the change applied.
 */
export async function startApp({ state = {}, commands = {} }: { state?: Partial<Bootstrap>; commands?: Commands } = {}) {
  const first = emptyBootstrap(state);
  if (!state.settings) first.settings.general.setupDone = true;
  let settings = first.settings;
  const backend = mockBackend({
    bootstrap: () => first,
    setup_status: readySetup,
    update_settings: ({ patch }) => (settings = Object.assign({ ...settings }, patch)),
    ...commands,
  });
  await start();
  return backend;
}
