/** Turns the facts of a session into words. */
import { useCallback } from "react";
import { formatLanguage, formatNumber, formatRelativeDate, formatTime } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { Session } from "@/types";

const DAY = 24 * 60 * 60 * 1000;
const month = new Intl.DateTimeFormat("en", { month: "long", year: "numeric" });
const fullDate = new Intl.DateTimeFormat("en", {
  weekday: "short",
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const startOfDay = (time: number) => new Date(time).setHours(0, 0, 0, 0);

/** The heading of a session in the list: "Today", "Yesterday", "Last 7 days", "December 2026". */
export function periodOf(startedAt: number, now: number): string {
  // Rounded, because a day with a clock change has 23 or 25 hours.
  const days = Math.round((startOfDay(now) - startOfDay(startedAt)) / DAY);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  return days < 7 ? "Last 7 days" : month.format(startedAt);
}

/** What the heading above the session does not say yet. */
export function startOf(startedAt: number, now: number): string {
  const period = periodOf(startedAt, now);
  return period === "Today" || period === "Yesterday" ? formatTime(startedAt) : formatRelativeDate(startedAt, now);
}

export const fullStart = (startedAt: number) => fullDate.format(startedAt);

export const lineCount = (count: number) => (count === 1 ? "1 line" : `${formatNumber(count)} lines`);
export const wordCount = (count: number) => (count === 1 ? "1 word" : `${formatNumber(count)} words`);
export const sessionCount = (count: number) => (count === 1 ? "1 session" : `${formatNumber(count)} sessions`);

/** "Japanese → Vietnamese". */
export function useLanguagesOf(): (session: Session) => string {
  const languages = useBackend((backend) => backend.languages);
  return useCallback(
    ({ sourceLanguage, targetLanguage }) => {
      const source = sourceLanguage === null ? "Auto detect" : formatLanguage(sourceLanguage, languages);
      return `${source} → ${formatLanguage(targetLanguage, languages)}`;
    },
    [languages],
  );
}
