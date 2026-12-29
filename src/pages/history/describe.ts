/** Turns the facts of a session into words. */
import { useCallback } from "react";
import { interfaceLanguage, plural, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatLanguage, formatRelativeDate, formatTime } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { Session } from "@/types";

const DAY = 24 * 60 * 60 * 1000;

const dateFormats = (language: string) => ({
  language,
  month: new Intl.DateTimeFormat(language, { month: "long", year: "numeric" }),
  full: new Intl.DateTimeFormat(language, {
    weekday: "short",
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  }),
});
/** Expensive to make, so they are made again only for another language. */
let formats = dateFormats("en");

function formatDate(at: number, kind: "month" | "full"): string {
  const language = interfaceLanguage();
  if (formats.language !== language) formats = dateFormats(language);
  const text = formats[kind].format(at);
  // Some languages write "december". At the beginning of a line it is "December".
  return text.charAt(0).toLocaleUpperCase(language) + text.slice(1);
}

const startOfDay = (time: number) => new Date(time).setHours(0, 0, 0, 0);
/** Rounded, because a day with a clock change has 23 or 25 hours. */
const daysAgo = (at: number, now: number) => Math.round((startOfDay(now) - startOfDay(at)) / DAY);

/** The heading of a session in the list: "Today", "Yesterday", "Last 7 days", "December 2026". */
export function periodOf(startedAt: number, now: number): string {
  const days = daysAgo(startedAt, now);
  if (days <= 0) return t("Today");
  if (days === 1) return t("Yesterday");
  return days < 7 ? t("Last 7 days") : formatDate(startedAt, "month");
}

/** What the heading above the session does not say yet. */
export const startOf = (startedAt: number, now: number): string =>
  daysAgo(startedAt, now) <= 1 ? formatTime(startedAt) : formatRelativeDate(startedAt, now);

export const fullStart = (startedAt: number) => formatDate(startedAt, "full");

export const lineCount = (count: number) => plural(count, "{count} line", "{count} lines");
export const wordCount = (count: number) => plural(count, "{count} word", "{count} words");

/** Until its first words become the title, a session has the name of what it listens to: "All applications". */
export const titleOf = ({ title, captureLabel }: Session) => (title === captureLabel ? fromBackend(title) : title);

/** "Japanese → Vietnamese". */
export function useLanguagesOf(): (session: Session) => string {
  const languages = useBackend((backend) => backend.languages);
  return useCallback(
    ({ sourceLanguage, targetLanguage }) => {
      const source = sourceLanguage === null ? t("Auto detect") : formatLanguage(sourceLanguage, languages);
      return `${source} → ${formatLanguage(targetLanguage, languages)}`;
    },
    [languages],
  );
}
