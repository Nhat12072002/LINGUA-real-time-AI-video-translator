import { Cloud, CloudOff, HardDrive, Square } from "lucide-react";
import { joinWords } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/badge";
import { Spinner } from "@/components/ui/spinner";
import { Tooltip } from "@/components/ui/tooltip";
import { SessionClock } from "@/components/session-clock";
import { LevelMeter } from "@/components/waveform";
import { rich, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useSession } from "@/stores/session";
import type { ActiveService, EngineStatus } from "@/types";

/** The names of the services that are not on this computer. */
const namesOnline = (...services: (ActiveService | null)[]) =>
  joinWords([...new Set(services.flatMap((service) => (service && !service.isLocal ? [service.name] : [])))]);

function privacyLabel(listener: string, readers: string): string {
  if (!listener && !readers) return t("Everything stays on this computer");
  if (!readers) return t("The sound goes to {listener}", { listener });
  if (!listener) return t("The text goes to {readers}", { readers });
  return t("The sound goes to {listener}, the text goes to {readers}", { listener, readers });
}

function privacySentence(listener: string, readers: string): string {
  if (!listener && !readers) return t("Everything stays on this computer.");
  if (!readers) return t("The sound goes to {listener}.", { listener });
  if (!listener) return t("The text goes to {readers}.", { readers });
  return t("The sound goes to {listener}, the text goes to {readers}.", { listener, readers });
}

/** Where the sound and the text of this session go. A sentence ends with a full stop, a label does not. */
export function describePrivacy(
  { recognition, translation, speech }: EngineStatus,
  form: "label" | "sentence" = "label",
): { cloud: boolean; text: string } {
  const listener = namesOnline(recognition);
  const readers = namesOnline(translation, speech);
  const describe = form === "label" ? privacyLabel : privacySentence;
  return { cloud: listener !== "" || readers !== "", text: describe(listener, readers) };
}

function PrivacyMark({ status }: { status: EngineStatus }) {
  const { cloud, text } = describePrivacy(status);
  const Icon = status.offline ? CloudOff : cloud ? Cloud : HardDrive;
  const label = status.offline ? t("No internet. Your online services are paused.") : text;
  return (
    <Tooltip label={label} side="bottom">
      <span role="img" tabIndex={0} aria-label={label} className="flex rounded-sm p-1 text-ink-2">
        <Icon className={status.offline ? "size-3.5 text-warning" : "size-3.5"} aria-hidden />
      </span>
    </Tooltip>
  );
}

/**
 * Always visible while LINGUA captures sound, on every page: what it hears, where that goes, and a stop button.
 * Without a session there is nothing to say, and it is empty.
 */
export function CaptureIndicator() {
  const { status, running, starting, stopping, active, stop } = useSession();
  if (!active) return null;
  return (
    <div
      role="group"
      aria-label={t("Audio capture")}
      className="fade-in-0 flex h-7.5 min-w-0 animate-in items-center gap-2 rounded-full border border-line bg-raised pr-1 pl-3 text-xs shadow-raised duration-150"
    >
      {running ? <StatusDot tone="teal" active /> : <Spinner className="text-ink-2 [&_svg]:size-3.5" />}
      {/* Limited, so that enough of the title bar is left to move the window. */}
      <span role="status" className="min-w-0 max-w-80 truncate">
        {starting && (fromBackend(status.detail) ?? t("Starting"))}
        {stopping && t("Stopping")}
        {running && (
          <span className="text-ink-2">
            {rich("Listening to {source}", {
              source: (
                <span className="font-medium text-ink">
                  {fromBackend(status.capture?.label) ?? t("this computer")}
                </span>
              ),
            })}
          </span>
        )}
      </span>
      {running && (
        <>
          <LevelMeter />
          <SessionClock className="text-ink-2" />
          <PrivacyMark status={status} />
        </>
      )}
      <Button
        variant={starting ? "secondary" : "danger"}
        size="sm"
        className="ml-1 h-5.5 rounded-full px-2.5 [&_svg]:size-2.5"
        disabled={stopping}
        onClick={() => void stop()}
      >
        {!starting && <Square className="fill-current" aria-hidden />}
        {starting ? t("Cancel") : t("Stop")}
      </Button>
    </div>
  );
}
