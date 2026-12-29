/** Sample data for the preview. The names and numbers are realistic, but nothing here is measured. */
import { exampleLine } from "@/test/app";
import { appError } from "@/test/backend";
import type {
  ActiveService,
  AudioApp,
  AudioDevice,
  Capabilities,
  Connection,
  EngineMetrics,
  GlossaryEntry,
  LocalModel,
  ModelOption,
  ProviderDescriptor,
  ProviderKind,
  ServiceDescriptor,
  Session,
  SetupStatus,
  SpeakerProfile,
  StageLatency,
  TranscriptSegment,
  UsageStatistics,
  Voice,
} from "@/types";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** The preview starts now, so that relative dates look the way they will. */
export const NOW = Date.now();
export const LIVE_SESSION = "live-session";

const local = (model: string): ActiveService => ({ connectionId: "local", name: "This computer", model, isLocal: true });
export const SERVICES = {
  recognition: local("Cohere Transcribe 2 Nano"),
  translation: local("Hy-MT3 1.8B"),
  speech: local("Supertonic 3"),
  cloudTranslation: { connectionId: "openai", name: "OpenAI", model: "gpt-4o-mini", isLocal: false },
  cloudSpeech: { connectionId: "elevenlabs", name: "ElevenLabs", model: "eleven_flash_v2_5", isLocal: false },
} satisfies Record<string, ActiveService>;

export const setup: SetupStatus = {
  recognition: { service: "recognition", ready: true, provider: SERVICES.recognition, problem: null, missingModels: [], optionalModels: [] },
  translation: { service: "translation", ready: true, provider: SERVICES.translation, problem: null, missingModels: [], optionalModels: [] },
  speech: { service: "speech", ready: true, provider: SERVICES.speech, problem: null, missingModels: [], optionalModels: [] },
};

export const setupWithoutModels: SetupStatus = {
  recognition: {
    ...setup.recognition,
    ready: false,
    problem: appError("model_not_installed", "The speech model is not installed.", "Download it in the setup."),
    missingModels: ["cohere-transcribe-2-nano"],
  },
  translation: {
    ...setup.translation,
    ready: false,
    provider: SERVICES.cloudTranslation,
    problem: appError("missing_api_key", "OpenAI needs an API key.", "Enter the key in Settings, under the provider."),
  },
  speech: {
    ...setup.speech,
    ready: false,
    problem: appError("model_not_installed", "The voices of Supertonic 3 are not installed.", "Download the model in Settings, under Advanced."),
    missingModels: ["supertonic-3"],
  },
};

const CAPABILITIES: Capabilities = {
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
};

const service = (
  kind: ServiceDescriptor["service"],
  capabilities: Partial<Capabilities>,
  models: string[] = [],
  languages: string[] = [],
): ServiceDescriptor => ({
  service: kind,
  capabilities: { ...CAPABILITIES, ...capabilities },
  models: models.map((id) => ({ id, name: id, description: "" })),
  defaultModel: models[0] ?? null,
  languages,
});

function provider(
  kind: ProviderKind,
  name: string,
  summary: string,
  services: ServiceDescriptor[],
  change: Partial<ProviderDescriptor> = {},
): ProviderDescriptor {
  return {
    kind,
    name,
    summary,
    services,
    needsKey: true,
    needsRegion: false,
    customEndpoint: false,
    defaultEndpoint: null,
    keyUrl: "https://example.com/keys",
    isLocal: false,
    privacyNote: `The text or sound of each line is sent to ${name}.`,
    ...change,
  };
}

const onThisComputer = { needsKey: false, keyUrl: null, isLocal: true, privacyNote: "Everything happens on this computer. Neither sound nor text leaves it." };
const CORE = "vi en zh-Hans zh-Hant ja ko th fr de es pt it ru ar hi id ms".split(" ");
const EVERY = [...CORE, ..."nl pl tr uk cs sv da fi no el hu ro bg sk hr sr lt lv et sl he fa ur bn ta te tl km lo my yue".split(" ")];

/** The texts are the ones of the real providers, because their length matters. */
export const providers: ProviderDescriptor[] = [
  provider(
    "local",
    "This computer",
    "Models that run on your processor. They need a download, but no account and no internet connection.",
    [
      service("recognition", { languageDetection: true, wordTimestamps: true }),
      service("translation", { context: true, glossary: true }),
      service("speech", { streaming: true, speed: true }),
    ],
    onThisComputer,
  ),
  provider("windows", "Windows", "The voices installed in Windows. They work at once, but sound less natural than others.", [service("speech", { speed: true })], {
    ...onThisComputer,
    privacyNote: "Windows creates the voice on this computer. Nothing is sent anywhere.",
  }),
  provider(
    "open_ai",
    "OpenAI",
    "Recognition, translation and expressive AI voices with one paid account.",
    [
      service("recognition", { languageDetection: true }, ["gpt-transcribe"]),
      service("translation", { context: true, glossary: true, styles: true }, ["gpt-6-luna", "gpt-6.1-terra", "gpt-6.2-sol"], EVERY),
      service("speech", { streaming: true, speakingStyle: true }, ["gpt-audio-1.5"], EVERY.filter((code) => !["bn", "te", "km", "lo", "my", "yue"].includes(code))),
    ],
    {
      customEndpoint: true,
      defaultEndpoint: "https://api.openai.com/v1",
      privacyNote: "The audio of each spoken line, and the lines to translate or to speak, are sent to OpenAI.",
    },
  ),
  provider(
    "deep_l",
    "DeepL",
    "Natural translations that take the previous lines into account. There is a free plan with a monthly limit. Most styles have no effect in a few languages, for example Hindi and Malay.",
    [service("translation", { context: true, glossary: true, styles: true }, ["automatic", "fast", "quality"], EVERY)],
    {
      customEndpoint: true,
      defaultEndpoint: "https://api.deepl.com",
      privacyNote: "The original text of each line and of a few lines before it is sent to DeepL, but no sound.",
    },
  ),
  provider(
    "google_cloud",
    "Google Cloud",
    "Fast translations and a large choice of voices with one key. The translation looks at each line on its own. Your Google Cloud project needs the Cloud Translation API, the Cloud Text-to-Speech API, or both.",
    [service("translation", { glossary: true }, ["nmt"], EVERY), service("speech", { speed: true, speakingStyle: true }, [], EVERY.filter((code) => !["fa", "km", "lo", "my"].includes(code)))],
    {
      privacyNote:
        "The original text of each line is sent to Google when it translates, and the translated text when it speaks, but no sound.",
    },
  ),
  provider(
    "eleven_labs",
    "ElevenLabs",
    "Very natural voices, including your own cloned voices, and accurate speech recognition. Needs an account; both services use up its credits.",
    [
      service("speech", { streaming: true, stability: true, similarity: true, speakingStyle: true, voiceCloning: true, speed: true }, ["eleven_v4", "eleven_flash_v2_5"]),
      service("recognition", { languageDetection: true, wordTimestamps: true }, ["scribe_v3", "scribe_v2"], EVERY),
    ],
    {
      customEndpoint: true,
      defaultEndpoint: "https://api.elevenlabs.io",
      privacyNote: "The text of each line that is spoken, and the audio of each line that is recognised, is sent to ElevenLabs.",
    },
  ),
  provider(
    "azure_speech",
    "Azure Speech",
    "Several hundred clear voices of Microsoft in nearly every language, with speaking styles for some of them. Needs an Azure account with a Speech resource.",
    [service("speech", { streaming: true, speakingStyle: true, speed: true }, [], EVERY)],
    {
      needsRegion: true,
      customEndpoint: true,
      privacyNote: "The text of each line that is spoken is sent to Microsoft Azure, to the region of your resource.",
    },
  ),
  provider(
    "open_ai_compatible",
    "OpenAI-compatible server",
    "Your own server or another service with the OpenAI interface, for example Groq, Ollama, LM Studio, speaches, Kokoro-FastAPI or LocalAI.",
    [
      service("recognition", { languageDetection: true, wordTimestamps: true }),
      service("translation", { context: true, glossary: true, styles: true }, [], EVERY),
      service("speech", { streaming: true, speed: true }),
    ],
    {
      needsKey: false,
      keyUrl: null,
      customEndpoint: true,
      privacyNote: "Audio and text are sent to the server whose address you enter, which can be this computer.",
    },
  ),
];

function connection(id: string, kind: ProviderKind, name: string, change: Partial<Connection> = {}): Connection {
  return {
    id,
    kind,
    name,
    endpoint: null,
    region: null,
    timeoutMs: 20_000,
    maxRetries: 2,
    models: { recognition: null, translation: null, speech: null },
    hasKey: true,
    builtin: false,
    status: "ready",
    statusMessage: null,
    checkedAt: NOW - 3 * HOUR,
    ...change,
  };
}

export const connections: Connection[] = [
  connection("local", "local", "This computer", { hasKey: false, builtin: true }),
  connection("windows", "windows", "Windows", { hasKey: false, builtin: true }),
  connection("openai", "open_ai", "OpenAI", { statusMessage: "Connected. 3 models available." }),
  connection("elevenlabs", "eleven_labs", "ElevenLabs", {
    status: "failed",
    statusMessage: "ElevenLabs rejected the API key.",
  }),
];

/** The ones that exist without an account. */
export const builtinConnections = connections.filter((entry) => entry.builtin);

/** What a server at home lists. */
export const serverModels: ModelOption[] = ["gemma3:12b", "qwen3:8b", "hf.co/Systran/faster-distil-whisper-large-v3.5-ct2-int8_float16"].map(
  (id) => ({ id, name: id, description: "" }),
);

export const speakers: SpeakerProfile[] = [
  { number: 1, name: "Mara", voiceType: "female" as const, voiceId: "F1", speechMs: 94_000 },
  { number: 2, name: null, voiceType: "male" as const, voiceId: "M2", speechMs: 71_000 },
  { number: 3, name: null, voiceType: "unknown" as const, voiceId: null, speechMs: 12_000 },
].map(({ voiceId, ...speaker }) => ({
  ...speaker,
  id: `speaker-${speaker.number}`,
  sessionId: LIVE_SESSION,
  voice: voiceId === null ? null : { connectionId: "local", voiceId },
  voiceLocked: speaker.number === 1,
}));

/** Original, translation, speaker. */
export const DIALOGUE: [string, string, number][] = [
  ["You came back. I didn't think you would.", "Anh quay lại rồi. Em cứ nghĩ là anh sẽ không về nữa.", 1],
  ["I said I would.", "Anh đã hứa mà.", 2],
  ["People say a lot of things out here.", "Ở nơi này người ta hứa nhiều thứ lắm.", 1],
  ["Is the lighthouse still running?", "Ngọn hải đăng vẫn còn hoạt động chứ?", 2],
  ["Barely. The generator died twice last week, and the storm took half of the roof with it.", "Chỉ cầm chừng thôi. Tuần trước máy phát hỏng hai lần, còn cơn bão thì cuốn mất nửa mái nhà.", 1],
  ["Then we fix it tonight, before the ships come in.", "Vậy thì tối nay mình sửa, trước khi tàu vào bờ.", 2],
  ["What are you doing here, really?", "Thật ra anh đang làm gì ở đây?", 1],
  ["Looking for my brother. He sent me a letter from this address, three years after he disappeared.", "Anh đi tìm em trai. Nó gửi cho anh một lá thư từ địa chỉ này, ba năm sau khi mất tích.", 2],
  ["Attention, all vessels. Visibility is below two hundred metres.", "Tất cả các tàu chú ý. Tầm nhìn xa dưới hai trăm mét.", 3],
  ["That's the harbour radio. We have maybe an hour.", "Đài của cảng đấy. Chúng ta còn khoảng một tiếng.", 1],
  ["Show me the letter first.", "Cho em xem lá thư trước đã.", 1],
  ["Here. Look at the stamp.", "Đây. Em nhìn con tem đi.", 2],
];

const LATENCY = { recognitionMs: 310, translationMs: 940, voiceMs: null, subtitleDelayMs: 1420, voiceDelayMs: null };

export function dialogueLine(index: number, change: Partial<TranscriptSegment> = {}): TranscriptSegment {
  const [originalText, translatedText, speaker] = DIALOGUE[index % DIALOGUE.length] ?? ["", "", 1];
  const startMs = 4000 + index * 6200;
  return exampleLine({
    id: `line-${index + 1}`,
    sessionId: LIVE_SESSION,
    sequence: index + 1,
    startMs,
    endMs: startMs + 1200 + originalText.length * 55,
    originalText,
    translatedText,
    speakerId: `speaker-${speaker}`,
    translationStatus: "done",
    latency: LATENCY,
    createdAt: NOW - 10 * MINUTE + startMs,
    updatedAt: NOW - 10 * MINUTE + startMs,
    ...change,
  });
}

/** Lines in every state that can occur, the newest one still being spoken. */
export const liveLines: TranscriptSegment[] = [
  ...Array.from({ length: 10 }, (_, index) => dialogueLine(index)),
  dialogueLine(10, {
    translatedText: null,
    translationStatus: "failed",
    error: "The translation service did not answer in time.",
  }),
  dialogueLine(11, { translatedText: null, translationStatus: "translating" }),
  dialogueLine(12, {
    originalText: "There is no such stamp. Nobody has printed",
    translatedText: null,
    transcriptionStatus: "partial",
    translationStatus: "pending",
    speakerId: null,
  }),
];

/** The same dialogue without a problem. The last line is still being spoken and already translated. */
export const smoothLines: TranscriptSegment[] = Array.from({ length: 11 }, (_, index) =>
  dialogueLine(index, index === 10 ? { transcriptionStatus: "partial", translationStatus: "draft" } : {}),
);

export const LONG_NAME = "Mediathek der öffentlich-rechtlichen Rundfunkanstalten";

/** As much as a long evening, with German sentences that need several rows. */
export const longDialogue: TranscriptSegment[] = Array.from({ length: 3000 }, (_, index) =>
  dialogueLine(index, {
    targetLanguage: "de",
    translatedText:
      index % 3 === 0
        ? "Die Sicherheitsbestimmungen der Schifffahrtsverwaltung verlangen, dass der Leuchtturm auch während der Instandsetzungsarbeiten ununterbrochen betrieben wird, selbst wenn das Notstromaggregat ausfällt."
        : "Dann reparieren wir ihn heute Nacht, bevor die Schiffe einlaufen.",
  }),
);

/** Every state a stored line can have, and scripts that are hard to draw. They are the lines of `session-2`. */
export const stateLines: TranscriptSegment[] = (
  [
    {},
    { translatedText: "Tôi nói là tôi sẽ quay lại mà.", translationStatus: "edited", voiceStatus: "played" },
    { translatedText: null, translationStatus: "failed", error: "The translation service did not answer in time." },
    { sourceLanguage: "vi", originalText: "Ngọn hải đăng vẫn sáng.", translatedText: null, translationStatus: "skipped" },
    { originalText: "", translatedText: null, transcriptionStatus: "failed", translationStatus: "skipped", sourceLanguage: null, speakerId: null, error: "The speech model did not answer." },
    { voiceStatus: "skipped" },
    { voiceStatus: "failed", error: "The voice service rejected the request." },
    { voiceStatus: "generating" },
    { voiceStatus: "ready" },
    { voiceStatus: "playing" },
    { translationStatus: "translating", transcriptionStatus: "edited" },
    { translatedText: null, translationStatus: "pending" },
    { translationStatus: "failed", error: "LINGUA was stopped before this line was translated." },
    { sourceLanguage: "ja", originalText: "この灯台はもう百年以上、この海を照らし続けています。", translatedText: "Ngọn hải đăng này đã soi sáng vùng biển hơn một trăm năm nay." },
    { targetLanguage: "ar", originalText: "Where is the harbour?", translatedText: "أين الميناء؟ لقد أغلقوا الطريق قبل ساعة، ولم يخبرنا أحد." },
    { sourceLanguage: "th", originalText: "ที่นี่ไม่มีใครรู้ว่าเกิดอะไรขึ้นกับเรือลำนั้น", translatedText: "Ở đây không ai biết chuyện gì đã xảy ra với con tàu đó." },
    {
      targetLanguage: "de",
      originalText: "The captain of the steamship company has written a letter to the authority that supervises the harbour.",
      translatedText:
        "Der Donaudampfschifffahrtsgesellschaftskapitän hat der Hafenaufsichtsbehörde einen Brief geschrieben, in dem er sich ausführlich über die unzureichende Beleuchtung der Einfahrt, die fehlenden Rettungswesten und die Unfreundlichkeit des Personals beschwert.",
    },
  ] satisfies Partial<TranscriptSegment>[]
).map((change, index) => dialogueLine(index, { id: `state-${index}`, sessionId: "session-2", ...change }));

const stage = (lastMs: number, samples = 48): StageLatency => ({
  lastMs,
  averageMs: Math.round(lastMs * 1.08),
  p95Ms: Math.round(lastMs * 1.7),
  samples,
});

export const metrics: EngineMetrics = {
  recognition: stage(310),
  translation: stage(940),
  voice: { lastMs: null, averageMs: null, p95Ms: null, samples: 0 },
  liveText: stage(380),
  subtitleDelay: stage(1420),
  voiceDelay: { lastMs: null, averageMs: null, p95Ms: null, samples: 0 },
  audioBufferMs: 240,
  waitingRecognition: 0,
  waitingTranslation: 1,
  waitingVoice: 0,
  droppedLines: 0,
  droppedVoices: 0,
  cpuPercent: 23,
  memoryMb: 1840,
  network: "not_needed",
};

const TITLES: [string, string | null, string, string, number][] = [
  ["The Lighthouse Keeper, part 2", "en", "vi", "Microsoft Edge", 2 * HOUR],
  ["Weekly planning call", "de", "en", "Microsoft Teams", 26 * HOUR],
  ["東京散歩 – Shimokitazawa", "ja", "vi", "All applications", 2 * DAY],
  ["Donaudampfschifffahrtsgesellschaft: eine Dokumentation über die Geschichte der Schifffahrt", "de", "vi", "VLC media player", 5 * DAY],
  ["All applications", null, "vi", "All applications", 20 * DAY],
];

export const sessions: Session[] = TITLES.map(([title, sourceLanguage, targetLanguage, captureLabel, age], index) => {
  const durationMs = (index + 1) * 11 * MINUTE + 17_000;
  return {
    id: `session-${index + 1}`,
    title,
    sourceLanguage,
    targetLanguage,
    captureLabel,
    features: { originalSubtitles: true, translatedSubtitles: true, voice: index % 2 === 1 },
    recognitionName: SERVICES.recognition.name,
    translationName: index === 1 ? "OpenAI" : SERVICES.translation.name,
    speechName: index % 2 === 1 ? SERVICES.speech.name : null,
    startedAt: NOW - age,
    endedAt: NOW - age + durationMs,
    durationMs,
    // The last one is long enough to show whether a list stays fast.
    segmentCount: index === 1 ? stateLines.length : index === 4 ? 4000 : 140 + index * 37,
    wordCount: 1210 + index * 402,
  };
});

/** Several years of films and calls. */
export const manySessions: Session[] = Array.from({ length: 3000 }, (_, index) => {
  const session = sessions[index % sessions.length]!;
  const startedAt = NOW - index * 9 * HOUR - 40 * MINUTE;
  return {
    ...session,
    id: `many-${index + 1}`,
    title: `${session.title} (${index + 1})`,
    startedAt,
    endedAt: startedAt + session.durationMs,
  };
});

export const statistics: UsageStatistics = {
  sessions: 23,
  listeningMs: 14 * HOUR + 22 * MINUTE,
  lines: 5312,
  words: 41_870,
  voicedLines: 1204,
  averageSubtitleDelayMs: 1510,
  daily: Array.from({ length: 14 }, (_, index) => {
    const minutes = [0, 42, 65, 12, 0, 0, 98, 71, 33, 54, 0, 120, 85, 47][index] ?? 0;
    const day = new Date(NOW - (13 - index) * DAY);
    const date = [day.getFullYear(), day.getMonth() + 1, day.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
    return { date, listeningMs: minutes * MINUTE, lines: minutes * 7 };
  }),
};

export const noStatistics: UsageStatistics = {
  sessions: 0,
  listeningMs: 0,
  lines: 0,
  words: 0,
  voicedLines: 0,
  averageSubtitleDelayMs: null,
  daily: statistics.daily.map(({ date }) => ({ date, listeningMs: 0, lines: 0 })),
};

export const devices: AudioDevice[] = [
  { id: "speakers", name: "Speakers (Realtek High Definition Audio)", kind: "playback", formFactor: "speakers", isDefault: true, sampleRate: 48_000, channels: 2 },
  { id: "headphones", name: "Headphones (WH-1000XM5 Stereo)", kind: "playback", formFactor: "headphones", isDefault: false, sampleRate: 44_100, channels: 2 },
  { id: "display", name: "DELL U2723QE (NVIDIA High Definition Audio)", kind: "playback", formFactor: "display", isDefault: false, sampleRate: 48_000, channels: 2 },
  { id: "microphone", name: "Microphone Array (Realtek High Definition Audio)", kind: "recording", formFactor: "microphone", isDefault: true, sampleRate: 48_000, channels: 2 },
];

const app = (processId: number, name: string, executable: string, change: Partial<AudioApp> = {}): AudioApp => ({
  processId,
  name,
  executable,
  icon: null,
  deviceName: "Speakers (Realtek High Definition Audio)",
  isActive: false,
  peak: 0,
  volume: 1,
  muted: false,
  ...change,
});

const appIcon = (color: string) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="${color}"/><path d="M5 9a3 3 0 0 1 6 0" fill="none" stroke="white" stroke-width="1.6"/></svg>`)}`;

export const audioApps: AudioApp[] = [
  app(4120, "Microsoft Edge", "msedge.exe", { isActive: true, peak: 0.42, icon: appIcon("#1b8fd6") }),
  app(2208, "Mozilla Firefox", "firefox.exe", { muted: true, icon: appIcon("#e66000") }),
  app(9032, "Spotify", "Spotify.exe", { volume: 0.6, icon: appIcon("#1db954") }),
  app(1188, "VLC media player", "vlc.exe"),
];

const model = (id: string, kind: LocalModel["kind"], name: string, description: string, megabytes: number, change: Partial<LocalModel> = {}): LocalModel => ({
  id,
  kind,
  name,
  description,
  languages: [],
  detectsLanguage: kind === "recognition" && id !== "parakeet-tdt-0.6b-v3",
  downloadBytes: megabytes * 1_000_000,
  license: "Apache-2.0",
  licenseUrl: "https://example.com/license",
  sourceUrl: "https://example.com/model",
  speed: 4,
  quality: 4,
  recommended: false,
  installed: false,
  ...change,
});

/** Language, its name, megabytes and quality. */
const PACKS: [string, string, number, number][] = [
  ["vi", "Vietnamese", 42, 4],
  ["zh-Hans", "Simplified Chinese", 87, 3],
  ["zh-Hant", "Traditional Chinese", 74, 3],
  ["ja", "Japanese", 85, 3],
  ["ko", "Korean", 75, 3],
  ["th", "Thai", 51, 3],
  ["fr", "French", 52, 4],
  ["de", "German", 51, 4],
  ["es", "Spanish", 52, 4],
  ["pt", "Portuguese", 51, 4],
  ["it", "Italian", 53, 4],
  ["ru", "Russian", 49, 4],
  ["ar", "Arabic", 51, 4],
  ["hi", "Hindi", 30, 3],
  ["id", "Indonesian", 30, 4],
];

const packs = PACKS.map(([language, name, megabytes, quality]) =>
  model(
    `quick-${language}`,
    "quick_translation",
    `Quick ${name} translation`,
    `Translates between ${name} and English in a few hundredths of a second, so that subtitles appear while somebody is still speaking. Two packs together translate between their languages.`,
    megabytes,
    { languages: [language, "en"], license: "MPL-2.0", speed: 5, quality, installed: language === "vi" },
  ),
);

export const localModels: LocalModel[] = [
  model("cohere-transcribe-2-nano", "recognition", "Cohere Transcribe 2 Nano", "Recognises speech in 14 languages, Vietnamese included. The best choice for most people: accurate, and several times faster than the speaker even on a laptop.", 955, {
    languages: ["vi", "en", "zh-Hans", "ja", "ko", "fr", "de", "es", "pt", "it", "ar", "nl", "pl", "el"],
    recommended: true,
    installed: true,
    speed: 5,
    quality: 5,
  }),
  model("parakeet-tdt-0.6b-v3", "recognition", "Parakeet TDT 0.6B v3", "Recognises speech in 24 European languages and knows the time of every word. Very fast on a laptop. Does not know Vietnamese, Chinese, Japanese or Korean.", 670, { languages: "en es fr de bg hr cs da nl et fi el hu it lv lt pl pt ro sk sl sv ru uk".split(" "), license: "CC-BY-4.0", speed: 5 }),
  model("qwen3-asr-0.6b", "recognition", "Qwen3-ASR 0.6B", "Recognises speech in 30 languages, among them Thai, Hindi, Indonesian, Malay and Cantonese. Keeps up with the speaker on a laptop, but subtitles appear later than with the smaller models.", 987, {
    languages: "zh-Hans zh-Hant en yue ar de fr es pt id it ko ru th vi ja tr hi ms nl sv da fi pl cs tl fa el hu ro".split(" "),
    speed: 3,
  }),
  model("whisper-small", "recognition", "Whisper small", "Recognises speech in 47 languages and detects the language by itself. For languages that the other models do not know. Slow on a laptop, and weak in Vietnamese.", 376, { languages: EVERY.filter((code) => code !== "yue"), license: "MIT", speed: 2, quality: 3 }),
  model("nemotron-streaming-0.6b", "instant_text", "Nemotron 3.5 Streaming", "Writes words down while they are spoken, and the quick translation follows them. The finished line still comes from the more careful model. For computers with 16 GB of memory or more. Made by NVIDIA.", 682, { languages: "en es zh-Hans hi ar fr de ja ru pt ko it nl pl tr uk ro cs hu sv da fi sk hr bg vi et no".split(" "), license: "OpenMDW-1.1", speed: 5, quality: 3, installed: true }),
  model("hy-mt3-1.8b", "translation", "Hy-MT3 1.8B", "Translates between all languages of LINGUA and takes the conversation into account. A subtitle line takes one to two seconds on a laptop.", 1264, { recommended: true, installed: true, speed: 3 }),
  model("supertonic-3", "voice", "Supertonic 3", "Ten natural voices and ten mixtures of them. All speak 31 languages, Vietnamese included. Faster than real time on a laptop. Does not speak Chinese, Thai or Malay.", 146, { languages: "en ko ja ar bg cs da de el es et fi fr hi hr hu id it lt lv nl pl pt ro ru sk sl sv tr uk vi".split(" "), recommended: true, license: "OpenRAIL-M" }),
  model("piper-vi-vais1000", "voice", "Piper Vietnamese", "One female voice with a northern accent that speaks only Vietnamese. Small and quick, but it sounds plainer than Supertonic.", 64, { languages: ["vi"], license: "CC-BY-4.0", speed: 5, quality: 3 }),
  model("campplus", "speaker_identification", "CAM++ voice prints", "Tells the people in a conversation apart by their voices, in any language. Small, and it takes no noticeable time.", 28, { recommended: true, installed: true, speed: 5 }),
  ...packs,
];

const voice = (connectionId: string, voiceId: string, name: string, providerName: string, change: Partial<Voice>): Voice => ({
  connectionId,
  voiceId,
  name,
  providerName,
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

export const voices: Voice[] = [
  voice("local", "F1", "Calm (F1)", "This computer", { gender: "female", age: "middle_aged", description: "Calm and composed, with a slightly low tone. Suits instructions and professional narration.", tags: ["calm", "composed"], modelId: "supertonic-3", favorite: true }),
  voice("local", "M2", "Deep (M2)", "This computer", { gender: "male", age: "middle_aged", description: "Deep and robust, calm and serious. Suits documentaries and formal content.", tags: ["deep", "serious"], modelId: "supertonic-3" }),
  voice("local", "piper-vi-vais1000/vais1000", "VAIS1000", "Piper Vietnamese", { gender: "female", languages: ["vi"], accent: "Northern", description: "Vietnamese voice with a northern accent. Needs little computing power.", tags: ["fast"], modelId: "piper-vi-vais1000", license: "CC-BY-4.0", installed: false }),
  voice("windows", "vi-VN-An", "Microsoft An", "Windows", { gender: "male", languages: ["vi"], description: null, favorite: true }),
  voice("windows", "en-US-Zira", "Microsoft Zira", "Windows", { gender: "female", languages: ["en"], accent: "American" }),
  voice("openai", "coral", "Coral", "OpenAI", { gender: "female", description: "Warm and friendly.", tags: ["conversational"] }),
  voice("openai", "onyx", "Onyx", "OpenAI", { gender: "male", description: "Deep and cinematic.", tags: ["deep", "cinematic"] }),
  voice("elevenlabs", "xK9d", "Nguyễn Hoàng Phương – kể chuyện miền Bắc", "ElevenLabs", { gender: "female", languages: ["vi", "en"], accent: "Northern", age: "old", description: "Giọng kể chuyện ấm áp, truyền cảm.", tags: ["narrator", "soft"], styles: ["calm", "sad", "excited"] }),
];

/** The voices of cloud accounts: several hundred, with everything a provider may or may not document. */
export const manyVoices: Voice[] = [
  ...voices,
  ...Array.from({ length: 480 }, (_, index) => {
    const pick = <T,>(values: readonly T[], step: number) => values[Math.floor(index / step) % values.length];
    const [language, accent] = pick([["vi", null], ["en", "American"], ["en", "British"], ["de", null], ["ja", null], ["pt", "Brazilian"], ["ar", null]] as const, 1) ?? ["en", null];
    const cloud = index % 3 === 0;
    const name = `${pick(["Aoede", "Hoài My", "Charon", "Katja", "Nam Minh", "Leda", "Sebastian-Maximilian von Hohenfels", "Orus"], 1)} ${index + 1}`;
    return voice(cloud ? "elevenlabs" : "openai", `cloud-${index}`, name, cloud ? "ElevenLabs" : "OpenAI", {
      gender: pick(["female", "male", "neutral", "unknown"], 1),
      languages: cloud ? [language, ...["en", "vi", "fr", "es", "it", "ko", "hi"].filter((code) => code !== language)] : [language],
      accent,
      age: cloud ? pick(["young", "middle-aged", "old"], 3) : null,
      description: cloud ? "Eine warme, ruhige Stimme mit viel Gefühl für lange Erzählungen, Dokumentationen und Hörbücher; auch für Werbung und Lernvideos geeignet." : null,
      tags: cloud ? [pick(["deep", "soft", "energetic", "calm"], 3), pick(["narrator", "conversational", "educational", "social media"], 6)].filter((tag) => tag !== undefined) : [],
      styles: cloud ? ["25%", "50%", "75%", "100%"] : [],
    });
  }),
];

/** A server that speaks but has no list of voices. */
export const speechServer: Connection = connection("kokoro", "open_ai_compatible", "Kokoro server", {
  endpoint: "http://localhost:8880/v1",
  hasKey: false,
  models: { recognition: null, translation: null, speech: "kokoro" },
});

const term = (id: string, sourceTerm: string, targetTerm: string, change: Partial<GlossaryEntry> = {}): GlossaryEntry => ({
  id,
  sourceTerm,
  targetTerm,
  sourceLanguage: "en",
  targetLanguage: "vi",
  kind: "term",
  caseSensitive: false,
  note: null,
  enabled: true,
  createdAt: NOW - 6 * DAY,
  updatedAt: NOW - 2 * DAY,
  ...change,
});

export const glossary: GlossaryEntry[] = [
  term("g1", "lighthouse", "ngọn hải đăng"),
  term("g2", "Mara Voss", "Mara Voss", { kind: "character_name", sourceLanguage: null, targetLanguage: null, note: "Main character" }),
  term("g3", "LINGUA", "LINGUA", { kind: "keep_original", caseSensitive: true, sourceLanguage: null, targetLanguage: null }),
  term("g5", "Harbour Authority", "Cảng vụ", { note: "Never “Cơ quan bến cảng”", createdAt: NOW - 40 * MINUTE }),
  term("g6", "灯台守", "người gác hải đăng", { sourceLanguage: "ja" }),
  term("g7", "منارة", "Ngọn hải đăng", { sourceLanguage: "ar", createdAt: NOW - 90 * DAY }),
  term("g4", "Rindfleischetikettierungsüberwachungsaufgabenübertragungsgesetz", "Luật chuyển giao nhiệm vụ giám sát ghi nhãn thịt bò", { sourceLanguage: "de", enabled: false }),
];

/** The glossary of a translator who has collected terms for years. */
export const largeGlossary: GlossaryEntry[] = [
  ...glossary,
  ...Array.from({ length: 5000 }, (_, index) => {
    const kind = (["term", "term", "character_name", "keep_original"] as const)[index % 4] ?? "term";
    const word = `${["Harbour", "Captain", "Zoë Müller", "Đà Nẵng", "engine room", "OpenSSL"][index % 6]} ${index + 1}`;
    return term(`many-${index}`, word, kind === "term" ? `thuật ngữ ${index + 1}` : word, { kind, createdAt: NOW - index * HOUR });
  }),
];
