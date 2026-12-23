import { AudioLines, Square } from "lucide-react";
import { SessionClock } from "@/components/session-clock";
import { StatusDot } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { Waveform } from "@/components/waveform";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { useLanguage, useLine } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { MainCard } from "./main-card";

/** Takes the place of the start while LINGUA listens. */
export function RunningCard() {
  const { status, running, starting, stopping, stop } = useSession();
  const source = useLanguage(useSettings((settings) => settings.recognition.sourceLanguage) ?? status.detectedLanguage);
  const target = useLanguage(useSettings((settings) => settings.translation.targetLanguage));
  const languages = `${source?.name ?? "Any language"} to ${target?.name ?? "your language"}`;
  return (
    <MainCard
      label="Running translation"
      title={
        <>
          {running ? <StatusDot tone="teal" pulse /> : <Spinner className="text-ink-2" />}
          {running ? "LINGUA is translating" : starting ? "Starting" : "Stopping"}
          {running && <SessionClock className="font-normal text-ink-2 text-lg" />}
        </>
      }
      text={starting ? (status.detail ?? "One moment") : `${status.capture?.label ?? "This computer"} · ${languages}`}
      actions={
        <>
          <Button size="lg" icon={starting ? undefined : Square} disabled={stopping} onClick={() => void stop()}>
            {starting ? "Cancel" : "Stop"}
          </Button>
          <Button variant="primary" size="lg" icon={AudioLines} onClick={() => navigate({ page: "live" })}>
            Open Live Translator
          </Button>
        </>
      }
    >
      {running && (
        <div className="grid min-h-16 grid-cols-2 items-center gap-6">
          <LatestLine />
          <Waveform className="h-14" />
        </div>
      )}
    </MainCard>
  );
}

/** What was said last. It changes with every line, so only this part renders. */
function LatestLine() {
  const id = useBackend((backend) => backend.lineIds.at(-1) ?? "");
  const line = useLine(id);
  if (!line) return <p className="text-pretty text-ink-2">Nobody has spoken yet. Play a video in which people talk.</p>;
  const { originalText, translatedText, sourceLanguage, targetLanguage } = line;
  return (
    <div className="min-w-0 select-text">
      {translatedText && (
        <p lang={targetLanguage} dir="auto" className="line-clamp-2 text-md">
          {translatedText}
        </p>
      )}
      <p lang={sourceLanguage ?? undefined} dir="auto" className={cn("truncate", translatedText ? "text-ink-2" : "text-md")}>
        {originalText}
      </p>
    </div>
  );
}
