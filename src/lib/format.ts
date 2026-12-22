/** Turns numbers of the backend into text for people. */

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const pad = (value: number) => String(value).padStart(2, "0");

/** A length of time in words: "45 s", "12 min", "1 h 5 min". */
export function formatDuration(ms: number): string {
  const total = Math.max(0, ms);
  if (total < MINUTE) return `${Math.floor(total / SECOND)} s`;
  const minutes = Math.floor(total / MINUTE);
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return `${minutes} min`;
  return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
}

/** A position in a session: "0:07", "12:34", "1:02:03". */
export function formatClock(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / SECOND);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds % 60)}` : `${minutes}:${pad(seconds % 60)}`;
}

/** Download sizes as shops and web pages show them: 1 MB is 1000 KB. */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = Math.max(0, bytes);
  let unit = 0;
  while (unit < units.length - 1 && value >= 999.5) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toFixed(unit > 1 && value < 9.95 ? 1 : 0)} ${units[unit]}`;
}

export const formatSpeed = (bytesPerSecond: number) => `${formatBytes(bytesPerSecond)}/s`;

/** A measured delay: "85 ms", "1.4 s". A missing measurement is a dash, never a zero. */
export function formatLatency(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "–";
  if (ms < 999.5) return `${Math.round(ms)} ms`;
  return `${(ms / SECOND).toFixed(ms < 9950 ? 1 : 0)} s`;
}

const startOfDay = (time: number) => new Date(time).setHours(0, 0, 0, 0);
const time = new Intl.DateTimeFormat("en", { hour: "numeric", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat("en", { weekday: "long" });
const shortDate = new Intl.DateTimeFormat("en", { month: "short", day: "numeric" });
const longDate = new Intl.DateTimeFormat("en", { month: "short", day: "numeric", year: "numeric" });
const number = new Intl.NumberFormat("en");

export const formatTime = (at: number) => time.format(at);
export const formatNumber = (value: number) => number.format(value);

/** When something happened: "Just now", "12 min ago", "Today, 9:05 AM", "Yesterday, …", "Monday, …", "Dec 3". */
export function formatRelativeDate(at: number, now = Date.now()): string {
  const age = now - at;
  if (age >= 0 && age < MINUTE) return "Just now";
  if (age >= 0 && age < HOUR) return `${Math.floor(age / MINUTE)} min ago`;
  // Rounded, because a day with a clock change has 23 or 25 hours.
  const days = Math.round((startOfDay(now) - startOfDay(at)) / DAY);
  if (days === 0) return `Today, ${formatTime(at)}`;
  if (days === 1) return `Yesterday, ${formatTime(at)}`;
  if (days > 1 && days < 7) return `${weekday.format(at)}, ${formatTime(at)}`;
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return (sameYear ? shortDate : longDate).format(at);
}

/** The English name of a language. A code that LINGUA does not know is shown as it is. */
export function formatLanguage(code: string, languages: readonly { code: string; name: string }[]): string {
  return languages.find((language) => language.code === code)?.name ?? code;
}
