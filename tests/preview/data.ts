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
  recognition: { service: "recognition", ready: true, provider: SERVICES.recognition, problem: null, missingModels: [] },
  translation: { service: "translation", ready: true, provider: SERVICES.translation, problem: null, missingModels: [] },
  speech: { service: "speech", ready: true, provider: SERVICES.speech, problem: null, missingModels: [] },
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
    problem: appError("missing_api_key", "OpenAI has no API key.", "Enter a key in the settings."),
  },
  speech: {
    ...setup.speech,
    ready: false,
    problem: appError("model_not_installed", "The voices are not installed.", "Download them in the setup."),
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

const onThisComputer = { needsKey: false, keyUrl: null, isLocal: true, privacyNote: "Nothing leaves this computer." };

export const providers: ProviderDescriptor[] = [
  provider(
    "local",
    "This computer",
    "Models that run on your processor, without an account.",
    [
      service("recognition", { languageDetection: true, wordTimestamps: true }),
      service("translation", { context: true, glossary: true, styles: true }),
      service("speech", { speed: true }),
    ],
    onThisComputer,
  ),
  provider("windows", "Windows voices", "The voices that are installed in Windows.", [service("speech", { speed: true })], onThisComputer),
  provider("open_ai", "OpenAI", "Speech, translation and voices with one key.", [
    service("recognition", { streaming: true, languageDetection: true }, ["gpt-4o-mini-transcribe", "gpt-4o-transcribe", "whisper-1"]),
    service("translation", { context: true, glossary: true, styles: true }, ["gpt-4o-mini", "gpt-4o"]),
    service("speech", { streaming: true, speakingStyle: true, speed: true }, ["gpt-4o-mini-tts", "tts-1"]),
  ]),
  provider(
    "open_ai_compatible",
    "Compatible server",
    "Any server with the same interface as OpenAI, also on your own network.",
    [service("recognition", { languageDetection: true }), service("translation", { context: true, glossary: true, styles: true }), service("speech", { streaming: true })],
    { customEndpoint: true, defaultEndpoint: "http://localhost:8000/v1", needsKey: false, keyUrl: null },
  ),
  provider("deep_l", "DeepL", "Precise translation of 30 languages.", [
    service("translation", { context: true, glossary: true, styles: true }, [], ["vi", "en", "zh-Hans", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "id"]),
  ]),
  provider("google_cloud", "Google Cloud", "Translation and voices in many languages.", [
    service("translation", { glossary: true }),
    service("speech", { speed: true }),
  ]),
  provider("eleven_labs", "ElevenLabs", "Very natural voices.", [
    service("speech", { streaming: true, stability: true, similarity: true, speakingStyle: true, voiceCloning: true, speed: true }, ["eleven_flash_v2_5", "eleven_multilingual_v2"]),
  ]),
  provider(
    "azure_speech",
    "Azure Speech",
    "Voices with regional accents and speaking styles.",
    [service("recognition", { streaming: true }), service("speech", { streaming: true, speakingStyle: true, speed: true })],
    { needsRegion: true },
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
  connection("windows", "windows", "Windows voices", { hasKey: false, builtin: true }),
  connection("openai", "open_ai", "OpenAI", { statusMessage: "Connected. 3 models available." }),
  connection("elevenlabs", "eleven_labs", "ElevenLabs", {
    status: "failed",
    statusMessage: "ElevenLabs rejected the API key.",
  }),
];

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
  ["Session of Dec 3", null, "vi", "All applications", 20 * DAY],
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

export const audioApps: AudioApp[] = [
  app(4120, "Microsoft Edge", "msedge.exe", { isActive: true, peak: 0.42 }),
  app(9032, "Spotify", "Spotify.exe", { volume: 0.6 }),
  app(1188, "VLC media player", "vlc.exe"),
];

const model = (id: string, kind: LocalModel["kind"], name: string, description: string, megabytes: number, change: Partial<LocalModel> = {}): LocalModel => ({
  id,
  kind,
  name,
  description,
  languages: [],
  downloadBytes: megabytes * 1_000_000,
  license: "Apache 2.0",
  licenseUrl: null,
  sourceUrl: "https://example.com/model",
  speed: 4,
  quality: 4,
  recommended: false,
  installed: false,
  ...change,
});

export const localModels: LocalModel[] = [
  model("cohere-transcribe-2-nano", "recognition", "Cohere Transcribe 2 Nano", "Fast and accurate in 14 languages, with Vietnamese, Chinese and Japanese.", 243, {
    languages: ["vi", "en", "zh-Hans", "ja", "ko", "fr", "de", "es", "pt", "it", "ar", "nl", "pl", "el"],
    recommended: true,
    installed: true,
    speed: 5,
    quality: 5,
  }),
  model("parakeet-tdt-0.6b-v3", "recognition", "Parakeet TDT 0.6B v3", "25 European languages with exact word times.", 670, { license: "CC BY 4.0", speed: 5 }),
  model("whisper-small", "recognition", "Whisper small", "99 languages. Slower, and weak in Vietnamese.", 610, { license: "MIT", speed: 2, quality: 3 }),
  model("hy-mt3-1.8b", "translation", "Hy-MT3 1.8B", "Natural translation with the context of the dialogue.", 1130, { recommended: true, installed: true, speed: 3 }),
  model("supertonic-3", "voice", "Supertonic 3", "Ten voices for 31 languages.", 265, { recommended: true, installed: true, license: "OpenRAIL-M" }),
  model("piper-vi-vais1000", "voice", "Piper Vietnamese", "One female voice with a northern accent that speaks only Vietnamese.", 64, { license: "CC-BY-4.0", languages: ["vi"], speed: 5, quality: 3 }),
  model("campplus", "speaker_identification", "CAM++", "Tells speakers apart by their voice.", 28, { recommended: true, installed: true, speed: 5 }),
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
  voice("local", "F1", "Sarah", "This computer", { gender: "female", age: "young", description: "Calm and clear.", tags: ["soft", "conversational"], modelId: "supertonic-3", favorite: true }),
  voice("local", "M2", "Robert", "This computer", { gender: "male", age: "old", description: "Deep and steady, good for narration.", tags: ["deep", "narrator"], modelId: "supertonic-3" }),
  voice("local", "piper-vi-vais1000/vais1000", "VAIS1000", "Piper Vietnamese", { gender: "female", languages: ["vi"], accent: "Northern", description: "Vietnamese voice with a northern accent. Needs little computing power.", tags: ["fast"], modelId: "piper-vi-vais1000", license: "CC-BY-4.0", installed: false }),
  voice("windows", "vi-VN-An", "Microsoft An", "Windows voices", { gender: "male", languages: ["vi"], accent: "Southern", description: "The Vietnamese voice of Windows.", favorite: true }),
  voice("windows", "en-US-Zira", "Microsoft Zira", "Windows voices", { gender: "female", languages: ["en"], accent: "American" }),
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
  term("g4", "Rindfleischetikettierungsüberwachungsaufgabenübertragungsgesetz", "Luật chuyển giao nhiệm vụ giám sát ghi nhãn thịt bò", { sourceLanguage: "de", enabled: false }),
];
