/** Sample data for the tests of the voices. Never imported by the application. */
import type { Capabilities, Connection, LocalModel, ProviderDescriptor, ProviderKind, SpeakerProfile, Voice } from "@/types";

export const testVoice = (connectionId: string, voiceId: string, change: Partial<Voice> = {}): Voice => ({
  connectionId,
  voiceId,
  name: voiceId,
  providerName: connectionId,
  languages: [],
  accent: null,
  gender: "unknown",
  age: null,
  description: null,
  tags: [],
  styles: [],
  installed: true,
  modelId: null,
  license: null,
  favorite: false,
  ...change,
});

export const testConnection = (id: string, kind: ProviderKind, change: Partial<Connection> = {}): Connection => ({
  id,
  kind,
  name: id,
  endpoint: null,
  region: null,
  timeoutMs: 20_000,
  maxRetries: 2,
  models: { recognition: null, translation: null, speech: null },
  hasKey: true,
  builtin: false,
  status: "ready",
  statusMessage: null,
  checkedAt: null,
  ...change,
});

export const testModel = (id: string, change: Partial<LocalModel> = {}): LocalModel => ({
  id,
  kind: "voice",
  name: id,
  description: "",
  languages: [],
  detectsLanguage: false,
  downloadBytes: 64_000_000,
  license: "MIT",
  licenseUrl: null,
  sourceUrl: "",
  speed: 3,
  quality: 3,
  recommended: false,
  installed: false,
  ...change,
});

/** A provider that speaks, with the given capabilities. The user can choose one of the models. */
export function testProvider(
  kind: ProviderKind,
  change: Partial<Capabilities> = {},
  models: readonly string[] = [],
): ProviderDescriptor {
  const capabilities: Capabilities = {
    streaming: false,
    languageDetection: false,
    wordTimestamps: false,
    context: false,
    glossary: false,
    styles: false,
    speed: false,
    stability: false,
    similarity: false,
    speakingStyle: false,
    voiceCloning: false,
    ...change,
  };
  return {
    kind,
    name: kind,
    summary: "",
    services: [
      {
        service: "speech",
        capabilities,
        models: models.map((id) => ({ id, name: id, description: "" })),
        defaultModel: models[0] ?? null,
        languages: [],
      },
    ],
    needsKey: false,
    needsRegion: false,
    customEndpoint: false,
    defaultEndpoint: null,
    keyUrl: null,
    isLocal: false,
    privacyNote: "",
  };
}

export const testSpeaker = (number: number, change: Partial<SpeakerProfile> = {}): SpeakerProfile => ({
  id: `speaker-${number}`,
  sessionId: "s1",
  number,
  name: null,
  voiceType: "unknown",
  voice: null,
  voiceLocked: false,
  speechMs: 0,
  ...change,
});

/** jsdom has no layout. A virtual list then believes that it has no height and draws nothing. */
export function giveElementsASize() {
  for (const [name, value] of [["offsetHeight", 200], ["clientHeight", 400], ["clientWidth", 600]] as const) {
    Object.defineProperty(HTMLElement.prototype, name, { configurable: true, value });
  }
}
