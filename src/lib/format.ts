/** Turns numbers and names of the backend into text for people, in the language of LINGUA. */
import { interfaceLanguage, msg, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import type { Session, SpeakerProfile } from "@/types";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const pad = (value: number) => String(value).padStart(2, "0");

/** Formats are expensive to make. Each is made once for a language. */
function perLanguage<T>(make: (language: string) => T): () => T {
  const made = new Map<string, T>();
  return () => {
    const language = interfaceLanguage();
    const format = made.get(language) ?? make(language);
    made.set(language, format);
    return format;
  };
}

const number = perLanguage((language) => new Intl.NumberFormat(language));
/** One digit after the point: "1.4", or "1,4" in most languages. */
const tenths = perLanguage(
  (language) => new Intl.NumberFormat(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
);
const time = perLanguage((language) => new Intl.DateTimeFormat(language, { hour: "numeric", minute: "2-digit" }));
const weekday = perLanguage((language) => new Intl.DateTimeFormat(language, { weekday: "long" }));
const shortDate = perLanguage((language) => new Intl.DateTimeFormat(language, { month: "short", day: "numeric" }));
const longDate = perLanguage(
  (language) => new Intl.DateTimeFormat(language, { month: "short", day: "numeric", year: "numeric" }),
);
const dayOfWeek = perLanguage(
  (language) => new Intl.DateTimeFormat(language, { weekday: "short", month: "short", day: "numeric" }),
);

/** A length of time in words: "45 s", "12 min", "1 h 5 min". */
export function formatDuration(ms: number): string {
  const total = Math.max(0, ms);
  if (total < MINUTE) return t("{seconds} s", { seconds: Math.floor(total / SECOND) });
  const minutes = Math.floor(total / MINUTE);
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return t("{minutes} min", { minutes });
  return minutes % 60 === 0 ? t("{hours} h", { hours }) : t("{hours} h {minutes} min", { hours, minutes: minutes % 60 });
}

/** A position in a session: "0:07", "12:34", "1:02:03". */
export function formatClock(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / SECOND);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds % 60)}` : `${minutes}:${pad(seconds % 60)}`;
}

const UNITS = [msg("{size} B"), msg("{size} KB"), msg("{size} MB"), msg("{size} GB"), msg("{size} TB")] as const;

/** Download sizes as shops and web pages show them: 1 MB is 1000 KB. */
export function formatBytes(bytes: number): string {
  let value = Math.max(0, bytes);
  let unit = 0;
  while (unit < UNITS.length - 1 && value >= 999.5) {
    value /= 1000;
    unit += 1;
  }
  const size = unit > 1 && value < 9.95 ? tenths().format(value) : String(Math.round(value));
  return tr(UNITS[unit] ?? UNITS[0], { size });
}

export const formatSpeed = (bytesPerSecond: number) => t("{size}/s", { size: formatBytes(bytesPerSecond) });

/** A measured delay: "85 ms", "1.4 s". A missing measurement is a dash, never a zero. */
export function formatLatency(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "–";
  if (ms < 999.5) return t("{milliseconds} ms", { milliseconds: Math.round(ms) });
  return t("{seconds} s", { seconds: ms < 9950 ? tenths().format(ms / SECOND) : Math.round(ms / SECOND) });
}

const startOfDay = (time: number) => new Date(time).setHours(0, 0, 0, 0);

export const formatTime = (at: number) => time().format(at);
export const formatNumber = (value: number) => number().format(value);

/** Some languages write "monday". At the beginning of a line it is "Monday". */
const capital = (text: string) => text.charAt(0).toLocaleUpperCase(interfaceLanguage()) + text.slice(1);

/** A day of the last weeks: "Fri, Mar 13". */
export const formatDay = (at: number) => capital(dayOfWeek().format(at));

/** When something happened: "Just now", "12 min ago", "Today, 9:05 AM", "Yesterday, …", "Monday, …", "Dec 3". */
export function formatRelativeDate(at: number, now = Date.now()): string {
  const age = now - at;
  if (age >= 0 && age < MINUTE) return t("Just now");
  if (age >= 0 && age < HOUR) return t("{minutes} min ago", { minutes: Math.floor(age / MINUTE) });
  // Rounded, because a day with a clock change has 23 or 25 hours.
  const days = Math.round((startOfDay(now) - startOfDay(at)) / DAY);
  if (days === 0) return t("Today, {time}", { time: formatTime(at) });
  if (days === 1) return t("Yesterday, {time}", { time: formatTime(at) });
  if (days > 1 && days < 7) return capital(t("{weekday}, {time}", { weekday: weekday().format(at), time: formatTime(at) }));
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return (sameYear ? shortDate() : longDate()).format(at);
}

/** The name of a language, which is in the language of LINGUA already. A code that LINGUA does not know is shown as it is. */
export function formatLanguage(code: string, languages: readonly { code: string; name: string }[]): string {
  return languages.find((language) => language.code === code)?.name ?? code;
}

/** The name that the user has given to somebody, or a number. */
export const speakerName = (speaker: Pick<SpeakerProfile, "name" | "number">) =>
  speaker.name?.trim() || t("Speaker {number}", { number: speaker.number });

/** Until its first words become the title, a session has the name of what it listens to: "All applications". */
export const titleOf = ({ title, captureLabel }: Pick<Session, "title" | "captureLabel">) =>
  title === captureLabel ? fromBackend(title) : title;
