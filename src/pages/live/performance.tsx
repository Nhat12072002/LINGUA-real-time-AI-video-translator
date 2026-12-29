import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { formatBytes, formatLatency, formatNumber } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { useHasLiveText } from "@/stores/hooks";
import { useSession } from "@/stores/session";
import type { EngineMetrics, NetworkState, StageLatency } from "@/types";

interface ItemProps {
  name: string;
  /** What the number means. */
  title: string;
  value?: ReactNode;
  /** Whether this stage works right now. Left out for a plain number. */
  working?: boolean;
  isWarning?: boolean;
}

/** A ring that fills while the stage works, so that the shape says it as well as the colour. */
function Item({ name, title, value, working, isWarning }: ItemProps) {
  return (
    <div title={title} className="flex items-center gap-1.5 whitespace-nowrap">
      <dt className="flex items-center gap-1.5">
        {working !== undefined && (
          <span
            aria-hidden
            className={cn(
              "size-1.75 rounded-full border transition-colors duration-150",
              working ? "border-teal bg-teal" : "border-ink-3/70",
            )}
          />
        )}
        {name}
      </dt>
      <dd className={cn("tabular-nums", isWarning ? "text-warning" : "text-ink-2")}>
        {value}
        {working && <span className="sr-only"> working</span>}
      </dd>
    </div>
  );
}

const describe = (what: string, stage: StageLatency | undefined) =>
  stage?.averageMs == null
    ? `${what}. Nothing measured yet.`
    : `${what}. Average ${formatLatency(stage.averageMs)}, last ${formatLatency(stage.lastMs)}. The slowest 5% took ${formatLatency(stage.p95Ms)} or longer.`;

const NETWORK: Record<NetworkState, string> = { not_needed: "Not needed", online: "Online", offline: "Offline" };

function Resources({ metrics }: { metrics: EngineMetrics | null }) {
  const waiting = metrics && metrics.waitingRecognition + metrics.waitingTranslation + metrics.waitingVoice;
  return (
    <>
      <Item
        name="Waiting"
        value={waiting === null ? "–" : formatNumber(waiting)}
        title={
          metrics
            ? `Lines in the queue: ${metrics.waitingRecognition} for recognition, ${metrics.waitingTranslation} for translation, ${metrics.waitingVoice} for the voice.`
            : "Lines in the queue"
        }
      />
      <Dropped metrics={metrics} />
      <Item
        name="Processor"
        value={metrics ? `${Math.round(metrics.cpuPercent)}%` : "–"}
        title="How much of the processor LINGUA uses, with all cores together"
      />
      <Item name="Memory" value={metrics ? formatBytes(metrics.memoryMb * 1_000_000) : "–"} title="Memory that LINGUA uses" />
      <Item
        name="Internet"
        value={metrics ? NETWORK[metrics.network] : "–"}
        isWarning={metrics?.network === "offline"}
        title="Only needed while a cloud service works for you"
      />
    </>
  );
}

function Dropped({ metrics }: { metrics: EngineMetrics | null }) {
  const count = metrics && metrics.droppedLines + metrics.droppedVoices;
  return (
    <Item
      name="Skipped"
      value={count === null ? "–" : formatNumber(count)}
      isWarning={Boolean(count)}
      title="Lines that LINGUA gave up, because this computer or a provider was too slow"
    />
  );
}

/** Measured values of the session. After it, only what still means something. */
export function Performance() {
  const metrics = useBackend((backend) => backend.metrics);
  const activity = useBackend((backend) => backend.activity);
  const { status, active, running } = useSession();
  const hasLiveText = useHasLiveText();
  if (!active && !metrics) return null;
  const { features } = status;
  const stage = (work: boolean) => (active ? work : undefined);
  return (
    <dl aria-label="Performance" className="flex shrink-0 flex-wrap justify-between gap-x-4.5 gap-y-1 text-ink-3 text-xs">
      <div className="flex flex-wrap gap-x-4.5 gap-y-1">
        {running && (
          <Item name="Speech" working={activity.hearingSpeech} title="Lights up while LINGUA hears somebody speak" />
        )}
        <Item
          name="Recognition"
          value={formatLatency(metrics?.recognition.averageMs)}
          working={stage(activity.transcribing > 0)}
          title={describe("Time to understand a line", metrics?.recognition)}
        />
        {(features.translatedSubtitles || features.voice) && (
          <Item
            name="Translation"
            value={formatLatency(metrics?.translation.averageMs)}
            working={stage(activity.translating > 0)}
            title={describe("Time to translate a line", metrics?.translation)}
          />
        )}
        {features.voice && (
          <Item
            name="Voice"
            value={formatLatency(metrics?.voice.averageMs)}
            working={stage(activity.generatingVoice > 0)}
            title={describe("Time until the voice can start", metrics?.voice)}
          />
        )}
        {features.voice && running && (
          <Item name="Playing" working={activity.playingVoice} title="Lights up while LINGUA speaks" />
        )}
        {hasLiveText && (
          <Item
            name="Live text"
            value={formatLatency(metrics?.liveText.averageMs)}
            title={describe("From a spoken word to its text", metrics?.liveText)}
          />
        )}
        {/* Only the delay of a translation is measured. */}
        {features.translatedSubtitles && (
          <Item
            name="Subtitle delay"
            value={formatLatency(metrics?.subtitleDelay.averageMs)}
            title={describe("From the end of a sentence to its subtitle", metrics?.subtitleDelay)}
          />
        )}
        {features.voice && (
          <Item
            name="Voice delay"
            value={formatLatency(metrics?.voiceDelay.averageMs)}
            title={describe("From the end of a sentence to its voice", metrics?.voiceDelay)}
          />
        )}
      </div>
      <div className="flex flex-wrap gap-x-4.5 gap-y-1">
        {active ? <Resources metrics={metrics} /> : <Dropped metrics={metrics} />}
      </div>
    </dl>
  );
}
