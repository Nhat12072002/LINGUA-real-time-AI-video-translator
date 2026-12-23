import { AudioLines, Captions, Mic, Play, Square } from "lucide-react";
import { LanguagePair } from "@/components/language-pair";
import { Page } from "@/components/page";
import { SessionClock } from "@/components/session-clock";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { SetupNeeds } from "@/components/setup-needs";
import { LiveTranscript } from "@/components/transcript/live-transcript";
import { Waveform } from "@/components/waveform";
import { formatBytes, formatLatency } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { updateSettings, useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import type { OutputFeatures } from "@/types";

type Mode = "subtitles" | "voice" | "both";

const MODES: Record<Mode, OutputFeatures> = {
  subtitles: { originalSubtitles: true, translatedSubtitles: true, voice: false },
  voice: { originalSubtitles: false, translatedSubtitles: false, voice: true },
  both: { originalSubtitles: true, translatedSubtitles: true, voice: true },
};

function modeOf({ voice, originalSubtitles, translatedSubtitles }: OutputFeatures): Mode {
  if (!voice) return "subtitles";
  return originalSubtitles || translatedSubtitles ? "both" : "voice";
}

export default function LivePage() {
  const { running, starting, stopping, active, start, stop } = useSession();
  const { ready, checking } = useSetup();
  const features = useSettings((settings) => settings.features);
  return (
    <Page
      layout="fill"
      title="Live Translator"
      description="Hears what this computer plays and translates it while you watch."
      className="flex flex-col gap-4"
      actions={
        active ? (
          <Button variant="danger" size="lg" icon={Square} busy={stopping} onClick={() => void stop()}>
            {starting ? "Cancel" : "Stop"}
          </Button>
        ) : (
          <Button variant="primary" size="lg" icon={Play} disabled={!ready && !checking} onClick={() => void start()}>
            Start translating
          </Button>
        )
      }
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <LanguagePair />
        <SegmentedControl
          label="Mode"
          value={modeOf(features)}
          onChange={(mode) => void updateSettings({ features: MODES[mode] })}
          options={[
            { value: "subtitles", label: "Subtitles", icon: Captions },
            { value: "voice", label: "Voice", icon: Mic },
            { value: "both", label: "Both", icon: AudioLines },
          ]}
        />
      </div>
      {!active && <SetupNeeds />}
      {active && (
        <Panel padded={false}>
          <div className="flex items-center gap-4 px-4 py-2">
            <Waveform className="h-12 min-w-0 flex-1" />
            {running && <SessionClock className="text-ink-2" />}
          </div>
        </Panel>
      )}
      <Panel padded={false} className="min-h-0 flex-1" contentClassName="min-h-0">
        <LiveTranscript />
      </Panel>
      <Delays />
    </Page>
  );
}

function Delays() {
  const metrics = useBackend((backend) => backend.metrics);
  const { running } = useSession();
  if (!running || !metrics) return null;
  const values = [
    ["Recognition", metrics.recognition.averageMs],
    ["Translation", metrics.translation.averageMs],
    ["Subtitle delay", metrics.subtitleDelay.averageMs],
  ] as const;
  return (
    <p className="flex flex-wrap gap-x-5 text-ink-3 text-xs">
      {values.map(([name, ms]) => (
        <span key={name}>
          {name} <span className="text-ink-2 tabular-nums">{formatLatency(ms)}</span>
        </span>
      ))}
      <span>
        Memory <span className="text-ink-2 tabular-nums">{formatBytes(metrics.memoryMb * 1_000_000)}</span>
      </span>
    </p>
  );
}
