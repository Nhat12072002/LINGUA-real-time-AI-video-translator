import { AudioLines, Square } from "lucide-react";
import { SessionClock } from "@/components/session-clock";
import { StatusDot } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { Waveform } from "@/components/waveform";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { inSentence } from "@/i18n/names";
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
  const code = useSettings((settings) => settings.translation.targetLanguage);
  const target = useLanguage(code)?.name ?? code;
  const languages = t("{source} to {target}", {
    source: source?.name ?? t("Any language"),
    target: inSentence(target),
  });
  const paused = running && status.offline;
  const title = paused
    ? t("Waiting for the internet")
    : running
      ? t("LINGUA is translating")
      : starting
        ? t("Starting")
        : t("Stopping");
  const text = paused
    ? t("Your online services are paused. They go on by themselves when the connection is back.")
    : starting
      ? (fromBackend(status.detail) ?? t("One moment"))
      : `${fromBackend(status.capture?.label) ?? t("This computer")} · ${languages}`;
  return (
    <MainCard
      label={t("Running translation")}
      title={
        <>
          {running ? <StatusDot tone={paused ? "warning" : "teal"} active={!paused} /> : <Spinner className="text-ink-2" />}
          {title}
          {running && <SessionClock className="font-normal text-ink-2 text-lg" />}
        </>
      }
      text={text}
      actions={
        <>
          <Button size="lg" icon={starting ? undefined : Square} disabled={stopping} onClick={() => void stop()}>
            {starting ? t("Cancel") : t("Stop")}
          </Button>
          <Button variant="primary" size="lg" icon={AudioLines} onClick={() => navigate({ page: "live" })}>
            {t("Open Live Translator")}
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
  if (!line) {
    return <p className="text-pretty text-ink-2">{t("Nobody has spoken yet. Play a video in which people talk.")}</p>;
  }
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
