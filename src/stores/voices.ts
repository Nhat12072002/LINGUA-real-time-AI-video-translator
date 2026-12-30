/** The voices of all providers. Loaded when the first component needs them, then shared by all. */
import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { onLanguage, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { ipc, toAppError } from "@/lib/ipc";
import { RULES_IN_SHORT, rulesOf } from "@/lib/model-rules";
import { showError, showNotice } from "@/lib/notify";
import type { AppError, LatencyMode, LocalModel, Voice, VoiceRef } from "@/types";
import { appStore, type Backend, getBackend, useBackend } from "./backend";
import { settingsSaved, updateSettings, useSettings } from "./settings";
import { refreshSetup } from "./setup";

interface VoicesState {
  /** `null` until the first list has arrived. It stays while a new one is loading. */
  voices: readonly Voice[] | null;
  /** The models that can be downloaded, for the size of a voice that is not installed. */
  models: readonly LocalModel[];
  loading: boolean;
  /** Only while there is no list. When a later try fails, the old list stays and a toast says why. */
  error: AppError | null;
}

const EMPTY: VoicesState = { voices: null, models: [], loading: false, error: null };
export const voicesStore = create<VoicesState>(() => EMPTY);

/** The same text for the same voice, for keys and sets. */
export const voiceKey = ({ connectionId, voiceId }: VoiceRef) => `${connectionId}/${voiceId}`;

export const sameVoice = (a: VoiceRef | null | undefined, b: VoiceRef | null | undefined) =>
  Boolean(a && b && a.connectionId === b.connectionId && a.voiceId === b.voiceId);

/** Only the reference, for settings and commands. A `Voice` carries much more. */
export const refOf = ({ connectionId, voiceId }: VoiceRef): VoiceRef => ({ connectionId, voiceId });

export const findVoice = (voices: readonly Voice[] | null, voice: VoiceRef | null | undefined) =>
  voices?.find((known) => sameVoice(known, voice));

/** A voice without a list of languages speaks every language of its model. */
export const speaks = ({ languages }: Pick<Voice, "languages">, language: string) =>
  languages.length === 0 || languages.includes(language);

// Loading

let latest = 0;
/** Favourites on their way to the backend. A list that was asked for earlier does not know them yet. */
const starring = new Map<string, boolean>();

const withStar = (voice: Voice): Voice => {
  const favorite = starring.get(voiceKey(voice));
  return favorite === undefined ? voice : { ...voice, favorite };
};

/** The voices of this computer are called after their sound: "Calm (F1)". A server that names none has a "Default". */
const named = (voice: Voice): Voice =>
  voice.connectionId === "local" || voice.name === "Default" ? { ...voice, name: fromBackend(voice.name) } : voice;

async function load(refresh: boolean): Promise<void> {
  latest += 1;
  const run = latest;
  voicesStore.setState({ loading: true });
  try {
    // The list depends on the chosen model and on the privacy settings.
    await settingsSaved();
    const [voices, models] = await Promise.all([ipc.listVoices(refresh), ipc.listLocalModels()]);
    if (run !== latest) return;
    voicesStore.setState({ voices: voices.map(withStar).map(named), models, loading: false, error: null });
    // Only now the backend knows whether one of them speaks the language.
    void refreshSetup();
  } catch (error) {
    if (run !== latest) return;
    const known = voicesStore.getState().voices !== null;
    if (known) showError(error);
    voicesStore.setState({ loading: false, error: known ? null : toAppError(error) });
  }
}

/** Asks all providers again, for a button. LINGUA itself is content with the lists that the backend remembers. */
export const refreshVoices = () => load(true);

/** True as soon as a component has asked for the voices. */
function areWanted(): boolean {
  const { voices, loading, error } = voicesStore.getState();
  return voices !== null || loading || error !== null;
}

/**
 * Reads the list again, for a change that no event tells: a deleted model, or new voices of Windows. It costs nothing
 * while nobody needs the voices: the backend always looks at this computer and remembers the lists of the others.
 */
export async function reloadVoices(): Promise<void> {
  if (areWanted()) await load(false);
}
onLanguage(() => void reloadVoices());

function loadOnce() {
  if (!areWanted()) void load(false);
}

/**
 * What decides which voices exist. The time of the last check does not. The backend remembers a list together with the
 * model that it belongs to, and forgets it when the key changes, which shows itself in the status.
 */
const sources = ({ connections, settings: { dubbing, privacy } }: Backend) =>
  JSON.stringify([
    connections.map((c) => [c.id, c.name, c.status, c.hasKey, c.endpoint, c.region, c.models.speech]),
    dubbing.service,
    privacy.localOnly,
  ]);

/** Recognition and translation models have no voices. */
const hasVoices = (modelId: string) => {
  const kind = voicesStore.getState().models.find((model) => model.id === modelId)?.kind;
  return kind === "voice" || kind === "speaker_identification";
};

const voicesInstalled = (now: Backend, before: Backend) =>
  Object.values(now.downloads).some(
    ({ modelId, state }) =>
      state === "installed" && before.downloads[modelId]?.state !== "installed" && hasVoices(modelId),
  );

appStore.subscribe(({ backend: now }, { backend: before }) => {
  if (!now) {
    latest += 1;
    turn += 1;
    starring.clear();
    voicesStore.setState(EMPTY);
    return;
  }
  if (!before || now === before || !areWanted()) return;
  const compare = now.connections !== before.connections || now.settings !== before.settings;
  if ((compare && sources(now) !== sources(before)) || voicesInstalled(now, before)) void reloadVoices();
});

/** All voices of all providers. The first component that uses it starts the loading. */
export function useVoices(): VoicesState {
  useEffect(loadOnce, []);
  return voicesStore();
}

/** One voice of the list, or `undefined` while it is loading and when the provider does not list it. */
export function useVoice(voice: VoiceRef | null): Voice | undefined {
  useEffect(loadOnce, []);
  return voicesStore(({ voices }) => findVoice(voices, voice));
}

// Choices of the user

function star(voice: VoiceRef, favorite: boolean) {
  voicesStore.setState(({ voices }) => ({
    voices: voices?.map((known) => (sameVoice(known, voice) ? { ...known, favorite } : known)) ?? null,
  }));
}

/** Shown at once, and taken back with a message when it cannot be saved. */
export async function setFavoriteVoice(voice: VoiceRef, favorite: boolean): Promise<void> {
  const key = voiceKey(voice);
  starring.set(key, favorite);
  star(voice, favorite);
  try {
    await ipc.setFavoriteVoice(refOf(voice), favorite);
  } catch (error) {
    // A newer click counts more than this answer.
    if (starring.get(key) === favorite) star(voice, !favorite);
    showError(error);
  } finally {
    if (starring.get(key) === favorite) starring.delete(key);
  }
}

/**
 * Sets the voice for a target language. `null` leaves the choice to LINGUA.
 * A speaking style that the new voice does not have is dropped: it would be sent to the provider, but no control would show it.
 */
export function chooseVoice(language: string, voice: VoiceRef | null): Promise<boolean> {
  return updateSettings(({ dubbing }) => {
    const { [language]: _, ...others } = dubbing.voices;
    const styles = findVoice(voicesStore.getState().voices, voice)?.styles ?? [];
    const { style } = dubbing.tuning;
    const tuning = style === null || styles.includes(style) ? dubbing.tuning : { ...dubbing.tuning, style: null };
    return { dubbing: { ...dubbing, tuning, voices: voice ? { ...others, [language]: refOf(voice) } : others } };
  });
}

/**
 * The voice that LINGUA takes when the user has chosen none. `pick_voice` in the engine follows the same rule: a
 * favourite, and among several voices one that speaks nearly at once, unless accuracy counts most.
 */
export function automaticVoice(
  voices: readonly Voice[] | null,
  connectionId: string,
  language: string,
  mode: LatencyMode,
): Voice | undefined {
  const usable = voices?.filter((v) => v.connectionId === connectionId && v.installed && speaks(v, language)) ?? [];
  const best = (list: readonly Voice[]) =>
    (mode === "accuracy" ? undefined : list.find((voice) => voice.tags.includes("fast"))) ?? list[0];
  return best(usable.filter((voice) => voice.favorite)) ?? best(usable);
}

export function useAutomaticVoice(connectionId: string, language: string): Voice | undefined {
  const { voices } = useVoices();
  const mode = useSettings(({ recognition }) => recognition.latencyMode);
  return useMemo(() => automaticVoice(voices, connectionId, language, mode), [voices, connectionId, language, mode]);
}

// Samples

export type SampleState = "idle" | "loading" | "playing";

const sampleOf = ({ preview }: Backend, voice: VoiceRef): SampleState =>
  preview && preview.segmentId === null && sameVoice(preview.voice, voice) ? preview.state : "idle";

/** Whether the sample of this voice is loading or playing right now, as the backend reports it. */
export const useSampleState = (voice: VoiceRef): SampleState => useBackend((backend) => sampleOf(backend, voice));

/** Grows with every start and stop, so that a series of samples notices that it is not wanted any more. */
let turn = 0;

async function play(voice: VoiceRef, language: string, text: string | null, own: number): Promise<boolean> {
  // The sample uses the voice controls, and one of them may have been moved a moment ago.
  await settingsSaved();
  if (own !== turn) return false;
  try {
    await ipc.previewVoice(refOf(voice), language, text);
    return true;
  } catch (error) {
    showError(error);
    return false;
  }
}

/** Plays a sample with the current voice controls. Without a text LINGUA takes one of its own. */
export async function playSample(voice: VoiceRef, language: string, text: string | null = null): Promise<void> {
  turn += 1;
  await play(voice, language, text, turn);
}

export async function stopSample(): Promise<void> {
  turn += 1;
  try {
    await ipc.stopPreview();
  } catch (error) {
    showError(error);
  }
}

/** Resolves as soon as the condition holds. */
const until = (holds: (backend: Backend) => boolean) =>
  new Promise<void>((resolve) => {
    if (holds(getBackend())) return resolve();
    const stop = appStore.subscribe(({ backend }) => {
      if (backend && !holds(backend)) return;
      stop();
      resolve();
    });
  });

/**
 * Plays the same text with one voice after the other. Resolves after the last one, and as soon as
 * the user stops it or listens to something else. A voice that fails is skipped with a message.
 */
export async function playSamples(voices: readonly VoiceRef[], language: string, text: string | null): Promise<void> {
  if (getBackend().preview) await stopSample();
  turn += 1;
  const own = turn;
  await until((backend) => !backend.preview || own !== turn);
  for (const voice of voices) {
    if (own !== turn) return;
    let started = false;
    let failed = false;
    // Listens before it asks, because a short sample can be over before the answer arrives.
    const over = until((backend) => {
      const running = sampleOf(backend, voice) !== "idle";
      started ||= running;
      return !running && (started || failed);
    });
    failed = !(await play(voice, language, text, own));
    if (!failed) await over;
    // Something else plays, for example a line of the transcript.
    if (own !== turn || (getBackend().preview && sampleOf(getBackend(), voice) === "idle")) return;
  }
}

// Models

/**
 * Progress arrives in `backend.downloads`. A button beside a voice has no room for the rules of its model, so a notice
 * names them.
 */
export function downloadModel(id: string) {
  void ipc.downloadModels([id]).catch(showError);
  const model = voicesStore.getState().models.find((known) => known.id === id);
  const rules = model && rulesOf(model);
  if (!rules) return;
  const title = t("With this download you accept the rules of use of {name}.", { name: fromBackend(model.name) });
  showNotice(
    { level: "info", title, message: tr(RULES_IN_SHORT), code: null },
    { label: t("Read the rules"), onClick: () => void ipc.openUrl(rules).catch(showError) },
  );
}
export const cancelDownload = (id: string) => void ipc.cancelDownload(id).catch(showError);
