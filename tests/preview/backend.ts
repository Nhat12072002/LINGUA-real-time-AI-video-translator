/** Answers every command from memory, close enough to the real backend to click through the pages. */
import type {
  AppEvent,
  Connection,
  EngineStatus,
  LocalModel,
  ServiceState,
  Session,
  Settings,
  SetupStatus,
  SpeakerProfile,
  Theme,
  TranscriptSegment,
  VoiceRef,
} from "@/types";
import { exampleStatus } from "@/test/app";
import { fold } from "@/lib/text";
import { appError, defaultSettings, mockBackend } from "@/test/backend";
import * as data from "./data";
import { type Scenario, usedBootstrap } from "./scenarios";

type Args = Record<string, unknown>;

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
let counter = 0;
const newId = () => `new-${(counter += 1)}`;

function text(args: Args, name: string): string {
  const value = args[name];
  return typeof value === "string" ? value : "";
}

function object(args: Args, name: string): Args {
  const value = args[name];
  return typeof value === "object" && value !== null ? { ...value } : {};
}

function find<T extends { id: string }>(list: T[], id: string): T {
  const entry = list.find((item) => item.id === id);
  if (!entry) throw appError("not_found", "This entry does not exist any more.");
  return entry;
}

/** Drops one entry in place, because the lists are shared by all commands. */
function remove<T extends { id: string }>(list: T[], id: string) {
  const index = list.findIndex((item) => item.id === id);
  if (index >= 0) list.splice(index, 1);
}

/** The first lines of a file, in the formats of the backend but without its rules for long and overlapping lines. */
function renderExport(options: Args): string {
  const { format, content, includeSpeakers, includeTimestamps, offsetMs, unnamedSpeaker } = options;
  const time = (ms: number, sign: string) => {
    const [clock, rest] = new Date(Math.max(0, ms + Number(offsetMs))).toISOString().slice(11, 23).split(".");
    return `${clock}${sign}${rest}`;
  };
  const cues = data.liveLines.slice(0, 10).map((line, index) => {
    const texts = [content !== "original" && line.translatedText, content !== "translated" && line.originalText].filter(Boolean);
    const speaker = data.speakers.find(({ id }) => id === line.speakerId);
    const unnamed = String(unnamedSpeaker).replace("{number}", String(speaker?.number));
    const body = `${includeSpeakers && speaker ? `${speaker.name ?? unnamed}: ` : ""}${texts.join("\n")}\n`;
    if (format === "txt") return `${includeTimestamps ? `[${time(line.startMs, ".").slice(0, 8)}] ` : ""}${body}`;
    const sign = format === "srt" ? "," : ".";
    return `${format === "srt" ? `${index + 1}\n` : ""}${time(line.startMs, sign)} --> ${time(line.endMs, sign)}\n${body}`;
  });
  return (format === "vtt" ? "WEBVTT\n\n" : "") + cues.join(format === "txt" && content !== "both" ? "" : "\n");
}

/** The sound of a voice with pauses, for the meters. Only the preview invents sound. */
function levelsAt(time: number) {
  const talking = Math.sin(time / 1700) + Math.sin(time / 730) > -0.35;
  const bars = Array.from({ length: 5 }, (_, index) => {
    const t = time + index * 10;
    const syllable = 0.5 + 0.5 * Math.sin(t / 58) * Math.sin(t / 211);
    return talking ? 0.04 + 0.42 * syllable * (0.65 + 0.35 * Math.random()) : 0.002 + 0.004 * Math.random();
  });
  const peak = Math.max(...bars);
  return { peak, rms: peak * 0.6, speech: talking, bars };
}

const SILENCE = { peak: 0, rms: 0, speech: false, bars: [0, 0, 0, 0, 0] };

export function installPreviewBackend(scenario: Scenario, theme: Theme | null, language: string | null) {
  const first = usedBootstrap();
  Object.assign(first, scenario.state?.(first));
  if (theme) first.settings.general.theme = theme;
  first.settings.general.interfaceLanguage = language;

  let settings: Settings = first.settings;
  let status: EngineStatus = first.status;
  const connections = [...first.connections];
  const sessions = scenario.unused ? [] : [...(scenario.sessions ?? data.sessions)];
  const glossary = [...(scenario.glossary ?? data.glossary)];
  const stored = new Map(data.stateLines.map((line) => [line.id, line]));
  const addedSpeakers: SpeakerProfile[] = [];
  const missing = Object.values(scenario.setup ?? {}).flatMap((state) => state.missingModels);
  const isThere = (id: string, usual: boolean) => scenario.installed?.includes(id) ?? (usual && !missing.includes(id));
  let models = data.localModels.map((model) => ({ ...model, installed: isThere(model.id, model.installed) }));
  let voices = (scenario.voices ?? data.voices)
    .filter((voice) => !scenario.installed || connections.some(({ id }) => id === voice.connectionId))
    .map((voice) => ({
      ...voice,
      favorite: voice.favorite && !scenario.unused,
      installed: scenario.installed && voice.modelId ? scenario.installed.includes(voice.modelId) : voice.installed,
    }));
  let timers: number[] = [];

  const emit = (event: AppEvent) => void backend.emit(event);
  const setStatus = (next: EngineStatus) => {
    status = next;
    emit({ type: "status", status });
    return status;
  };

  function startLevels() {
    timers.push(window.setInterval(() => void backend.emitLevels(scenario.quiet ? SILENCE : levelsAt(performance.now())), 50));
  }

  function stopSession() {
    for (const timer of timers) window.clearInterval(timer);
    timers = [];
    return setStatus(exampleStatus("idle", { features: settings.features }));
  }

  /** Plays the sample dialogue: heard word by word, then translated piece by piece. */
  async function speakDialogue(sessionId: string) {
    for (let index = 0; status.sessionId === sessionId; index += 1) {
      const line = data.dialogueLine(index, { id: `${sessionId}-${index}`, sessionId });
      const words = line.originalText.split(" ");
      let revision = 1;
      const show = (change: Partial<TranscriptSegment>) => {
        const segment = { ...line, translatedText: null, translationStatus: "pending" as const, revision, ...change };
        revision += 1;
        if (status.sessionId === sessionId) emit({ type: "segment", segment });
      };
      for (let count = 2; count < words.length; count += 2) {
        show({ originalText: words.slice(0, count).join(" "), transcriptionStatus: "partial" });
        await pause(320);
      }
      show({ translationStatus: "translating" });
      await pause(700);
      const translation = line.translatedText?.split(" ") ?? [];
      for (let count = 2; count < translation.length; count += 3) {
        show({ translatedText: translation.slice(0, count).join(" "), translationStatus: "translating" });
        await pause(140);
      }
      show({ translatedText: line.translatedText, translationStatus: "done" });
      await pause(700);
    }
  }

  async function start(): Promise<EngineStatus> {
    const sessionId = newId();
    setStatus(exampleStatus("starting", { sessionId, detail: "Getting everything ready" }));
    await pause(900);
    if (status.sessionId !== sessionId) throw appError("cancelled", "The start was cancelled.");
    startLevels();
    void speakDialogue(sessionId);
    return setStatus(
      exampleStatus("listening", {
        sessionId,
        features: settings.features,
        speech: settings.features.voice ? data.SERVICES.speech : null,
      }),
    );
  }

  /** Only as far as it depends on the models of this computer. */
  function checkSetup(): SetupStatus {
    const isMissing = (id: string) => !models.some((model) => model.id === id && model.installed);
    const check = (state: ServiceState, connectionId: string, id: string, extra: string[] = []): ServiceState => {
      const connection = connections.find((entry) => entry.id === connectionId);
      if (connection && connection.kind !== "local") {
        const provider = { connectionId, name: connection.name, model: null, isLocal: connection.builtin };
        return { ...state, provider, optionalModels: extra };
      }
      if (!isMissing(id)) return { ...state, optionalModels: extra };
      const name = data.localModels.find((model) => model.id === id)?.name ?? id;
      const problem = appError("model_not_installed", `${name} is not installed.`, "Download it in the setup.");
      return { ...state, ready: false, problem, missingModels: [id], optionalModels: extra };
    };
    const { recognition, translation, dubbing } = settings;
    const helpers = [
      ...(recognition.identifySpeakers && isMissing("campplus") ? ["campplus"] : []),
      ...(recognition.livePreview && isMissing("nemotron-streaming-0.6b") ? ["nemotron-streaming-0.6b"] : []),
    ];
    const voice = dubbing.voices[translation.targetLanguage]?.connectionId ?? dubbing.service.connectionId;
    const packs = [recognition.sourceLanguage, translation.targetLanguage]
      .filter((language) => language !== null && language !== "en")
      .map((language) => `quick-${language}`);
    const quick = packs.filter((id) => recognition.livePreview && models.some((model) => model.id === id && !model.installed));
    // The packs are enough when both languages are certain.
    const translator = recognition.sourceLanguage !== null && !packs.some(isMissing) ? packs[0] : "hy-mt3-1.8b";
    const speaks = ({ kind, id, languages }: LocalModel) =>
      kind === "voice" && id !== "supertonic-3" && languages.includes(translation.targetLanguage);
    const isOpen = recognition.latencyMode !== "accuracy" && !dubbing.voices[translation.targetLanguage];
    const quickVoices = isOpen ? models.filter((model) => speaks(model) && !model.installed).map(({ id }) => id) : [];
    return {
      recognition: check(data.setup.recognition, recognition.service.connectionId, "cohere-transcribe-2-nano", helpers),
      translation: check(data.setup.translation, translation.service.connectionId, translator ?? "hy-mt3-1.8b", quick),
      speech: check(data.setup.speech, voice, "supertonic-3", quickVoices),
    };
  }

  function setInstalled(id: string, installed: boolean) {
    models = models.map((model) => (model.id === id ? { ...model, installed } : model));
    voices = voices.map((voice) => (voice.modelId === id ? { ...voice, installed } : voice));
    return models;
  }

  const cancelled = new Set<string>();
  async function download(id: string) {
    const totalBytes = find(models, id).downloadBytes;
    cancelled.delete(id);
    for (let part = 0; part < 1; part += 0.05) {
      if (cancelled.has(id)) return;
      emit({
        type: "download",
        progress: {
          modelId: id,
          state: "downloading",
          downloadedBytes: totalBytes * part,
          totalBytes,
          bytesPerSecond: totalBytes / 6,
          error: null,
        },
      });
      await pause(300);
    }
    setInstalled(id, true);
    emit({
      type: "download",
      progress: { modelId: id, state: "installed", downloadedBytes: totalBytes, totalBytes, bytesPerSecond: 0, error: null },
    });
  }

  function linesOf(session: Session): TranscriptSegment[] {
    const states = data.stateLines.filter((line) => line.sessionId === session.id);
    if (states.length > 0) return states.map((line) => stored.get(line.id) ?? line);
    return Array.from({ length: session.segmentCount }, (_, index) => {
      const id = `${session.id}-${index}`;
      const line = stored.get(id) ?? data.dialogueLine(index, { id, sessionId: session.id });
      stored.set(id, line);
      return line;
    });
  }

  function changeLine(id: string, change: Partial<TranscriptSegment>): TranscriptSegment {
    const line = stored.get(id) ?? data.liveLines.find((segment) => segment.id === id);
    if (!line) throw appError("not_found", "This line does not exist any more.");
    const next = { ...line, ...change, revision: line.revision + 1 };
    stored.set(id, next);
    emit({ type: "segment", segment: next });
    return next;
  }

  /** Counts the samples, so that a new one or "stop" ends the one before. */
  let playing = 0;
  async function play(voice: VoiceRef, segmentId: string | null) {
    playing += 1;
    const own = playing;
    emit({ type: "voice_preview", voice, segmentId, state: "loading" });
    await pause(600);
    if (own !== playing) return;
    emit({ type: "voice_preview", voice, segmentId, state: "playing" });
    window.setTimeout(() => {
      if (own === playing) emit({ type: "voice_preview", voice, segmentId, state: "stopped" });
    }, 2500);
  }

  const commands: Record<string, (args: Args) => unknown> = {
    bootstrap: () => first,
    setup_status: () => scenario.setup ?? (scenario.installed ? checkSetup() : data.setup),
    update_settings: (args) => {
      settings = { ...settings, ...object(args, "patch") };
      emit({ type: "settings", settings });
      return settings;
    },
    reset_settings: () => {
      settings = { ...defaultSettings(), general: settings.general };
      return settings;
    },
    list_audio_devices: () => data.devices,
    list_audio_apps: () => data.audioApps,
    start_session: start,
    stop_session: stopSession,

    save_connection: (args) => {
      const { apiKey, id, ...input } = object(args, "input");
      const known = connections.find((connection) => connection.id === id);
      const base = known ?? { ...data.connections[2]!, id: newId(), hasKey: false };
      const hasKey = apiKey === null ? base.hasKey : apiKey !== "";
      const state = { hasKey, status: "unknown" as const, statusMessage: null, checkedAt: null };
      const saved: Connection = Object.assign({ ...base }, input, state);
      if (known) connections.splice(connections.indexOf(known), 1, saved);
      else connections.push(saved);
      emit({ type: "connections", connections: [...connections] });
      return saved;
    },
    delete_connection: (args) => {
      remove(connections, text(args, "id"));
      emit({ type: "connections", connections: [...connections] });
    },
    /** A key with the word "wrong" is rejected. The result is stored when the connection exists. */
    test_connection: async (args) => {
      await pause(700);
      const input = object(args, "input");
      const wrong = text(input, "apiKey").includes("wrong") || input["id"] === "elevenlabs";
      const error = wrong ? appError("invalid_api_key", `${text(input, "name")} rejected the API key.`, "Check the key and what it is allowed to do.") : null;
      const message = error?.message ?? "Connected. 12 models available.";
      const known = connections.findIndex((connection) => connection.id === input["id"]);
      if (known >= 0) {
        const status = error ? ("failed" as const) : ("ready" as const);
        connections.splice(known, 1, { ...connections[known]!, status, statusMessage: message, checkedAt: Date.now() });
        emit({ type: "connections", connections: [...connections] });
      }
      return { ok: !wrong, latencyMs: 212, message, error };
    },
    list_service_models: async (args) => {
      await pause(400);
      const kind = connections.find((connection) => connection.id === args["connectionId"])?.kind;
      if (kind === "open_ai_compatible") return data.serverModels;
      const services = data.providers.find((provider) => provider.kind === kind)?.services;
      return services?.find((service) => service.service === args["service"])?.models ?? [];
    },

    list_local_models: () => models,
    download_models: ({ ids }) => {
      if (Array.isArray(ids)) for (const id of ids) void download(String(id));
    },
    cancel_download: (args) => {
      cancelled.add(text(args, "id"));
      emit({
        type: "download",
        progress: { modelId: text(args, "id"), state: "cancelled", downloadedBytes: 0, totalBytes: 1, bytesPerSecond: 0, error: null },
      });
    },
    delete_model: (args) => setInstalled(text(args, "id"), false),

    list_voices: () => voices,
    set_favorite_voice: (args) => {
      const { voiceId } = object(args, "voice");
      voices = voices.map((voice) => (voice.voiceId === voiceId ? { ...voice, favorite: args["favorite"] === true } : voice));
    },
    preview_voice: (args) =>
      play({ connectionId: text(object(args, "voice"), "connectionId"), voiceId: text(object(args, "voice"), "voiceId") }, null),
    stop_preview: () => {
      playing += 1;
      emit({ type: "voice_preview", voice: { connectionId: "", voiceId: "" }, segmentId: null, state: "stopped" });
    },

    list_sessions: (args) => {
      const query = object(args, "query");
      const wanted = fold(text(query, "text"));
      const inDialogue = data.DIALOGUE.some((texts) => fold(texts.join("\n")).includes(wanted));
      const found = sessions.filter((session) => inDialogue || fold(session.title).includes(wanted));
      const offset = Number(query["offset"] ?? 0);
      return { sessions: found.slice(offset, offset + Number(query["limit"] ?? 50)), total: found.length };
    },
    get_session: (args) => {
      if (text(args, "id") === data.LIVE_SESSION) {
        const session = { ...data.sessions[0]!, id: data.LIVE_SESSION, segmentCount: first.segments.length };
        return { session, segments: first.segments, speakers: first.speakers };
      }
      const session = find(sessions, text(args, "id"));
      const speakers = [
        ...data.speakers.map((speaker) => ({ ...speaker, sessionId: session.id })),
        ...addedSpeakers.filter((speaker) => speaker.sessionId === session.id),
      ];
      return { session, segments: linesOf(session), speakers };
    },
    rename_session: (args) => Object.assign(find(sessions, text(args, "id")), { title: text(args, "title") }),
    delete_session: (args) => remove(sessions, text(args, "id")),
    delete_all_sessions: () => sessions.splice(0),
    update_segment: (args) => {
      const patch = object(args, "patch");
      return changeLine(text(args, "id"), {
        ...patch,
        ...("originalText" in patch && { transcriptionStatus: "edited" }),
        ...("translatedText" in patch && { translationStatus: "edited" }),
      });
    },
    retranslate_segment: async (args) => {
      await pause(900);
      return changeLine(text(args, "id"), { translatedText: "Câu này vừa được dịch lại.", translationStatus: "done", error: null });
    },
    speak_segment: (args) => play({ connectionId: "local", voiceId: "supertonic-f1" }, text(args, "id")),
    update_speaker: (args) => {
      const { automaticVoice, ...patch } = object(args, "patch");
      const speakers = [...data.speakers, ...addedSpeakers];
      const choice = "voice" in patch ? { voiceLocked: true } : automaticVoice === true && { voice: null, voiceLocked: false };
      const speaker = Object.assign(find(speakers, text(args, "id")), patch, choice);
      emit({ type: "speakers", speakers: speakers.map((known) => ({ ...known })) });
      return speaker;
    },
    add_speaker: (args) => {
      const sessionId = text(args, "sessionId");
      const number = data.speakers.length + addedSpeakers.length + 1;
      const speaker = { ...data.speakers[2]!, id: newId(), number, name: text(args, "name"), sessionId };
      addedSpeakers.push(speaker);
      if (sessionId === data.LIVE_SESSION) emit({ type: "speakers", speakers: [...data.speakers, ...addedSpeakers] });
      return speaker;
    },
    render_export: (args) => renderExport(object(args, "options")),
    export_session: () => "Documents\\LINGUA\\The Lighthouse Keeper.srt",
    statistics: () => (scenario.unused ? data.noStatistics : data.statistics),

    list_glossary: () => [...glossary],
    save_glossary_entry: (args) => {
      const { id, ...input } = object(args, "input");
      const known = glossary.find((entry) => entry.id === id);
      const saved = Object.assign({ ...(known ?? data.glossary[0]!) }, input, { id: known?.id ?? newId(), createdAt: known?.createdAt ?? Date.now(), updatedAt: Date.now() });
      if (known) glossary.splice(glossary.indexOf(known), 1, saved);
      else glossary.push(saved);
      return saved;
    },
    delete_glossary_entry: (args) => remove(glossary, text(args, "id")),

    pause_shortcuts: () => null,
    set_tray_texts: () => null,
    reset_overlay_position: () => null,
    set_overlay_locked: () => null,
    hide_overlay: () => null,
    set_overlay_goodbye: () => null,
    set_overlay_mouse_area: () => null,
    open_folder: () => null,
    open_url: () => null,
  };

  for (const [name, error] of Object.entries(scenario.failing ?? {})) {
    commands[name] = async () => {
      await pause(150);
      throw error;
    };
  }
  for (const name of scenario.silent ?? []) commands[name] = () => new Promise(() => {});

  const answered = commands["bootstrap"];
  commands["bootstrap"] = async (args) => {
    const result = await answered?.(args);
    // After the answer, like events that belong to a running application.
    window.setTimeout(() => {
      scenario.events?.forEach(emit);
      if (status.state === "listening") startLevels();
    }, 30);
    return result;
  };

  const backend = mockBackend(commands);
}
