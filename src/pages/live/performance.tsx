import type { ReactNode } from "react";
import { type Message, msg, sentences, t, tr } from "@/i18n";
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
        {working && <span className="sr-only"> {t("working##this step is busy")}</span>}
      </dd>
    </div>
  );
}

const describe = (what: string, stage: StageLatency | undefined) =>
  sentences(
    what,
    stage?.averageMs == null
      ? t("Nothing measured yet.")
      : t("Average {average}, last {last}. The slowest 5% took {slowest} or longer.", {
          average: formatLatency(stage.averageMs),
          last: formatLatency(stage.lastMs),
          slowest: formatLatency(stage.p95Ms),
        }),
  );

const NETWORK: Record<NetworkState, Message> = {
  not_needed: msg("Not needed"),
  online: msg("Online"),
  offline: msg("Offline"),
};

function Resources({ metrics }: { metrics: EngineMetrics | null }) {
  const waiting = metrics && metrics.waitingRecognition + metrics.waitingTranslation + metrics.waitingVoice;
  return (
    <>
      <Item
        name={t("Waiting##lines in the queue")}
        value={waiting === null ? "–" : formatNumber(waiting)}
        title={
          metrics
            ? t(
                "Lines in the queue: {recognition} for recognition, {translation} for translation, {voice} for the voice.",
                {
                  recognition: metrics.waitingRecognition,
                  translation: metrics.waitingTranslation,
                  voice: metrics.waitingVoice,
                },
              )
            : t("Lines in the queue")
        }
      />
      <Dropped metrics={metrics} />
      <Item
        name={t("Processor")}
        value={metrics ? t("{percent}%", { percent: Math.round(metrics.cpuPercent) }) : "–"}
        title={t("How much of the processor LINGUA uses, with all cores together")}
      />
      <Item
        name={t("Memory")}
        value={metrics ? formatBytes(metrics.memoryMb * 1_000_000) : "–"}
        title={t("Memory that LINGUA uses")}
      />
      <Item
        name={t("Internet")}
        value={metrics ? tr(NETWORK[metrics.network]) : "–"}
        isWarning={metrics?.network === "offline"}
        title={t("Only needed while an online service works for you")}
      />
    </>
  );
}

function Dropped({ metrics }: { metrics: EngineMetrics | null }) {
  const count = metrics && metrics.droppedLines + metrics.droppedVoices;
  return (
    <Item
      name={t("Skipped##lines")}
      value={count === null ? "–" : formatNumber(count)}
      isWarning={Boolean(count)}
      title={t("Lines that LINGUA gave up, because this computer or a provider was too slow")}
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
    <dl
      aria-label={t("Performance")}
      className="flex shrink-0 flex-wrap justify-between gap-x-4.5 gap-y-1 text-ink-3 text-xs"
    >
      <div className="flex flex-wrap gap-x-4.5 gap-y-1">
        {running && (
          <Item
            name={t("Speech##somebody speaks")}
            working={activity.hearingSpeech}
            title={t("Lights up while LINGUA hears somebody speak")}
          />
        )}
        <Item
          name={t("Recognition")}
          value={formatLatency(metrics?.recognition.averageMs)}
          working={stage(activity.transcribing > 0)}
          title={describe(t("Time to understand a line."), metrics?.recognition)}
        />
        {(features.translatedSubtitles || features.voice) && (
          <Item
            name={t("Translation")}
            value={formatLatency(metrics?.translation.averageMs)}
            working={stage(activity.translating > 0)}
            title={describe(t("Time to translate a line."), metrics?.translation)}
          />
        )}
        {features.voice && (
          <Item
            name={t("Voice")}
            value={formatLatency(metrics?.voice.averageMs)}
            working={stage(activity.generatingVoice > 0)}
            title={describe(t("Time until the voice can start."), metrics?.voice)}
          />
        )}
        {features.voice && running && (
          <Item
            name={t("Playing##name of a lamp")}
            working={activity.playingVoice}
            title={t("Lights up while LINGUA speaks")}
          />
        )}
        {hasLiveText && (
          <Item
            name={t("Live text")}
            value={formatLatency(metrics?.liveText.averageMs)}
            title={describe(t("From a spoken word to its text."), metrics?.liveText)}
          />
        )}
        {/* Only the delay of a translation is measured. */}
        {features.translatedSubtitles && (
          <Item
            name={t("Subtitle delay")}
            value={formatLatency(metrics?.subtitleDelay.averageMs)}
            title={describe(t("From the end of a sentence to its subtitle."), metrics?.subtitleDelay)}
          />
        )}
        {features.voice && (
          <Item
            name={t("Voice delay")}
            value={formatLatency(metrics?.voiceDelay.averageMs)}
            title={describe(t("From the end of a sentence to its voice."), metrics?.voiceDelay)}
          />
        )}
      </div>
      <div className="flex flex-wrap gap-x-4.5 gap-y-1">
        {active ? <Resources metrics={metrics} /> : <Dropped metrics={metrics} />}
      </div>
    </dl>
  );
}
