import { Gauge } from "lucide-react";
import { LatencyModeSetting, LivePreviewSetting } from "@/components/controls/recognition";
import { Caution } from "@/components/controls/setting";
import { joinWords } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Select, type SelectOption } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { type Message, msg, plural, sentences, t, tr } from "@/i18n";
import { formatBytes, formatLatency } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { useHasLiveText } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSection } from "@/stores/settings";
import type { EngineMetrics, NetworkState, OutputFeatures, StageLatency } from "@/types";
import { Column } from "./column";
import { SeeAlso } from "./see-also";
import { useUsedServices } from "./use-services";

const STEPS = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64];

function threadOptions(chosen: number | null): SelectOption<number | null>[] {
  const all = navigator.hardwareConcurrency;
  const counts = new Set([...STEPS.filter((count) => count < all), all, ...(chosen === null ? [] : [chosen])]);
  return [
    { value: null, label: t("Automatic"), description: t("Leaves enough for the video") },
    ...[...counts]
      .toSorted((a, b) => a - b)
      .map((count) => ({
        value: count,
        label: count === all ? t("{count}, the whole processor", { count }) : String(count),
      })),
  ];
}

function ComputerPanel() {
  const [{ threads, keepModelsLoaded }, setPerformance] = useSection("performance");
  const { active } = useSession();
  const local = useUsedServices().some(({ connection }) => connection.kind === "local");
  return (
    <Panel
      title={t("Models on your processor")}
      description={
        local ? undefined : t("Your providers work somewhere else, so these two have no effect right now.")
      }
      padded={false}
    >
      <SettingRow
        label={t("Processor threads")}
        description={
          <>
            {t(
              "How much of the processor each model may use. More makes the translation faster, but the video can start to stutter.",
            )}
            {active && local && (
              <div className="mt-1">{t("A change loads the models again. That takes a few seconds.")}</div>
            )}
          </>
        }
      >
        <Select
          value={threads}
          options={threadOptions(threads)}
          onChange={(count) => void setPerformance({ threads: count })}
        />
      </SettingRow>
      <SettingRow
        label={t("Keep models in memory")}
        description={
          keepModelsLoaded
            ? t("The next session starts without a wait. The models take up memory until you quit LINGUA.")
            : t("The memory is free again after each session. Every start has to load the models first.")
        }
      >
        <Switch checked={keepModelsLoaded} onChange={(on) => void setPerformance({ keepModelsLoaded: on })} />
      </SettingRow>
    </Panel>
  );
}

const NETWORK: Record<NetworkState, Message> = {
  not_needed: msg("Not needed"),
  online: msg("Connected"),
  offline: msg("No connection"),
};

function Figure({ name, value, hint }: { name: string; value: string; hint: string }) {
  return (
    <div className="min-w-0 border-line px-5 py-3.5 not-first:border-l">
      <dt className="truncate text-ink-2 text-xs">{name}</dt>
      <dd>
        <span className="block truncate font-semibold text-lg tabular-nums">{value}</span>
        <span className="block text-pretty text-ink-3 text-xs">{hint}</span>
      </dd>
    </div>
  );
}

function Delays({ metrics, features }: { metrics: EngineMetrics; features: OutputFeatures }) {
  const hasLiveText = useHasLiveText();
  const { translatedSubtitles, voice } = features;
  const steps: { name: string; meaning: string; time: StageLatency; waiting: number | null }[] = [
    {
      name: t("Recognition"),
      meaning: t("Sound to text"),
      time: metrics.recognition,
      waiting: metrics.waitingRecognition,
    },
  ];
  // Nothing is measured for a step that the session leaves out.
  if (translatedSubtitles || voice) {
    steps.push({
      name: t("Translation"),
      meaning: t("Text to your language"),
      time: metrics.translation,
      waiting: metrics.waitingTranslation,
    });
  }
  if (voice) {
    steps.push({
      name: t("Voice"),
      meaning: t("Until its first sound"),
      time: metrics.voice,
      waiting: metrics.waitingVoice,
    });
  }
  if (hasLiveText) {
    steps.push({
      name: t("Live text"),
      meaning: t("From a spoken word to its text"),
      time: metrics.liveText,
      waiting: null,
    });
  }
  if (translatedSubtitles) {
    steps.push({
      name: t("Subtitle"),
      meaning: t("From the end of the line"),
      time: metrics.subtitleDelay,
      waiting: null,
    });
  }
  if (voice) {
    steps.push({
      name: t("Line read aloud"),
      meaning: t("From the end of the line"),
      time: metrics.voiceDelay,
      waiting: null,
    });
  }
  const cell = "whitespace-nowrap border-line border-t py-2 pl-4 text-right tabular-nums last:pr-5";
  const head = "py-2 pl-4 text-right font-medium text-ink-2 text-xs last:pr-5";
  return (
    <table className="w-full border-separate border-spacing-0 border-line border-t">
      <thead>
        <tr>
          <th scope="col" className="py-2 pl-5 text-left font-medium text-ink-2 text-xs">
            {t("Delay##head of a table with measured times")}
          </th>
          <th scope="col" className={head}>{t("Last line")}</th>
          <th scope="col" className={head}>{t("Average")}</th>
          <th scope="col" className={head}>{t("Slowest 5%")}</th>
          <th scope="col" className={head}>{t("Lines waiting")}</th>
        </tr>
      </thead>
      <tbody>
        {steps.map(({ name, meaning, time, waiting }) => (
          <tr key={name}>
            <th scope="row" className="border-line border-t py-2 pl-5 text-left font-medium">
              {name} <span className="block font-normal text-ink-3 text-xs">{meaning}</span>
            </th>
            <td className={cell}>{formatLatency(time.lastMs)}</td>
            <td className={cell}>{formatLatency(time.averageMs)}</td>
            <td className={cell}>{formatLatency(time.p95Ms)}</td>
            <td className={cell}>{waiting ?? ""}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function GivenUp({ lines, voices }: { lines: number; voices: number }) {
  const parts = [
    lines > 0 && plural(lines, "{count} line", "{count} lines"),
    voices > 0 && plural(voices, "the voice of one line", "the voice of {count} lines"),
  ].filter((part) => part !== false);
  if (parts.length === 0) return null;
  return (
    <div className="border-line border-t px-5 py-3.5 text-xs">
      <Caution>
        {sentences(
          t("Left out in this session: {parts}.", { parts: joinWords(parts) }),
          t("This computer or a provider was too slow. “Fast” above helps, and so does a smaller model."),
        )}
      </Caution>
    </div>
  );
}

/** Measured numbers of the running session. Without one there is nothing to measure. */
function RightNow() {
  const metrics = useBackend((backend) => backend.metrics);
  const { running, status } = useSession();
  if (!running) {
    return (
      <Panel title={t("Right now")}>
        <EmptyState
          icon={Gauge}
          title={t("Nothing is running")}
          description={t("During a session you see here how long every step takes and how busy your computer is.")}
          action={<Button onClick={() => navigate({ page: "live" })}>{t("Open Live Translator")}</Button>}
          className="py-4"
        />
      </Panel>
    );
  }
  if (!metrics) {
    return (
      <Panel title={t("Right now")}>
        <p className="flex items-center gap-2.5 text-ink-2">
          <Spinner /> {t("Waiting for the first numbers")}
        </p>
      </Panel>
    );
  }
  return (
    <Panel title={t("Right now")} description={t("Measured in this session, once per second.")} padded={false}>
      <dl className="grid grid-cols-4">
        <Figure
          name={t("Processor")}
          value={t("{percent}%", { percent: Math.round(metrics.cpuPercent) })}
          hint={t("All cores together")}
        />
        <Figure
          name={t("Memory")}
          value={formatBytes(metrics.memoryMb * 1_000_000)}
          hint={t("With loaded models")}
        />
        <Figure
          name={t("Sound waiting")}
          value={formatLatency(metrics.audioBufferMs)}
          hint={t("Heard, not yet processed")}
        />
        <Figure name={t("Internet")} value={tr(NETWORK[metrics.network])} hint={t("For your providers")} />
      </dl>
      <Delays metrics={metrics} features={status.features} />
      <GivenUp lines={metrics.droppedLines} voices={metrics.droppedVoices} />
    </Panel>
  );
}

export function PerformanceSection() {
  return (
    <Column>
      <Panel title={t("Speed")} padded={false}>
        <LatencyModeSetting />
        <LivePreviewSetting />
      </Panel>
      <ComputerPanel />
      <RightNow />
      <SeeAlso labels={["Models on this computer", "Context", "Catch up"]} />
    </Column>
  );
}
