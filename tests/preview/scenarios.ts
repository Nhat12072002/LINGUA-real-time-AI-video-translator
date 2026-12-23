/** Named states of the application. Add one here, and it appears in the preview and in `scripts/screenshots.mjs`. */
import { exampleStatus } from "@/test/app";
import { appError, emptyBootstrap } from "@/test/backend";
import type { AppEvent, Bootstrap, EngineStatus, GlossaryEntry, SetupStatus, Voice } from "@/types";
import * as data from "./data";

export interface Scenario {
  description: string;
  /** What `bootstrap` answers. */
  state?: (first: Bootstrap) => Partial<Bootstrap>;
  setup?: SetupStatus;
  voices?: Voice[];
  glossary?: GlossaryEntry[];
  /** Sent once after the start. */
  events?: AppEvent[];
  /** Commands that fail, with their error. */
  failing?: Record<string, ReturnType<typeof appError>>;
  /** Commands that never answer. */
  silent?: string[];
}

const listening = (change: Partial<EngineStatus> = {}) =>
  exampleStatus("listening", {
    sessionId: data.LIVE_SESSION,
    startedAt: data.NOW - 83_000,
    detectedLanguage: "en",
    recognition: data.SERVICES.recognition,
    translation: data.SERVICES.translation,
    ...change,
  });

const activity: AppEvent = {
  type: "activity",
  activity: { hearingSpeech: true, transcribing: 1, translating: 1, generatingVoice: 0, playingVoice: false },
};
const download = (modelId: string, state: "queued" | "downloading" | "failed", part: number, total: number): AppEvent => ({
  type: "download",
  progress: {
    modelId,
    state,
    downloadedBytes: Math.round(total * part),
    totalBytes: total,
    bytesPerSecond: state === "downloading" ? 11_400_000 : 0,
    error: state === "failed" ? appError("offline", "The download was interrupted.", "Check the internet connection.") : null,
  },
});

const light = (first: Bootstrap) => ({
  settings: { ...first.settings, general: { ...first.settings.general, theme: "light" as const } },
});
const running = { status: listening(), segments: data.liveLines, speakers: data.speakers };

export const SCENARIOS = {
  idle: { description: "Everything is ready, nothing runs." },
  running: {
    description: "A session with lines in every state.",
    state: () => running,
    events: [activity, { type: "metrics", metrics: data.metrics }],
  },
  light: {
    description: "The running session in the light theme.",
    state: (first) => ({ ...light(first), ...running }),
    events: [activity, { type: "metrics", metrics: data.metrics }],
  },
  "voice-cloud": {
    description: "Dubbing with cloud services.",
    state: (first) => {
      const features = { originalSubtitles: true, translatedSubtitles: true, voice: true };
      const status = listening({
        features,
        translation: data.SERVICES.cloudTranslation,
        speech: data.SERVICES.cloudSpeech,
        capture: {
          source: { type: "application", processId: 4120, executable: "msedge.exe", name: "Microsoft Edge" },
          label: "Microsoft Edge",
          excludesOwnVoice: true,
          warning: null,
        },
      });
      return { ...running, status, settings: { ...first.settings, features } };
    },
    events: [
      { type: "activity", activity: { hearingSpeech: false, transcribing: 0, translating: 1, generatingVoice: 1, playingVoice: true } },
      { type: "metrics", metrics: { ...data.metrics, network: "online" } },
    ],
  },
  starting: {
    description: "The models are being loaded.",
    state: () => ({ status: exampleStatus("starting", { sessionId: data.LIVE_SESSION, detail: "Loading the speech model" }) }),
  },
  "provider-missing": {
    description: "No model is installed and a key is missing.",
    setup: data.setupWithoutModels,
    state: ({ settings }) => ({
      settings: { ...settings, translation: { ...settings.translation, service: { connectionId: "openai", model: null } } },
      connections: data.connections.map((connection) =>
        connection.id === "openai" ? { ...connection, hasKey: false, status: "needs_setup", statusMessage: null } : connection,
      ),
    }),
    failing: {
      start_session: appError("model_not_installed", "The speech model is not installed.", "Download it in the setup."),
    },
  },
  offline: {
    description: "The internet is gone during a session with a cloud service.",
    state: () => ({ ...running, status: listening({ translation: data.SERVICES.cloudTranslation, offline: true }) }),
    events: [
      { type: "metrics", metrics: { ...data.metrics, network: "offline" } },
      {
        type: "notice",
        notice: {
          level: "warning",
          title: "No internet connection",
          message: "OpenAI is paused. LINGUA keeps listening and translates again when the connection is back.",
          code: "offline",
        },
      },
    ],
  },
  downloads: {
    description: "Models are downloading, one failed.",
    setup: data.setupWithoutModels,
    events: [
      download("supertonic-3", "downloading", 0.42, 146_000_000),
      download("parakeet-tdt-0.6b-v3", "queued", 0, 670_000_000),
      download("whisper-small", "failed", 0.7, 376_000_000),
    ],
  },
  "voices-many": {
    description: "Hundreds of voices of cloud accounts, and a server without a list.",
    voices: data.manyVoices,
    state: (first) => ({
      connections: [...data.connections, data.speechServer],
      settings: {
        ...first.settings,
        dubbing: { ...first.settings.dubbing, voices: { vi: { connectionId: "elevenlabs", voiceId: "xK9d" } } },
      },
    }),
  },
  "voices-first": {
    description: "No account and no download yet: only the voices of Windows can speak.",
    setup: data.setupWithoutModels,
    voices: data.voices.flatMap((voice) =>
      voice.connectionId === "windows" ? [{ ...voice, favorite: false }] : voice.modelId ? [{ ...voice, installed: false, favorite: false }] : [],
    ),
    state: () => ({ connections: data.connections.filter(({ builtin }) => builtin) }),
  },
  "voices-no-key": {
    description: "The provider that speaks has no key yet. One voice was chosen for another language.",
    setup: {
      ...data.setup,
      speech: { ...data.setup.speech, ready: false, provider: data.SERVICES.cloudSpeech, problem: appError("missing_api_key", "ElevenLabs has no API key.") },
    },
    voices: data.voices.filter(({ connectionId }) => connectionId !== "elevenlabs"),
    state: ({ settings }) => ({
      connections: data.connections.map((connection) =>
        connection.id === "elevenlabs" ? { ...connection, hasKey: false, status: "needs_setup", statusMessage: null } : connection,
      ),
      settings: {
        ...settings,
        dubbing: {
          ...settings.dubbing,
          service: { connectionId: "elevenlabs", model: null },
          voices: { en: { connectionId: "windows", voiceId: "en-US-Zira" } },
        },
      },
    }),
  },
  "voices-none": { description: "No provider has a voice yet.", voices: [] },
  "voices-failed": {
    description: "The list of voices cannot be loaded.",
    failing: { list_voices: appError("offline", "The voices could not be loaded.", "Check the internet connection.") },
  },
  "voices-loading": { description: "The list of voices takes long.", silent: ["list_voices"] },
  "glossary-many": { description: "Thousands of glossary entries.", glossary: data.largeGlossary },
  "glossary-empty": { description: "No glossary entry yet.", glossary: [] },
  "glossary-unused": {
    description: "The translator cannot use a glossary.",
    state: ({ providers }) => ({
      providers: providers.map((provider) =>
        provider.kind !== "local" ? provider : { ...provider, services: provider.services.map((service) => ({ ...service, capabilities: { ...service.capabilities, glossary: false } })) },
      ),
    }),
  },
  "glossary-failed": {
    description: "The glossary cannot be read, and nothing can be saved.",
    failing: { list_glossary: appError("database", "The glossary could not be read.", "Close other copies of LINGUA and try again.") },
  },
  "glossary-loading": { description: "The glossary takes long.", silent: ["list_glossary"] },
  failed: {
    description: "The audio device disappeared during the session.",
    state: () => ({
      ...running,
      status: exampleStatus("failed", {
        sessionId: data.LIVE_SESSION,
        error: appError("audio_device_lost", "The playback device disappeared.", "Connect it again or choose another one."),
      }),
    }),
  },
  "first-start": {
    description: "The first start, before the setup.",
    setup: data.setupWithoutModels,
    state: (first) => ({
      settings: { ...first.settings, general: { ...first.settings.general, setupDone: false } },
    }),
  },
  loading: { description: "The backend has not answered yet.", silent: ["bootstrap"] },
  "start-failed": {
    description: "The backend could not start.",
    failing: {
      bootstrap: appError(
        "database",
        "The database could not be opened because another program uses it.",
        "Close other copies of LINGUA and try again.",
      ),
    },
  },
} satisfies Record<string, Scenario>;

export const isScenario = (name: string | null): name is keyof typeof SCENARIOS => name !== null && name in SCENARIOS;

/** Settings of somebody who has used LINGUA for a while. */
export function usedBootstrap(): Bootstrap {
  const first = emptyBootstrap({ providers: data.providers, connections: data.connections });
  Object.assign(first.settings.general, {
    setupDone: true,
    recentLanguages: ["ja", "de", "vi"],
    favoriteLanguages: ["vi", "en"],
  });
  return first;
}
