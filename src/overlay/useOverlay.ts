import { useEffect, useReducer, useRef, useState } from "react";
import { chosenLanguage } from "@/i18n/languages";
import { showLanguage } from "@/i18n/load";
import { listen } from "@/lib/events";
import { ipc } from "@/lib/ipc";
import type { AppEvent, Settings } from "@/types";
import { sampleLine } from "./samples";
import { initialState, reduce } from "./state";

/**
 * The window stays for about 2.5 seconds after a session. During that time it still belongs to the session: no sample
 * takes the place of the last line. This is a little longer, so that nothing changes before the window is gone.
 */
export const ENDING_MS = 4000;
/** After a failure the window stays for 7 seconds, because it says what has happened. */
export const FAILURE_MS = 8500;

/** Connects the overlay with the backend. Returns `null` as long as there is nothing to draw. */
export function useOverlay() {
  const [state, dispatch] = useReducer(reduce, initialState);

  useEffect(() => {
    // The question waits until the listener is ready, so that nothing is lost between the answer and the first event.
    const listener = listen<AppEvent>("lingua:event", (event) => dispatch({ type: "event", event, now: Date.now() }));
    listener
      .then(() => ipc.bootstrap())
      .then((bootstrap) => dispatch({ type: "loaded", bootstrap, now: Date.now() }))
      .catch((error: unknown) => console.error("The overlay got no answer from LINGUA.", error));
    return () => void listener.then((stop) => stop());
  }, []);

  const { settings, running, ended, now, moment } = state;
  const language = settings && chosenLanguage(settings.general.interfaceLanguage);

  useEffect(() => {
    if (language) void showLanguage(language);
  }, [language]);

  const end = ended ? ended.at + (ended.error ? FAILURE_MS : ENDING_MS) : 0;
  const endingUntil = now < end ? end : null;
  const next = Math.min(moment?.next ?? Infinity, endingUntil ?? Infinity);

  useEffect(() => {
    if (next === Infinity) return;
    // A timer may fire a moment too early. The time that was asked for is always reached.
    const timer = setTimeout(() => dispatch({ type: "tick", now: Math.max(Date.now(), next) }), next - Date.now());
    return () => clearTimeout(timer);
  }, [next]);

  if (!settings || !moment) return null;
  // Without a session the window is only on the screen so that the user can see where it is.
  const isFree = moment.lines.length === 0 && !running && endingUntil === null;
  const sample = isFree ? sampleLine(settings) : null;
  return {
    settings,
    lines: sample ? [sample] : moment.lines,
    /** Why the session has just broken off. */
    problem: endingUntil === null ? null : (ended?.error?.message ?? null),
    applySettings: (saved: Settings) =>
      dispatch({ type: "event", event: { type: "settings", settings: saved }, now: Date.now() }),
  };
}

const SMALLEST = 14;
const LARGEST = 96;
const STEP = 2;

/** Changes the text size at once and takes the change back when it cannot be saved. */
export function useFontSize(settings: Settings, applySettings: (saved: Settings) => void) {
  // What the user chose and the backend has not confirmed yet.
  const [chosen, setChosen] = useState<number | null>(null);
  const latest = useRef(0);
  const fontSize = chosen ?? settings.subtitles.fontSize;

  async function change(direction: 1 | -1) {
    const size = Math.min(Math.max(fontSize + direction * STEP, SMALLEST), LARGEST);
    const request = ++latest.current;
    setChosen(size);
    try {
      const saved = await ipc.updateSettings({ subtitles: { ...settings.subtitles, fontSize: size } });
      if (request === latest.current) applySettings(saved);
    } catch (error) {
      console.error("The text size could not be saved.", error);
    }
    // While the user keeps clicking, the answer to an earlier click must not reset the size.
    if (request === latest.current) setChosen(null);
  }

  return {
    fontSize,
    smaller: () => void change(-1),
    larger: () => void change(1),
    canShrink: fontSize > SMALLEST,
    canGrow: fontSize < LARGEST,
  };
}
