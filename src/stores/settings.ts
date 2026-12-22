/**
 * Settings are shown at once, saved in the background and taken back when saving fails.
 *
 * What the user sees is `saved` with the changes on top that are still on their way.
 * One save runs at a time. Changes that arrive meanwhile are combined into the next one.
 */
import { useCallback } from "react";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import type { Settings, SettingsPatch } from "@/types";
import { getBackend, patchBackend, useBackend } from "./backend";

/** Pause between two saves. A dragged colour picker sends 60 changes per second. */
const PAUSE_MS = 80;

interface Batch {
  patch: SettingsPatch;
  result: Promise<boolean>;
  finish: (saved: boolean) => void;
}

let saved: Settings | null = null;
let sending: Batch | null = null;
let waiting: Batch | null = null;
let working = false;

/** Takes over what the backend reports, without losing changes that are still on their way. */
export function receiveSettings(settings: Settings) {
  saved = settings;
  show();
}

function show() {
  if (saved) patchBackend({ settings: { ...saved, ...sending?.patch, ...waiting?.patch } });
}

function newBatch(): Batch {
  let finish: Batch["finish"] = () => {};
  const result = new Promise<boolean>((resolve) => {
    finish = resolve;
  });
  return { patch: {}, result, finish };
}

async function saveAll() {
  if (working) return;
  working = true;
  // Lets every change of the same click join the first batch.
  await Promise.resolve();
  while (waiting) {
    sending = waiting;
    waiting = null;
    const { patch, finish } = sending;
    let done = false;
    try {
      const answer = await ipc.updateSettings(patch);
      // Only the sections that were sent: another section may have changed since the answer was written.
      const confirmed = Object.fromEntries(Object.entries(answer).filter(([section]) => section in patch));
      if (saved) saved = { ...saved, ...confirmed };
      done = true;
    } catch (error) {
      showError(error);
    }
    sending = null;
    show();
    finish(done);
    if (done) await new Promise((resolve) => setTimeout(resolve, PAUSE_MS));
  }
  working = false;
}

/**
 * Replaces one or more sections at once. Resolves to false when saving failed;
 * the change is then taken back and the user has been told.
 */
export function updateSettings(change: SettingsPatch | ((current: Settings) => SettingsPatch)): Promise<boolean> {
  saved ??= getBackend().settings;
  const patch = typeof change === "function" ? change(getBackend().settings) : change;
  waiting ??= newBatch();
  // A section that is present but undefined means "leave it alone", the same as in the backend.
  Object.assign(waiting.patch, Object.fromEntries(Object.entries(patch).filter(([, value]) => value !== undefined)));
  const { result } = waiting;
  show();
  void saveAll();
  return result;
}

/** Waits until the backend knows every change. Call it before a command that depends on the settings. */
export async function settingsSaved(): Promise<void> {
  for (let batch = waiting ?? sending; batch; batch = waiting ?? sending) await batch.result;
}

/** Sets everything back to the defaults. Resolves to false when that failed. */
export async function resetSettings(): Promise<boolean> {
  try {
    await settingsSaved();
    receiveSettings(await ipc.resetSettings());
    return true;
  } catch (error) {
    showError(error);
    return false;
  }
}

/** A list is replaced as a whole. Of any other section only the given fields change. */
type SectionChange<K extends keyof Settings> = Settings[K] extends unknown[] ? Settings[K] : Partial<Settings[K]>;

export function updateSection<K extends keyof Settings>(section: K, change: SectionChange<K>): Promise<boolean> {
  return updateSettings((current) => {
    const value = Array.isArray(change) ? change : { ...current[section], ...change };
    return { [section]: value };
  });
}

/** `const theme = useSettings((s) => s.general.theme)` */
export const useSettings = <T>(selector: (settings: Settings) => T): T => useBackend((b) => selector(b.settings));

/** `const [subtitles, setSubtitles] = useSection("subtitles")` and then `setSubtitles({ fontSize: 32 })`. */
export function useSection<K extends keyof Settings>(section: K) {
  const value = useSettings((settings) => settings[section]);
  const update = useCallback((change: SectionChange<K>) => updateSection(section, change), [section]);
  return [value, update] as const;
}
