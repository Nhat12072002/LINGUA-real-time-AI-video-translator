import { Captions } from "lucide-react";
import { useMemo, useState } from "react";
import { EmptyState } from "@/components/ui/empty-state";
import { Skeleton } from "@/components/ui/progress";
import { t } from "@/i18n";
import type { SpeakerProfile, TranscriptSegment } from "@/types";
import { useCreateControls } from "./controls";
import type { TranscriptOptions } from "./live-transcript";
import { createSearch } from "./search";
import { TranscriptLine } from "./transcript-line";
import { TranscriptList } from "./transcript-list";

export interface StoredTranscriptProps extends TranscriptOptions {
  /** In the order of the dialogue. May be a part of the session, for example the lines of one speaker. */
  segments: readonly TranscriptSegment[];
  speakers: readonly SpeakerProfile[];
  /** A line after a change, as it was saved. */
  onChange: (line: TranscriptSegment) => void;
  /** A speaker that the user has added. */
  onSpeaker: (speaker: SpeakerProfile) => void;
}

/** The dialogue of a stored session. `useStoredSession` provides everything it needs. */
export function StoredTranscript(props: StoredTranscriptProps) {
  // Another session starts with a fresh list.
  return <StoredList key={props.segments[0]?.sessionId} {...props} />;
}

function StoredList({
  ref,
  segments,
  speakers,
  onChange,
  onSpeaker,
  density = "compact",
  search,
  empty,
  onActiveChange,
}: StoredTranscriptProps) {
  const [ownSearch] = useState(createSearch);
  const controls = useCreateControls(search ?? ownSearch, { onChange, onSpeaker });
  // Stays the same list when only the content of a line has changed.
  const key = segments.map((line) => line.id).join();
  const ids = useMemo(() => segments.map((line) => line.id), [key]);

  return (
    <TranscriptList
      ref={ref}
      controls={controls}
      ids={ids}
      searched={segments}
      speakers={speakers}
      density={density}
      live={false}
      empty={
        empty ?? (
          <EmptyState
            icon={Captions}
            title={t("No lines in this session")}
            description={t("Nobody spoke while LINGUA was listening.")}
          />
        )
      }
      onActiveChange={onActiveChange}
      renderLine={(_, index, tabbable) => {
        const line = segments[index];
        return (
          line && (
            <TranscriptLine
              line={line}
              speakers={speakers}
              density={density}
              showLanguage={line.sourceLanguage !== segments[index - 1]?.sourceLanguage}
              tabbable={tabbable}
              position={index + 1}
              total={segments.length}
            />
          )
        );
      }}
    />
  );
}

const WIDTHS = ["w-3/5", "w-4/5", "w-2/5", "w-3/4", "w-1/2", "w-2/3"];

/** Takes the place of a transcript that is loading. Appears only when that takes a moment. */
export function TranscriptSkeleton() {
  return (
    <div
      role="status"
      aria-label={t("Loading the transcript")}
      className="fade-in-0 flex animate-in flex-col gap-5 fill-mode-both px-4 pt-4 delay-200 duration-200"
    >
      {WIDTHS.map((width) => (
        <div key={width} className="flex gap-6">
          <Skeleton className="h-3 w-24 shrink-0" />
          <div className="flex flex-1 flex-col gap-2">
            <Skeleton className={`h-2.5 ${width}`} />
            <Skeleton className={`h-3.5 ${width}`} />
          </div>
        </div>
      ))}
    </div>
  );
}
