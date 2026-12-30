import { Play, Wrench } from "lucide-react";
import { useAudioDevices } from "@/components/controls/audio";
import { CaptureSourcePicker } from "@/components/controls/capture-source";
import { modeOf } from "@/components/controls/mode";
import { Caution } from "@/components/controls/setting";
import { keysOf } from "@/components/controls/shortcuts";
import { LanguagePair } from "@/components/language-pair";
import type { SetProgress } from "@/components/models/describe";
import { TotalProgress, useModelSet } from "@/components/models/download-panel";
import { useStartDownloads } from "@/components/models/store";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Kbd } from "@/components/ui/kbd";
import { rich, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { inSentence } from "@/i18n/names";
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
  live_subtitles: (language) => t("Subtitles in {language} appear above the video.", { language }),
  voice_dubbing: (language) => t("You hear the translation in {language}.", { language }),
  subtitles_and_voice: (language) =>
    t("You hear the translation in {language}, and subtitles appear above the video.", { language }),
};

/** The way into a translation, or into the setup. `sessions` is undefined until the history has been read. */
export function StartCard({ sessions }: { sessions: readonly Session[] | undefined }) {
  const setup = useSetup();
  const { status } = useSession();
  const { sum } = useModelSet(setup.missingModels);
  const { start: loadAgain } = useStartDownloads();
  const mode = useSettings((settings) => modeOf(settings.features));
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = inSentence(useLanguage(target)?.name ?? target);
  // Before the first check has finished nobody knows of a problem, and a normal start should not flicker.
  const blocked = setup.status !== null && !setup.ready;
  const loading = blocked && sum.active > 0;
  const failed = blocked ? sum.failed : [];
  const reason = failed[0]?.error;

  return (
    <div className="flex flex-col gap-5">
      {status.state === "failed" && status.error && <ErrorNotice error={status.error} />}
      <MainCard
        label={t("Start")}
        title={sessions?.length === 0 ? t("Welcome to LINGUA") : t("Welcome back")}
        hideTitle={!sessions}
        sample={!blocked}
        text={
          blocked
            ? whyBlocked(setup, sum)
            : t("Start translating, then play a video in your browser or in a player. {result}", {
                result: RESULTS[mode](language),
              })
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
            <TotalProgress sum={sum} />
          </div>
        )}
        <div className="grid grid-cols-[minmax(0,1.8fr)_minmax(0,1fr)] gap-x-6 gap-y-3">
          <div className="min-w-0">
            {/* Both controls have names of their own. */}
            <p aria-hidden className="mb-1.5 font-medium">
              {t("Languages")}
            </p>
            <LanguagePair />
          </div>
          <Field label={t("Listen to")} help={<PlaybackDevice />}>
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
        {t("Start translating")}
      </Button>
      {keys && (
        <span className="flex items-center gap-1.5 text-ink-3 text-xs">
          {rich("or press {keys}", { keys: <Kbd keys={keys} /> })}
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
    {loading ? t("Open the setup") : t("Finish the setup")}
  </Button>
);

/** What is missing before the first translation. */
function whyBlocked({ missing }: Setup, { active, idle, totalBytes, loadedBytes }: SetProgress): string {
  const problem = missing.find((state) => state.missingModels.length === 0)?.problem;
  if (problem) return t("LINGUA cannot translate yet. {problem}", { problem: fromBackend(problem.message) });
  if (active > 0 && idle === 0) {
    return t("You can start as soon as the download has finished. It goes on in the background.");
  }
  const bytes = totalBytes - loadedBytes;
  if (bytes <= 0) return t("LINGUA needs a download before it can translate. You download it once.");
  return t("LINGUA needs a download of {size} before it can translate. You download it once.", {
    size: formatBytes(bytes),
  });
}

/** Where the computer plays right now, and the translated voice as well if that is another device. */
function PlaybackDevice() {
  const { data, error } = useAudioDevices();
  const voice = useSettings((settings) => settings.features.voice);
  const outputId = useSettings((settings) => settings.audio.outputDeviceId);
  if (error) return fromBackend(error.message);
  // Keeps the height, so that nothing jumps when the answer arrives.
  if (!data) return "\u00a0";
  const playback = data.filter((device) => device.kind === "playback");
  const standard = playback.find((device) => device.isDefault);
  if (!standard) return <Caution>{t("Windows has no playback device. Connect speakers or headphones.")}</Caution>;
  const output = voice ? playback.find((device) => device.id === outputId) : undefined;
  const separate = output && output.id !== standard.id;
  const text = separate
    ? t("Playing on {device}, the voice on {other}", { device: standard.name, other: output.name })
    : t("Playing on {device}", { device: standard.name });
  return (
    <span title={text} className="line-clamp-2">
      {text}
    </span>
  );
}
