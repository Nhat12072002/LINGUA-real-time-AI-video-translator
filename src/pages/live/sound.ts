import { useEffect, useState } from "react";
import { onLevels } from "@/lib/events";

/**
 * What reaches LINGUA right now. `silent`: Windows sends sound data, but nothing plays. `lost`: not even that arrives.
 */
export type Sound = "waiting" | "playing" | "silent" | "lost";

/** About -60 dB. The noise of a paused player stays below. */
const AUDIBLE = 0.001;
/** A pause between two scenes is no news. */
const SILENT_MS = 6000;
/** Without a message for so long something is wrong, because even silence sends 20 per second. */
const LOST_MS = 4000;

/** Follows the meter of a running session. Renders only when the answer changes. */
export function useSound(listening: boolean): Sound {
  const [sound, setSound] = useState<Sound>("waiting");

  useEffect(() => {
    if (!listening) return;
    let lastMessage = Date.now();
    let lastSound = lastMessage;
    const stop = onLevels(({ peak }) => {
      lastMessage = Date.now();
      if (peak < AUDIBLE) return;
      lastSound = lastMessage;
      setSound("playing");
    });
    const timer = setInterval(() => {
      const now = Date.now();
      if (now - lastMessage > LOST_MS) setSound("lost");
      else if (now - lastSound > SILENT_MS) setSound("silent");
    }, 500);
    return () => {
      stop();
      clearInterval(timer);
      setSound("waiting");
    };
  }, [listening]);

  return sound;
}
