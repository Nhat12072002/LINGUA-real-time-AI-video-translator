/** Named states of the application. Add one here, and it appears in the preview and in `scripts/screenshots.mjs`. */
import { exampleStatus } from "@/test/app";
import { appError, emptyBootstrap } from "@/test/backend";
import type { AppEvent, Bootstrap, EngineStatus, GlossaryEntry, Session, SetupStatus, Voice } from "@/types";
import * as data from "./data";

export interface Scenario {
  description: string;
  /** What `bootstrap` answers. */
  state?: (first: Bootstrap) => Partial<Bootstrap>;
  setup?: SetupStatus;
  voices?: Voice[];
  glossary?: GlossaryEntry[];
  /** The only models on this computer. What is ready then follows from them, so that a download changes it. */
  installed?: string[];
  /** Nothing was ever translated or starred. */
  unused?: boolean;
  sessions?: Session[];
  /** Sent once after the start. */
  events?: AppEvent[];
  /** Commands that fail, with their error. */
  failing?: Record<string, ReturnType<typeof appError>>;
  /** Commands that never answer. */
  silent?: string[];
  /** Nothing plays while LINGUA listens. */
  quiet?: boolean;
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
    error: state === "failed" ? appError("offline", "The download was interrupted.", "Try again, and it goes on where it has stopped.") : null,
  },
});

const light = (first: Bootstrap) => ({
  settings: { ...first.settings, general: { ...first.settings.general, theme: "light" as const } },
});
/** Accounts without a problem, for pictures. */
const healthy = data.connections.map((entry) => ({ ...entry, status: "ready" as const, statusMessage: null }));
const running = { status: listening(), segments: data.liveLines, speakers: data.speakers };

export const SCENARIOS = {
  idle: { description: "Everything is ready, nothing runs." },
  ready: { description: "Everything is ready, and every account works. For pictures.", state: () => ({ connections: healthy }) },
  running: {
    description: "A session with lines in every state.",
    state: () => running,
    events: [activity, { type: "metrics", metrics: data.metrics }],
  },
  smooth: {
    description: "A session in which everything works. For pictures.",
    state: () => ({ ...running, connections: healthy, segments: data.smoothLines }),
    events: [
      { type: "activity", activity: { hearingSpeech: true, transcribing: 0, translating: 0, generatingVoice: 0, playingVoice: false } },
      { type: "metrics", metrics: data.metrics },
    ],
  },
  light: {
    description: "The running session in the light theme.",
    state: (first) => ({ ...light(first), ...running }),
    events: [activity, { type: "metrics", metrics: data.metrics }],
  },
  "subtitles-hidden": {
    description: "The subtitle window was hidden during a session. The page of the window shows the moment after that.",
    state: ({ settings }) => ({ ...running, settings: { ...settings, overlay: { ...settings.overlay, visible: false } } }),
    events: [activity, { type: "metrics", metrics: data.metrics }],
    // The window stays, so that there is time to look at its message.
    silent: ["hide_overlay"],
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
      const { translation, dubbing } = first.settings;
      const settings = {
        ...first.settings,
        features,
        translation: { ...translation, service: { connectionId: "openai", model: null } },
        dubbing: { ...dubbing, service: { connectionId: "elevenlabs", model: null } },
      };
      return { ...running, status, settings };
    },
    events: [
      { type: "activity", activity: { hearingSpeech: false, transcribing: 0, translating: 1, generatingVoice: 1, playingVoice: true } },
      { type: "metrics", metrics: { ...data.metrics, network: "online" } },
    ],
  },
  quiet: { description: "A session that has not heard anything yet.", state: () => ({ status: listening({ detectedLanguage: null }) }), quiet: true },
  "same-language": {
    description: "Everybody speaks the language of the user, so nothing is translated.",
    state: () => ({
      ...running,
      status: listening({ detectedLanguage: "vi" }),
      segments: data.smoothLines.map((line) => ({
        ...line,
        sourceLanguage: "vi",
        originalText: line.translatedText ?? "",
        translatedText: null,
        translationStatus: "skipped" as const,
      })),
    }),
  },
  long: {
    description: "Hours of dialogue, and long names and lines.",
    state: (first) => ({
      ...running,
      segments: data.longDialogue,
      settings: {
        ...first.settings,
        recognition: { ...first.settings.recognition, sourceLanguage: "zh-Hans" },
        translation: { ...first.settings.translation, targetLanguage: "de" },
      },
      status: listening({
        startedAt: data.NOW - (data.longDialogue.at(-1)?.endMs ?? 0),
        capture: {
          source: { type: "application", processId: 4120, executable: "player.exe", name: data.LONG_NAME },
          label: data.LONG_NAME,
          excludesOwnVoice: true,
          warning:
            "This Windows version cannot exclude LINGUA's own voice from the capture. Send the translated voice to another device to avoid an echo.",
        },
        recognition: { connectionId: "server", name: data.LONG_NAME, model: null, isLocal: false },
      }),
    }),
    events: [activity, { type: "metrics", metrics: { ...data.metrics, droppedLines: 12, waitingTranslation: 37 } }],
  },
  starting: {
    description: "The models are being loaded.",
    state: () => ({ status: exampleStatus("starting", { sessionId: data.LIVE_SESSION, detail: "Getting everything ready" }) }),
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
      start_session: appError(
        "model_not_installed",
        "Speech recognition on this computer needs a model that is not installed yet.",
        "Download Cohere Transcribe 2 Nano in Settings, under Advanced.",
      ),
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
          title: "The translation is not available",
          message: "OpenAI cannot be reached. Check the internet connection, or the address of your server.",
          code: "offline",
        },
      },
    ],
  },
  downloads: {
    description: "Models are downloading, some failed.",
    setup: data.setupWithoutModels,
    events: [
      download("supertonic-3", "downloading", 0.42, 146_000_000),
      download("parakeet-tdt-0.6b-v3", "queued", 0, 670_000_000),
      download("whisper-small", "failed", 0.7, 376_000_000),
      download("quick-fr", "failed", 0.2, 52_000_000),
      download("quick-ja", "failed", 0, 85_000_000),
    ],
  },
  "download-failed": {
    description: "The download of the only missing model has failed.",
    installed: ["cohere-transcribe-2-nano", "campplus"],
    events: [download("hy-mt3-1.8b", "failed", 0.3, 1_264_000_000)],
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
      speech: { ...data.setup.speech, ready: false, provider: data.SERVICES.cloudSpeech, problem: appError("missing_api_key", "ElevenLabs needs an API key.", "Enter the key in the settings of LINGUA, under this provider.") },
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
    failing: { list_voices: appError("offline", "ElevenLabs cannot be reached.", "Check the internet connection, or the address of your server.") },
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
  "quick-only": {
    description: "English into Vietnamese in the balanced mode: only the pack of the quick translation is installed.",
    installed: ["cohere-transcribe-2-nano", "quick-vi", "supertonic-3", "campplus"],
    state: ({ settings }) => ({ settings: { ...settings, recognition: { ...settings.recognition, sourceLanguage: "en" } } }),
  },
  "glossary-failed": {
    description: "The glossary cannot be read, and nothing can be saved.",
    failing: { list_glossary: appError("database", "Another program is using the LINGUA database.", "Close the other program and try again.") },
  },
  "glossary-loading": { description: "The glossary takes long.", silent: ["list_glossary"] },
  "history-many": { description: "Thousands of stored sessions.", sessions: data.manySessions },
  "history-none": { description: "Nothing was translated yet.", sessions: [] },
  "history-off": {
    description: "The history is switched off, and the last session is only in memory.",
    state: ({ settings }) => ({
      settings: { ...settings, privacy: { ...settings.privacy, saveHistory: false } },
      segments: data.liveLines.slice(0, 10),
      speakers: data.speakers,
    }),
  },
  "history-failed": {
    description: "The history cannot be read.",
    failing: { list_sessions: appError("database", "The local database reported a problem.", "Restart LINGUA and try again. (unreadable value in column title)") },
  },
  failed: {
    description: "The audio device disappeared during the session.",
    state: () => ({
      ...running,
      // The backend never leaves a line unfinished.
      segments: data.liveLines.slice(0, 11),
      status: exampleStatus("failed", {
        sessionId: data.LIVE_SESSION,
        error: appError("audio_device_lost", "The audio device was disconnected or changed.", "Reconnect the device or choose another one."),
      }),
    }),
  },
  "first-start": {
    description: "The first start, before the setup. The downloads can be tried out.",
    installed: [],
    unused: true,
    state: () => ({ ...emptyBootstrap({ providers: data.providers }), connections: data.builtinConnections }),
  },
  "first-day": {
    description: "The setup is done, and nothing has been translated yet.",
    installed: ["cohere-transcribe-2-nano", "hy-mt3-1.8b", "campplus"],
    unused: true,
    state: (first) => ({
      connections: data.builtinConnections,
      settings: { ...first.settings, general: { ...first.settings.general, recentLanguages: [], favoriteLanguages: [] } },
    }),
  },
  "speed-offer": {
    description: "Everything is ready, but the models that work while somebody is still speaking are missing.",
    installed: ["cohere-transcribe-2-nano", "hy-mt3-1.8b", "supertonic-3", "campplus"],
  },
  loading: { description: "The backend has not answered yet.", silent: ["bootstrap"] },
  "start-failed": {
    description: "The backend could not start.",
    failing: {
      bootstrap: appError(
        "database",
        "Another program is using the LINGUA database.",
        "Close the other program and try again.",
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
