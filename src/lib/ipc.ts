/** Typed access to the backend. The commands are listed in ARCHITECTURE.md. */
import { invoke } from "@tauri-apps/api/core";
import { t } from "@/i18n";
import type {
  AppError,
  AudioApp,
  AudioDevice,
  Bootstrap,
  Connection,
  ConnectionInput,
  ConnectionTest,
  EngineStatus,
  ExportOptions,
  GlossaryEntry,
  GlossaryInput,
  LocalModel,
  ModelOption,
  SegmentPatch,
  ServiceKind,
  Session,
  SessionDetail,
  SessionPage,
  SessionQuery,
  Settings,
  SettingsPatch,
  SetupStatus,
  SpeakerPatch,
  SpeakerProfile,
  TranscriptSegment,
  UsageStatistics,
  Voice,
  VoiceRef,
} from "@/types";

function isAppError(value: unknown): value is AppError {
  return typeof value === "object" && value !== null && "code" in value && "message" in value;
}

/** Commands reject with an `AppError`. Anything else is a defect and keeps its text. */
export function toAppError(value: unknown): AppError {
  if (isAppError(value)) return value;
  const problem = value instanceof Error ? value.message : String(value);
  return { code: "internal", message: t("Something went wrong. {problem}", { problem }), hint: null, retryable: false };
}

async function call<T = void>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toAppError(error);
  }
}

export type Folder = "data" | "models" | "logs";

/** Physical pixels, measured from the corner of the window. */
export interface MouseArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type TrayTexts = Record<"open" | "start" | "stop" | "subtitles" | "lock" | "quit" | "listening", string>;

export const ipc = {
  bootstrap: () => call<Bootstrap>("bootstrap"),

  updateSettings: (patch: SettingsPatch) => call<Settings>("update_settings", { patch }),
  resetSettings: () => call<Settings>("reset_settings"),
  setupStatus: () => call<SetupStatus>("setup_status"),

  listAudioDevices: () => call<AudioDevice[]>("list_audio_devices"),
  listAudioApps: () => call<AudioApp[]>("list_audio_apps"),

  startSession: () => call<EngineStatus>("start_session"),
  stopSession: () => call<EngineStatus>("stop_session"),

  saveConnection: (input: ConnectionInput) => call<Connection>("save_connection", { input }),
  deleteConnection: (id: string) => call("delete_connection", { id }),
  /** Works before the connection is saved. With an id and no key, the stored key is used if it belongs to the address. */
  testConnection: (input: ConnectionInput) => call<ConnectionTest>("test_connection", { input }),
  listServiceModels: (connectionId: string, service: ServiceKind) =>
    call<ModelOption[]>("list_service_models", { connectionId, service }),

  listLocalModels: () => call<LocalModel[]>("list_local_models"),
  /** Returns at once. Progress arrives as `download` events. */
  downloadModels: (ids: string[]) => call("download_models", { ids }),
  cancelDownload: (id: string) => call("cancel_download", { id }),
  deleteModel: (id: string) => call<LocalModel[]>("delete_model", { id }),

  /** `refresh` asks the providers again. Otherwise the last known list is used. */
  listVoices: (refresh = false) => call<Voice[]>("list_voices", { refresh }),
  setFavoriteVoice: (voice: VoiceRef, favorite: boolean) => call("set_favorite_voice", { voice, favorite }),
  /** Uses the voice controls from the settings. Progress arrives as `voice_preview` events. */
  previewVoice: (voice: VoiceRef, language: string, text: string | null = null) =>
    call("preview_voice", { voice, language, text }),
  stopPreview: () => call("stop_preview"),

  listSessions: (query: SessionQuery = {}) => call<SessionPage>("list_sessions", { query }),
  getSession: (id: string) => call<SessionDetail>("get_session", { id }),
  renameSession: (id: string, title: string) => call<Session>("rename_session", { id, title }),
  deleteSession: (id: string) => call("delete_session", { id }),
  deleteAllSessions: () => call("delete_all_sessions"),

  updateSegment: (id: string, patch: SegmentPatch) => call<TranscriptSegment>("update_segment", { id, patch }),
  retranslateSegment: (id: string) => call<TranscriptSegment>("retranslate_segment", { id }),
  /**
   * Plays the voice of a line again. `regenerate` creates new audio even if the last one is still known.
   * Progress arrives as `voice_preview` events with the id of the line, and `stopPreview` ends it.
   */
  speakSegment: (id: string, regenerate: boolean) => call("speak_segment", { id, regenerate }),
  updateSpeaker: (id: string, patch: SpeakerPatch) => call<SpeakerProfile>("update_speaker", { id, patch }),
  addSpeaker: (sessionId: string, name: string) => call<SpeakerProfile>("add_speaker", { sessionId, name }),

  renderExport: (sessionId: string, options: ExportOptions) => call<string>("render_export", { sessionId, options }),
  /** Asks for a file name, and proposes one with this title. Returns the path, or `null` when the user cancelled. */
  exportSession: (sessionId: string, options: ExportOptions, kind: string, title: string) =>
    call<string | null>("export_session", { sessionId, options, kind, title }),
  statistics: () => call<UsageStatistics>("statistics"),

  listGlossary: () => call<GlossaryEntry[]>("list_glossary"),
  saveGlossaryEntry: (input: GlossaryInput) => call<GlossaryEntry>("save_glossary_entry", { input }),
  deleteGlossaryEntry: (id: string) => call("delete_glossary_entry", { id }),

  /** While new keys are recorded, or known ones would do their work instead of reaching the page. */
  pauseShortcuts: (paused: boolean) => call("pause_shortcuts", { paused }),
  resetOverlayPosition: () => call("reset_overlay_position"),
  setOverlayLocked: (locked: boolean) => call("set_overlay_locked", { locked }),
  hideOverlay: () => call("hide_overlay"),
  /** Whether the overlay says that it is about to go. Its shortcut then brings the subtitles back: see `onStay`. */
  setOverlayGoodbye: (goodbye: boolean) => call("set_overlay_goodbye", { goodbye }),
  /** Where the overlay needs the mouse. `null` lets it through everywhere. */
  setOverlayMouseArea: (area: MouseArea | null) => call("set_overlay_mouse_area", { area }),
  /** The words of the menu beside the clock, in the language of LINGUA. */
  setTrayTexts: (texts: TrayTexts) => call("set_tray_texts", { texts }),
  openFolder: (folder: Folder) => call("open_folder", { folder }),
  /** Opens a page of a provider or a model in the browser. The backend refuses every other address. */
  openUrl: (url: string) => call("open_url", { url }),
};
