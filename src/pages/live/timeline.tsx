import { memo, type MouseEvent, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { speakerColor } from "@/components/avatar";
import { hasFailed, isBeingTranslated, isOriginalOnly, isSpeaking } from "@/components/transcript/line";
import { LineMarks, TranslationState } from "@/components/transcript/line-state";
import { SpeakerName } from "@/components/transcript/speaker-name";
import { plural, t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatClock } from "@/lib/format";
import { getBackend, useBackend } from "@/stores/backend";
import { useLine, useSpeaker } from "@/stores/hooks";
import { useElapsed, useSession } from "@/stores/session";
import type { TranscriptSegment } from "@/types";

const MINUTE = 60_000;
/** What one page of the strip shows. */
const SPAN_MS = 3 * MINUTE;
/** So close to a mark counts as on it, because a short line is only a few pixels wide. */
const REACH_PX = 8;

/** A time as a part of the strip. */
const share = (ms: number) => `${(ms / SPAN_MS) * 100}%`;

/** The line that was spoken at this time, or the nearest one within reach. */
function lineAt(time: number, reach: number, ids: readonly string[]): string | null {
  const { lines } = getBackend();
  let nearest: string | null = null;
  let distance = reach;
  for (const id of ids) {
    const line = lines[id];
    if (!line) continue;
    const away = Math.max(line.startMs - time, time - line.endMs, 0);
    if (away < distance) [nearest, distance] = [id, away];
  }
  return nearest;
}

export interface TimelineProps {
  /** The user has chosen a line. */
  onGoTo: (id: string) => void;
}

/**
 * The last minutes of the dialogue at a glance: one mark for each line, in the colour of its speaker. The strip turns
 * its page once per minute. In between only the mark for the present moves, so it is calm, and a line stays where the
 * user points. The keyboard does not stop here, because the rows of the transcript offer the same.
 */
export function Timeline({ onGoTo }: TimelineProps) {
  const { running } = useSession();
  const elapsed = useElapsed();
  const spoken = useBackend(({ lineIds, lines }) => lines[lineIds.at(-1) ?? ""]?.endMs);
  const to = Math.max(SPAN_MS, Math.ceil(Math.max(elapsed, spoken ?? 0) / MINUTE) * MINUTE);
  const from = to - SPAN_MS;
  const ids = useBackend(
    useShallow(({ lineIds, lines }) => lineIds.slice(lineIds.findLastIndex((id) => (lines[id]?.endMs ?? 0) <= from) + 1)),
  );
  const [pointed, setPointed] = useState<string | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  const [page, setPage] = useState(from);
  if (page !== from) {
    // The marks have moved. A mouse that is left lying here during the film does not keep the text open.
    setPage(from);
    setPointed(null);
  }
  // Before the first line there is nothing to show. In a long pause the strip stays, although it is empty.
  if (spoken === undefined) return null;

  const point = (id: string | null) => {
    setPointed(id);
    if (id !== chosen) setChosen(null);
  };
  const choose = (id: string | null) => {
    setPointed(id);
    setChosen(id);
    if (id !== null) onGoTo(id);
  };
  const lineUnder = ({ clientX, currentTarget }: MouseEvent) => {
    const { left, width } = currentTarget.getBoundingClientRect();
    const perPixel = SPAN_MS / width;
    return lineAt(from + (clientX - left) * perPixel, REACH_PX * perPixel, ids);
  };

  const times = { start: formatClock(from), end: formatClock(to) };
  const label =
    ids.length === 0
      ? t("Timeline from {start} to {end}, no lines", times)
      : t("Timeline from {start} to {end}, {lines}", {
          ...times,
          lines: plural(ids.length, "{count} line", "{count} lines"),
        });
  return (
    // A small window has no room to spare, so there the strip lies in the gap between its neighbours.
    <div className="flex h-4 shrink-0 items-center gap-2.5 text-2xs text-ink-3 tabular-nums [@media(max-height:719px)]:-my-3 [@media(max-height:719px)]:h-3">
      <span aria-hidden className="[@media(max-height:719px)]:hidden">
        {times.start}
      </span>
      {/* Higher than it looks, so that it is easy to hit. */}
      <div className="relative h-7 min-w-0 flex-1 [@media(max-height:719px)]:h-3">
        <div
          role="img"
          aria-label={label}
          className="relative h-full overflow-hidden"
          onMouseMove={(event) => point(lineUnder(event))}
          onMouseLeave={() => point(null)}
          onClick={(event) => choose(lineUnder(event))}
        >
          <div className="absolute inset-x-0 top-1/2 h-px bg-line" />
          <div
            className="absolute inset-0 transition-transform duration-200 ease-out"
            style={{ transform: `translateX(-${share(from)})` }}
          >
            {ids.map((id) => (
              <Mark key={id} id={id} pointed={id === pointed} />
            ))}
            {running && <Present at={elapsed} />}
          </div>
        </div>
        {/* It would cover the transcript, where the user looks after choosing a line. */}
        {pointed !== null && pointed !== chosen && <Description id={pointed} from={from} />}
      </div>
      <span aria-hidden className="[@media(max-height:719px)]:hidden">
        {times.end}
      </span>
    </div>
  );
}

type Look = "done" | "open" | "failed";

function lookOf(line: TranscriptSegment): Look {
  if (isSpeaking(line)) return "open";
  if (hasFailed(line)) return "failed";
  return isBeingTranslated(line) ? "open" : "done";
}

const LOOKS: Record<Look, string> = {
  done: "h-1.5 bg-current",
  // Only an outline, which fills when the line is complete.
  open: "h-1.5 bg-current/15 inset-ring inset-ring-current/80",
  failed: "h-0.5 bg-current",
};

/** Reads its own line, so that a change draws this mark and no other. */
const Mark = memo(function Mark({ id, pointed }: { id: string; pointed: boolean }) {
  const line = useLine(id);
  const speaker = useSpeaker(line?.speakerId ?? null);
  if (!line) return null;
  const look = lookOf(line);
  return (
    <span
      data-look={look}
      className={cn(
        "absolute top-1/2 min-w-1 -translate-y-1/2 rounded-full ring-current/35 transition-[background-color,box-shadow] duration-150 ease-out",
        pointed && "ring-3",
        LOOKS[look],
      )}
      style={{
        left: share(line.startMs),
        // The gap keeps it apart from a line that follows at once.
        width: `calc(${share(line.endMs - line.startMs)} - 2px)`,
        color: look === "failed" ? "var(--warning)" : speaker ? speakerColor(speaker.number) : "var(--ink-3)",
      }}
    />
  );
});

/** Moves with the time while LINGUA listens, also when nobody speaks. */
function Present({ at }: { at: number }) {
  return (
    <div
      className="absolute inset-0 transition-transform duration-1000 ease-linear"
      style={{ transform: `translateX(${share(at)})` }}
    >
      <div className="absolute top-1/2 left-0 h-2.5 w-0.5 -translate-y-1/2 rounded-full bg-teal" />
    </div>
  );
}

/** What the mark under the mouse stands for. */
function Description({ id, from }: { id: string; from: number }) {
  const line = useLine(id);
  const speaker = useSpeaker(line?.speakerId ?? null);
  if (!line) return null;
  const middle = Math.min(1, Math.max(0, ((line.startMs + line.endMs) / 2 - from) / SPAN_MS));
  const main = "text-ink text-sm";
  return (
    <div
      aria-hidden
      className="pointer-events-none absolute bottom-1/2 z-10 mb-3.5 w-max max-w-80"
      // Shifted by the same part of its own width, so it stays above the mark and never reaches over an edge.
      style={{ left: `${middle * 100}%`, transform: `translateX(-${middle * 100}%)` }}
    >
      <div className="fade-in-0 flex animate-in flex-col gap-0.5 rounded-md bg-popup px-3 py-2 fill-mode-both text-ink-2 text-xs shadow-popup delay-100 duration-120">
        <div className="flex h-5 items-center gap-2">
          <time className="text-ink-3">{formatClock(line.startMs)}</time>
          {speaker && <SpeakerName speaker={speaker} />}
          <LineMarks line={line} busy={false} className="ml-auto empty:hidden" />
        </div>
        {line.originalText && (
          <p
            lang={line.sourceLanguage ?? undefined}
            dir="auto"
            data-dialogue
            className={cn("line-clamp-2", isOriginalOnly(line) && main)}
          >
            {line.originalText}
          </p>
        )}
        {line.translatedText ? (
          <p lang={line.targetLanguage} dir="auto" data-dialogue className={cn("line-clamp-2", main)}>
            {line.translatedText}
          </p>
        ) : (
          !isOriginalOnly(line) && <TranslationState line={line} busy={false} />
        )}
      </div>
    </div>
  );
}
