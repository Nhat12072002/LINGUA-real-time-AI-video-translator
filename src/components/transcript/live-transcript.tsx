import { AudioLines, Captions } from "lucide-react";
import { memo, type ReactNode, type Ref, useMemo, useState } from "react";
import { useStore } from "zustand";
import { EmptyState } from "@/components/ui/empty-state";
import { t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { useLine, useLineIds } from "@/stores/hooks";
import { lineSaved, speakerSaved } from "@/stores/session";
import type { TranscriptSegment } from "@/types";
import { type Density, useCreateControls } from "./controls";
import { createSearch, type TranscriptSearchState } from "./search";
import { TranscriptLine } from "./transcript-line";
import { type TranscriptHandle, TranscriptList } from "./transcript-list";

/** What both kinds of transcript have in common. */
export interface TranscriptOptions {
  ref?: Ref<TranscriptHandle>;
  density?: Density;
  /** From `useTranscriptSearch()`, shared with a `<TranscriptSearch/>`. */
  search?: TranscriptSearchState;
  /** Shown while there are no lines, in place of the usual text. */
  empty?: ReactNode;
  /** The row that the user has gone to, for example to show it in another place as well. */
  onActiveChange?: (id: string) => void;
}

const NO_LINES: readonly TranscriptSegment[] = [];

/** The dialogue of the running session, or of the last one. Fills its parent, which needs a height. */
export function LiveTranscript(options: TranscriptOptions) {
  // Another session starts with a fresh list.
  const session = useBackend((backend) => backend.lineSession);
  return <LiveList key={session} {...options} />;
}

function LiveList({ ref, density = "comfortable", search, empty, onActiveChange }: TranscriptOptions) {
  const [ownSearch] = useState(createSearch);
  const usedSearch = search ?? ownSearch;
  const controls = useCreateControls(usedSearch, { onChange: lineSaved, onSpeaker: speakerSaved });
  const ids = useLineIds();
  const speakers = useBackend((backend) => backend.speakers);

  const searching = useStore(usedSearch, (state) => state.query.trim() !== "");
  const lines = useBackend((backend) => (searching ? backend.lines : null));
  const searched = useMemo(() => (lines ? ids.flatMap((id) => lines[id] ?? []) : NO_LINES), [ids, lines]);

  return (
    <TranscriptList
      ref={ref}
      controls={controls}
      ids={ids}
      searched={searched}
      speakers={speakers}
      density={density}
      live
      empty={empty ?? <NothingYet />}
      onActiveChange={onActiveChange}
      renderLine={(id, index, tabbable) => (
        <LiveLine id={id} previousId={ids[index - 1]} position={index + 1} density={density} tabbable={tabbable} />
      )}
    />
  );
}

interface LiveLineProps {
  id: string;
  previousId: string | undefined;
  position: number;
  density: Density;
  tabbable: boolean;
}

/** Reads its own line, so that a change draws this row and no other. */
const LiveLine = memo(function LiveLine({ id, previousId, ...props }: LiveLineProps) {
  const line = useLine(id);
  const languageBefore = useBackend((backend) => (previousId ? backend.lines[previousId]?.sourceLanguage : undefined));
  const speakers = useBackend((backend) => backend.speakers);
  if (!line) return null;
  return (
    <TranscriptLine {...props} line={line} speakers={speakers} showLanguage={line.sourceLanguage !== languageBefore} total={-1} />
  );
});

function NothingYet() {
  const listening = useBackend((backend) => backend.status.state === "listening");
  return listening ? (
    <EmptyState
      icon={AudioLines}
      title={t("Waiting for speech")}
      description={t("The dialogue appears here as soon as somebody speaks.")}
    />
  ) : (
    <EmptyState
      icon={Captions}
      title={t("No lines yet")}
      description={t("Start translating, and the dialogue appears here while you watch.")}
    />
  );
}
