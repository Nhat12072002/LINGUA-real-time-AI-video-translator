import { Play, Wrench } from "lucide-react";
import { useAudioDevices } from "@/components/controls/audio";
import { CaptureSourcePicker } from "@/components/controls/capture-source";
import { modeOf } from "@/components/controls/mode";
import { Caution } from "@/components/controls/setting";
import { keysOf } from "@/components/controls/shortcuts";
import { LanguagePair } from "@/components/language-pair";
import { TotalProgress, useModelSet } from "@/components/models/download-panel";
import { useStartDownloads } from "@/components/models/store";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Kbd } from "@/components/ui/kbd";
import { formatBytes } from "@/lib/format";
import { useLanguage } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { type Setup, useSetup } from "@/stores/setup";
import type { OperatingMode, Session } from "@/types";
import { MainCard } from "./main-card";
import { RecentPairs } from "./recent-pairs";

const RESULTS: Record<OperatingMode, (language: string) => string> = {
  live_subtitles: (language) => `Subtitles in ${language} appear above the video.`,
  voice_dubbing: (language) => `You hear the translation in ${language}.`,
  subtitles_and_voice: (language) => `You hear the translation in ${language}, and subtitles appear above the video.`,
};

/** The way into a translation, or into the setup. `sessions` is undefined until the history has been read. */
export function StartCard({ sessions }: { sessions: readonly Session[] | undefined }) {
  const setup = useSetup();
  const { status } = useSession();
  const download = useModelSet(setup.missingModels);
  const { start: loadAgain } = useStartDownloads();
  const mode = useSettings((settings) => modeOf(settings.features));
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = useLanguage(target)?.name ?? target;
  // Before the first check has finished nobody knows of a problem, and a normal start should not flicker.
  const blocked = setup.status !== null && !setup.ready;
  const loading = blocked && download.sum.active > 0;
  const failed = blocked ? download.sum.failed : [];
  const reason = failed[0]?.error;

  return (
    <div className="flex flex-col gap-5">
      {status.state === "failed" && status.error && <ErrorNotice error={status.error} />}
      <MainCard
        label="Start"
        title={sessions?.length === 0 ? "Welcome to LINGUA" : "Welcome back"}
        hideTitle={!sessions}
        sample={!blocked}
        text={
          blocked
            ? whyBlocked(setup, download)
            : `Start LINGUA, then play a video in your browser or in a player. ${RESULTS[mode](language)}`
        }
        actions={blocked ? <SetupButton loading={loading} /> : <StartButton />}
      >
        {reason && (
          <ErrorNotice
            compact
            error={reason}
            onRetry={() => void loadAgain(failed.map(({ modelId }) => modelId))}
            className="mb-5"
          />
        )}
        {loading && (
          <div className="mb-5">
            <TotalProgress sum={download.sum} />
          </div>
        )}
        <div className="grid grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] gap-x-6 gap-y-3">
          <div className="min-w-0">
            {/* Both controls have names of their own. */}
            <p aria-hidden className="mb-1.5 font-medium">
              Languages
            </p>
            <LanguagePair />
          </div>
          <Field label="Listen to" help={<PlaybackDevice />}>
            <CaptureSourcePicker />
          </Field>
        </div>
        <RecentPairs sessions={sessions ?? []} className="mt-4" />
      </MainCard>
    </div>
  );
}

function StartButton() {
  const { start } = useSession();
  const keys = useSettings((settings) => keysOf(settings.shortcuts, "toggle_listening"));
  function translate() {
    navigate({ page: "live" });
    void start();
  }
  return (
    <>
      <Button variant="primary" size="lg" icon={Play} className="h-12 px-6 text-lg" onClick={translate}>
        Start translating
      </Button>
      {keys && (
        <span className="flex items-center gap-1.5 text-ink-3 text-xs">
          or press <Kbd keys={keys} />
        </span>
      )}
    </>
  );
}

const SetupButton = ({ loading }: { loading: boolean }) => (
  <Button
    variant={loading ? "secondary" : "primary"}
    size="lg"
    icon={Wrench}
    onClick={() => navigate({ page: "setup" })}
  >
    {loading ? "Open the setup" : "Finish the setup"}
  </Button>
);

/** What is missing before the first translation. */
function whyBlocked({ missing }: Setup, { models, sum }: ReturnType<typeof useModelSet>): string {
  const problem = missing.find((state) => state.missingModels.length === 0)?.problem;
  if (problem) return `LINGUA cannot translate yet. ${problem.message}`;
  // One that has failed or was cancelled does not arrive with the others.
  if (sum.active > 0 && sum.active + sum.installed === models?.length) {
    return "You can start as soon as the download has finished. It goes on in the background.";
  }
  const bytes = sum.totalBytes - sum.loadedBytes;
  const size = bytes > 0 ? ` of ${formatBytes(bytes)}` : "";
  return `LINGUA needs a download${size} before it can translate. You download it once.`;
}

/** Where the computer plays right now, and the translated voice as well if that is another device. */
function PlaybackDevice() {
  const { data, error } = useAudioDevices();
  const voice = useSettings((settings) => settings.features.voice);
  const outputId = useSettings((settings) => settings.audio.outputDeviceId);
  if (error) return error.message;
  // Keeps the height, so that nothing jumps when the answer arrives.
  if (!data) return "\u00a0";
  const playback = data.filter((device) => device.kind === "playback");
  const standard = playback.find((device) => device.isDefault);
  if (!standard) return <Caution>Windows has no playback device. Connect speakers or headphones.</Caution>;
  const output = voice ? playback.find((device) => device.id === outputId) : undefined;
  const separate = output && output.id !== standard.id;
  const text = `Playing on ${standard.name}${separate ? `, the voice on ${output.name}` : ""}`;
  return (
    <span title={text} className="line-clamp-1">
      {text}
    </span>
  );
}
