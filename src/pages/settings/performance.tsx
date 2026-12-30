import { Gauge } from "lucide-react";
import { LatencyModeSetting, LivePreviewSetting } from "@/components/controls/recognition";
import { Caution } from "@/components/controls/setting";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Select, type SelectOption } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { formatBytes, formatLatency, formatNumber } from "@/lib/format";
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
    { value: null, label: "Automatic", description: "Leaves enough for the video" },
    ...[...counts]
      .toSorted((a, b) => a - b)
      .map((count) => ({ value: count, label: count === all ? `${count}, the whole processor` : String(count) })),
  ];
}

function ComputerPanel() {
  const [{ threads, keepModelsLoaded }, setPerformance] = useSection("performance");
  const { active } = useSession();
  const local = useUsedServices().some(({ connection }) => connection.kind === "local");
  return (
    <Panel
      title="Models on your processor"
      description={local ? undefined : "Your providers work somewhere else, so these two have no effect right now."}
      padded={false}
    >
      <SettingRow
        label="Processor threads"
        description={
          <>
            How much of the processor each model may use. More makes the translation faster, but the video can start to
            stutter.
            {active && local && <div className="mt-1">A change loads the models again. That takes a few seconds.</div>}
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
        label="Keep models in memory"
        description={
          keepModelsLoaded
            ? "The next session starts at once. The models take up memory until you quit LINGUA."
            : "The memory is free again after each session. Every start has to load the models first."
        }
      >
        <Switch checked={keepModelsLoaded} onChange={(on) => void setPerformance({ keepModelsLoaded: on })} />
      </SettingRow>
    </Panel>
  );
}

const NETWORK: Record<NetworkState, string> = { not_needed: "Not needed", online: "Connected", offline: "No connection" };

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
    { name: "Recognition", meaning: "Sound to text", time: metrics.recognition, waiting: metrics.waitingRecognition },
  ];
  // Nothing is measured for a step that the session leaves out.
  if (translatedSubtitles || voice) {
    steps.push({
      name: "Translation",
      meaning: "Text to your language",
      time: metrics.translation,
      waiting: metrics.waitingTranslation,
    });
  }
  if (voice) {
    steps.push({ name: "Voice", meaning: "Until its first sound", time: metrics.voice, waiting: metrics.waitingVoice });
  }
  if (hasLiveText) {
    steps.push({ name: "Live text", meaning: "From a spoken word to its text", time: metrics.liveText, waiting: null });
  }
  if (translatedSubtitles) {
    steps.push({ name: "Subtitle", meaning: "From the end of the line", time: metrics.subtitleDelay, waiting: null });
  }
  if (voice) {
    steps.push({ name: "Spoken line", meaning: "From the end of the line", time: metrics.voiceDelay, waiting: null });
  }
  const cell = "border-line border-t py-2 pl-4 text-right tabular-nums last:pr-5";
  const head = "py-2 pl-4 text-right font-medium text-ink-2 text-xs last:pr-5";
  return (
    <table className="w-full border-separate border-spacing-0 border-line border-t">
      <thead>
        <tr>
          <th scope="col" className="py-2 pl-5 text-left font-medium text-ink-2 text-xs">
            Delay
          </th>
          <th scope="col" className={head}>Last line</th>
          <th scope="col" className={head}>Average</th>
          <th scope="col" className={head}>Slowest 5%</th>
          <th scope="col" className={head}>Lines waiting</th>
        </tr>
      </thead>
      <tbody>
        {steps.map(({ name, meaning, time, waiting }) => (
          <tr key={name}>
            <th scope="row" className="border-line border-t py-2 pl-5 text-left font-medium">
              {name} <span className="ml-1.5 font-normal text-ink-3 text-xs">{meaning}</span>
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

const count = (value: number, one: string, many: string) => `${formatNumber(value)} ${value === 1 ? one : many}`;

function GivenUp({ lines, voices }: { lines: number; voices: number }) {
  const parts = [lines > 0 && count(lines, "line", "lines"), voices > 0 && count(voices, "spoken line", "spoken lines")];
  const given = parts.filter(Boolean).join(" and ");
  if (!given) return null;
  return (
    <div className="border-line border-t px-5 py-3.5 text-xs">
      <Caution>
        LINGUA has left out {given} in this session, because this computer or a provider was too slow. “Fast” above
        helps, and so does a smaller model.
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
      <Panel title="Right now">
        <EmptyState
          icon={Gauge}
          title="Nothing is running"
          description="During a session you see here how long every step takes and how busy your computer is."
          action={<Button onClick={() => navigate({ page: "live" })}>Open Live Translator</Button>}
          className="py-4"
        />
      </Panel>
    );
  }
  if (!metrics) {
    return (
      <Panel title="Right now">
        <p className="flex items-center gap-2.5 text-ink-2">
          <Spinner /> Waiting for the first numbers
        </p>
      </Panel>
    );
  }
  return (
    <Panel title="Right now" description="Measured in this session, once per second." padded={false}>
      <dl className="grid grid-cols-4">
        <Figure name="Processor" value={`${Math.round(metrics.cpuPercent)}%`} hint="All cores together" />
        <Figure name="Memory" value={formatBytes(metrics.memoryMb * 1_000_000)} hint="With loaded models" />
        <Figure name="Sound waiting" value={formatLatency(metrics.audioBufferMs)} hint="Heard, not yet processed" />
        <Figure name="Internet" value={NETWORK[metrics.network]} hint="For your providers" />
      </dl>
      <Delays metrics={metrics} features={status.features} />
      <GivenUp lines={metrics.droppedLines} voices={metrics.droppedVoices} />
    </Panel>
  );
}

export function PerformanceSection() {
  return (
    <Column>
      <Panel title="Speed" padded={false}>
        <LatencyModeSetting />
        <LivePreviewSetting />
      </Panel>
      <ComputerPanel />
      <RightNow />
      <SeeAlso labels={["Models on this computer", "Context", "Catch up"]} />
    </Column>
  );
}
