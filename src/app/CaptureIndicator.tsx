import { Cloud, CloudOff, HardDrive, Square } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/badge";
import { Spinner } from "@/components/ui/spinner";
import { Tooltip } from "@/components/ui/tooltip";
import { SessionClock } from "@/components/session-clock";
import { LevelMeter } from "@/components/waveform";
import { useSession } from "@/stores/session";
import type { EngineStatus } from "@/types";

/** One sentence about where the sound and the text of this session go. */
export function describePrivacy({ recognition, translation, speech }: EngineStatus): { cloud: boolean; text: string } {
  const parts: string[] = [];
  if (recognition && !recognition.isLocal) parts.push(`the sound goes to ${recognition.name}`);
  const readers = [translation, speech].flatMap((service) => (service && !service.isLocal ? [service.name] : []));
  if (readers.length > 0) parts.push(`the text goes to ${[...new Set(readers)].join(" and ")}`);
  if (parts.length === 0) return { cloud: false, text: "Everything stays on this computer" };
  const text = parts.join(", ");
  return { cloud: true, text: text.charAt(0).toUpperCase() + text.slice(1) };
}

function PrivacyMark({ status }: { status: EngineStatus }) {
  const { cloud, text } = describePrivacy(status);
  const Icon = status.offline ? CloudOff : cloud ? Cloud : HardDrive;
  const label = status.offline ? "No internet. Cloud services are paused." : text;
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
      aria-label="Audio capture"
      className="fade-in-0 flex h-7.5 min-w-0 animate-in items-center gap-2 rounded-full border border-line bg-raised pr-1 pl-3 text-xs shadow-raised duration-150"
    >
      {running ? <StatusDot tone="teal" active /> : <Spinner className="text-ink-2 [&_svg]:size-3.5" />}
      {/* Limited, so that enough of the title bar is left to move the window. */}
      <span role="status" className="min-w-0 max-w-80 truncate">
        {starting && (status.detail ?? "Starting")}
        {stopping && "Stopping"}
        {running && (
          <>
            <span className="text-ink-2">Listening to </span>
            <span className="font-medium">{status.capture?.label ?? "this computer"}</span>
          </>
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
        {starting ? "Cancel" : "Stop"}
      </Button>
    </div>
  );
}
