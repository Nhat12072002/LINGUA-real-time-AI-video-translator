import { useCallback, useEffect, useRef } from "react";
import { onAppEvent } from "@/lib/events";
import { ipc } from "@/lib/ipc";
import { type AsyncData, useAsync } from "@/lib/useAsync";
import type { AppEvent, SessionDetail, SpeakerProfile, TranscriptSegment } from "@/types";

export interface StoredSession extends AsyncData<SessionDetail> {
  /** Takes over a line that the backend has saved. An older version of a line is ignored. */
  onChange: (line: TranscriptSegment) => void;
  onSpeaker: (speaker: SpeakerProfile) => void;
}

function withLine(detail: SessionDetail, line: TranscriptSegment): SessionDetail {
  const { segments } = detail;
  const index = segments.findLastIndex((known) => known.id === line.id);
  const known = segments[index];
  if (known) return known.revision >= line.revision ? detail : { ...detail, segments: segments.with(index, line) };
  const position = segments.findLastIndex((other) => other.sequence < line.sequence) + 1;
  return { ...detail, segments: segments.toSpliced(position, 0, line) };
}

function withSpeaker(detail: SessionDetail, speaker: SpeakerProfile): SessionDetail {
  const others = detail.speakers.filter((known) => known.id !== speaker.id);
  return { ...detail, speakers: [...others, speaker].sort((a, b) => a.number - b.number) };
}

/** The changes of one session among everything that the backend reports. */
function concerns(event: AppEvent, sessionId: string): boolean {
  if (event.type === "segment") return event.segment.sessionId === sessionId;
  if (event.type === "speakers") return event.speakers[0]?.sessionId === sessionId;
  return event.type === "segment_removed";
}

/**
 * A running session reports the speakers that it still knows. After hundreds of them it has forgotten those
 * who were silent for longest, and their lines keep them here.
 */
function withSpeakers(detail: SessionDetail, known: SpeakerProfile[]): SessionDetail {
  const reported = new Set(known.map((speaker) => speaker.id));
  const needed = new Set(detail.segments.map((line) => line.speakerId));
  const forgotten = detail.speakers.filter((speaker) => !reported.has(speaker.id) && needed.has(speaker.id));
  if (forgotten.length === 0) return { ...detail, speakers: known };
  return { ...detail, speakers: [...forgotten, ...known].sort((a, b) => a.number - b.number) };
}

function withEvent(detail: SessionDetail, event: AppEvent): SessionDetail {
  if (event.type === "segment") return withLine(detail, event.segment);
  if (event.type === "speakers") return withSpeakers(detail, event.speakers);
  if (event.type !== "segment_removed") return detail;
  return { ...detail, segments: detail.segments.filter((line) => line.id !== event.segmentId) };
}

/**
 * Loads a session with its lines and keeps them up to date. The answers of the commands come in through
 * `onChange` and `onSpeaker`. The events count as well, because the user can open a session that is still running.
 */
export function useStoredSession(id: string): StoredSession {
  /** What changes before the answer arrives. `null` when none is awaited. */
  const early = useRef<AppEvent[] | null>(null);

  const stored = useAsync(async () => {
    const events: AppEvent[] = [];
    early.current = events;
    try {
      const detail = await ipc.getSession(id);
      return events.reduce(withEvent, detail);
    } finally {
      // Another request may have started meanwhile, and it collects its own events.
      if (early.current === events) early.current = null;
    }
  }, [id]);
  const { setData } = stored;

  const receive = useCallback(
    (event: AppEvent) => {
      early.current?.push(event);
      setData((detail) => detail && withEvent(detail, event));
    },
    [setData],
  );
  useEffect(() => onAppEvent((event) => concerns(event, id) && receive(event)), [id, receive]);

  const onChange = useCallback((segment: TranscriptSegment) => receive({ type: "segment", segment }), [receive]);
  const onSpeaker = useCallback(
    (speaker: SpeakerProfile) => setData((detail) => detail && withSpeaker(detail, speaker)),
    [setData],
  );
  return { ...stored, onChange, onSpeaker };
}
