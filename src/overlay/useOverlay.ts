import { useEffect, useEffectEvent, useReducer, useRef, useState } from "react";
import { chosenLanguage } from "@/i18n/languages";
import { showLanguage } from "@/i18n/load";
import { nameLanguages } from "@/i18n/names";
import { listen, onStay } from "@/lib/events";
import { speakerName } from "@/lib/format";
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
/** How long the window says that the subtitles are hidden, before it goes. */
export const GOODBYE_MS = 6000;

/** Connects the overlay with the backend. Returns `null` as long as there is nothing to draw. */
export function useOverlay() {
  const [state, dispatch] = useReducer(reduce, initialState);

  useEffect(() => {
    // The question waits until the listener is ready, so that nothing is lost between the answer and the first event.
    const listener = listen<AppEvent>("lingua:event", (event) => dispatch({ type: "event", event, now: Date.now() }));
    listener
      .then(() => ipc.bootstrap())
      .then((bootstrap) => {
        // The reason of a failure may name a language, which is translated as well.
        nameLanguages(bootstrap.languages);
        dispatch({ type: "loaded", bootstrap, now: Date.now() });
      })
      .catch((error: unknown) => console.error("The overlay got no answer from LINGUA.", error));
    return () => void listener.then((stop) => stop());
  }, []);
  useEffect(() => onStay(() => dispatch({ type: "stay", now: Date.now() })), []);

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
    lines: sample
      ? [sample]
      : moment.lines.map((line) => ({ ...line, speaker: line.speaker && speakerName(line.speaker) })),
    /** Why the session has just broken off. */
    problem: endingUntil === null ? null : (ended?.error?.message ?? null),
    goodbye: state.goodbye,
    sayGoodbye: () => dispatch({ type: "goodbye", now: Date.now() }),
    stay: () => dispatch({ type: "stay", now: Date.now() }),
    applySettings: (saved: Settings) =>
      dispatch({ type: "event", event: { type: "settings", settings: saved }, now: Date.now() }),
  };
}

/**
 * Hides the window at the end of the goodbye. A button above a film is easily pressed by accident, and a window that
 * is gone at once tells nobody how to get it back. Returns what begins the time again.
 */
export function useGoodbye(goodbye: boolean, stay: () => void) {
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  async function hide() {
    try {
      await ipc.hideOverlay();
    } catch (error) {
      console.error("The overlay could not be hidden.", error);
    }
    // The window shows subtitles when it comes back. If it could not go, it does so at once.
    stay();
  }

  function wait() {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => void hide(), GOODBYE_MS);
  }

  const begin = useEffectEvent(wait);
  useEffect(() => {
    if (!goodbye) return;
    begin();
    tellGoodbye(true);
    return () => {
      clearTimeout(timer.current);
      tellGoodbye(false);
    };
  }, [goodbye]);

  return wait;
}

/** The window names the shortcut as the way back. Until it is gone, the shortcut would otherwise do the opposite. */
function tellGoodbye(goodbye: boolean) {
  ipc.setOverlayGoodbye(goodbye).catch((error: unknown) => {
    console.error("The shortcut could not learn that the overlay is about to go.", error);
  });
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
