/** The transcript in both densities, on lines in every state, a long session and a running one. */
import { Download, Plus } from "lucide-react";
import { useState } from "react";
import { GlossaryDialog } from "@/components/glossary/glossary-dialog";
import { ExportDialog } from "@/components/transcript/export-dialog";
import { LiveTranscript } from "@/components/transcript/live-transcript";
import { useTranscriptSearch } from "@/components/transcript/search";
import { StoredTranscript, TranscriptSkeleton } from "@/components/transcript/stored-transcript";
import { TranscriptSearch } from "@/components/transcript/transcript-search";
import { useStoredSession } from "@/components/transcript/useStoredSession";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { startSession, stopSession } from "@/stores/session";

const VIEWS = [
  { value: "live", label: "Live" },
  { value: "session-2", label: "States" },
  { value: "session-5", label: "Long" },
  { value: "empty", label: "Empty" },
];
const DENSITIES = [
  { value: "comfortable" as const, label: "Comfortable" },
  { value: "compact" as const, label: "Compact" },
];

export function TranscriptGallery() {
  const [view, setView] = useState("live");
  const [density, setDensity] = useState<"comfortable" | "compact">("comfortable");
  const [adding, setAdding] = useState(false);
  const search = useTranscriptSearch();
  return (
    <div className="flex h-full flex-col">
      <div className="flex flex-wrap items-center gap-3 border-line border-b px-6 py-3">
        <SegmentedControl label="View" size="sm" value={view} options={VIEWS} onChange={setView} />
        <SegmentedControl label="Density" size="sm" value={density} options={DENSITIES} onChange={setDensity} />
        <Button size="sm" onClick={() => void stopSession().then(startSession)}>
          New session
        </Button>
        <Button size="sm" icon={Plus} onClick={() => setAdding(true)}>
          Add entry
        </Button>
        <ExportDialog
          sessionId="session-1"
          trigger={
            <Button size="sm" icon={Download}>
              Export
            </Button>
          }
        />
        <TranscriptSearch search={search} className="w-80" />
      </div>
      <div className="min-h-0 flex-1 px-4">
        {view === "live" ? (
          <LiveTranscript density={density} search={search} />
        ) : view === "empty" ? (
          <StoredTranscript segments={[]} speakers={[]} onChange={() => {}} onSpeaker={() => {}} />
        ) : (
          <Stored key={view} id={view} density={density} search={search} />
        )}
      </div>
      <GlossaryDialog open={adding} onOpenChange={setAdding} />
    </div>
  );
}

interface StoredProps {
  id: string;
  density: "comfortable" | "compact";
  search: ReturnType<typeof useTranscriptSearch>;
}

function Stored({ id, density, search }: StoredProps) {
  const { data, error, reload, onChange, onSpeaker } = useStoredSession(id);
  if (error) return <ErrorNotice error={error} onRetry={reload} />;
  if (!data) return <TranscriptSkeleton />;
  const { segments, speakers } = data;
  return <StoredTranscript {...{ segments, speakers, onChange, onSpeaker, density, search }} />;
}
