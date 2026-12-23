import { type KeyboardEvent, useState } from "react";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Panel } from "@/components/ui/panel";
import { cn } from "@/lib/cn";
import { formatDuration, formatLatency, formatNumber } from "@/lib/format";
import type { AppError, DailyUsage, UsageStatistics } from "@/types";

/** With fewer days there is no course to see, only a few lonely bars. */
const DAYS_FOR_A_CHART = 3;

interface UsageProps {
  statistics: UsageStatistics | undefined;
  error: AppError | null;
  onRetry: () => void;
}

/** What the history adds up to. Before the first translated line there is nothing to count, and nothing is shown. */
export function Usage({ statistics, error, onRetry }: UsageProps) {
  if (error) return <ErrorNotice error={error} onRetry={onRetry} />;
  if (!statistics || statistics.lines === 0) return null;
  const { sessions, listeningMs, lines, voicedLines, averageSubtitleDelayMs, daily } = statistics;
  const figures = [
    { name: "Translated", value: formatDuration(listeningMs) },
    { name: sessions === 1 ? "Session" : "Sessions", value: formatNumber(sessions) },
    { name: lines === 1 ? "Line" : "Lines", value: formatNumber(lines) },
    ...(voicedLines > 0 ? [{ name: "Spoken aloud", value: formatNumber(voicedLines) }] : []),
    ...(averageSubtitleDelayMs === null ? [] : [{ name: "Until the subtitle", value: formatLatency(averageSubtitleDelayMs) }]),
  ];
  const usedDays = daily.filter((day) => day.listeningMs > 0).length;
  return (
    <Panel title="Your translations" description="Counted from the sessions in your history.">
      <dl className="flex flex-wrap gap-x-9 gap-y-4">
        {figures.map(({ name, value }) => (
          <div key={name} className="flex flex-col-reverse">
            <dt className="text-ink-2 text-xs">{name}</dt>
            <dd className="font-semibold text-xl tracking-tight">{value}</dd>
          </div>
        ))}
      </dl>
      {usedDays >= DAYS_FOR_A_CHART && <DailyChart days={daily} />}
    </Panel>
  );
}

const weekday = new Intl.DateTimeFormat("en", { weekday: "short", month: "short", day: "numeric" });
/** Midnight here, not in Greenwich. */
const nameOf = ({ date }: DailyUsage) => weekday.format(new Date(`${date}T00:00`));

const describe = (day: DailyUsage) => (day.listeningMs > 0 ? formatDuration(day.listeningMs) : "Nothing translated");

/** One bar for each day. The day under the mouse, or the one chosen with the arrow keys, is written above. */
function DailyChart({ days }: { days: readonly DailyUsage[] }) {
  const [selected, setSelected] = useState<number | null>(null);
  const longest = Math.max(...days.map((day) => day.listeningMs));
  const best = days.findIndex((day) => day.listeningMs === longest);
  const shown = days[selected ?? best];

  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    // With Alt the same keys go back and forward between pages.
    if (step === undefined || event.altKey) return;
    event.preventDefault();
    setSelected(Math.min(days.length - 1, Math.max(0, (selected ?? best) + step)));
  }

  return (
    <figure className="mt-6">
      <figcaption className="flex items-baseline justify-between gap-4 text-xs">
        <span className="text-ink-2">Time per day, last {days.length} days</span>
        {shown && (
          <span aria-live="polite" className="truncate">
            <span className="font-medium">{describe(shown)}</span>
            <span className="text-ink-2">
              {" "}
              · {nameOf(shown)}
              {selected === null && ", the longest day"}
            </span>
          </span>
        )}
      </figcaption>
      <div
        role="group"
        tabIndex={0}
        aria-label="Time per day. The arrow keys go from day to day"
        onKeyDown={onKeyDown}
        onBlur={() => setSelected(null)}
        onPointerLeave={() => setSelected(null)}
        className="mt-3 flex h-24 items-end rounded-sm border-line border-b"
      >
        {days.map((day, index) => (
          <div
            key={day.date}
            aria-hidden
            onPointerEnter={() => setSelected(index)}
            // The background marks a chosen day that has no bar.
            className={cn("flex h-full min-w-0 flex-1 items-end justify-center rounded-t-sm", selected === index && "bg-ink/5")}
          >
            <div
              className={cn(
                "w-full max-w-6 rounded-t-[4px] transition-[background-color,opacity] duration-150",
                (selected ?? best) === index ? "bg-accent" : "bg-accent-solid",
                selected !== null && selected !== index && "opacity-60",
              )}
              // A day with a few seconds is still a day with a translation.
              style={{ height: day.listeningMs > 0 ? `max(3px, ${(day.listeningMs / longest) * 100}%)` : 0 }}
            />
          </div>
        ))}
      </div>
      <div aria-hidden className="mt-1.5 flex justify-between text-2xs text-ink-3">
        <span>{days[0] && nameOf(days[0])}</span>
        <span>Today</span>
      </div>
    </figure>
  );
}
