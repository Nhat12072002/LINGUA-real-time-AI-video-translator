import { AudioLines, Captions, Download, History, type LucideIcon, VolumeX } from "lucide-react";
import type { Ref } from "react";
import { ExportDialog } from "@/components/transcript/export-dialog";
import { LiveTranscript } from "@/components/transcript/live-transcript";
import { useTranscriptSearch } from "@/components/transcript/search";
import type { TranscriptHandle } from "@/components/transcript/transcript-list";
import { TranscriptSearch } from "@/components/transcript/transcript-search";
import { Button, IconButton } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import type { Sound } from "./sound";

/** The transcript of the running session or of the last one, with search and export. */
export function Dialogue({ sound, transcript }: { sound: Sound; transcript: Ref<TranscriptHandle> }) {
  const search = useTranscriptSearch();
  const { active } = useSession();
  const sessionId = useBackend((backend) => (backend.lineIds.length > 0 ? backend.lineSession : null));
  const isStored = useSettings((settings) => settings.privacy.saveHistory);
  return (
    <Panel padded={false} className="min-h-0 flex-1" contentClassName="flex min-h-0 flex-col">
      {sessionId && (
        <header className="flex h-12 shrink-0 items-center gap-2 border-line border-b pr-2 pl-5">
          <h2 className="mr-auto min-w-0 truncate font-semibold text-md">
            {active ? t("Transcript") : t("Last session")}
          </h2>
          <TranscriptSearch search={search} className="max-w-84 flex-1" />
          {!active && isStored && (
            <IconButton
              icon={History}
              label={t("Open in the history")}
              onClick={() => navigate({ page: "history", sessionId })}
            />
          )}
          <ExportDialog
            sessionId={sessionId}
            trigger={
              <Button variant="ghost" icon={Download} className="px-2.5">
                {t("Export")}
              </Button>
            }
          />
        </header>
      )}
      <div className="min-h-0 flex-1">
        <LiveTranscript ref={transcript} search={search} empty={<Nothing sound={sound} />} />
      </div>
    </Panel>
  );
}

function useReason(sound: Sound): { icon: LucideIcon; title: string; description: string } {
  const { status, running, starting } = useSession();
  if (starting) {
    return { icon: AudioLines, title: t("One moment"), description: t("You can get your video ready meanwhile.") };
  }
  if (running && sound === "silent") {
    const isMicrophone = status.capture?.source.type === "microphone";
    return {
      icon: VolumeX,
      title: t("No sound yet"),
      description: isMicrophone
        ? t("Say something. If nothing happens, check the microphone in the sound settings of Windows.")
        : t(
            "Play a video or a podcast, or join a call. If something plays already, check that it is not muted and that LINGUA listens to the right source.",
          ),
    };
  }
  if (running) {
    return {
      icon: AudioLines,
      title: t("Waiting for speech"),
      description: t("The dialogue appears here as soon as somebody speaks."),
    };
  }
  return {
    icon: Captions,
    title: t("Nothing translated yet"),
    description: t(
      "Start, then play a video or a podcast, or join a call, in any program. The dialogue appears here, and as subtitles above the video.",
    ),
  };
}

const Nothing = ({ sound }: { sound: Sound }) => <EmptyState {...useReason(sound)} />;
