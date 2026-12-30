import { AudioLines, Cloud, CloudOff, HardDrive, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { describePrivacy } from "@/app/CaptureIndicator";
import { nameJobs } from "@/components/providers/services";
import { SessionClock } from "@/components/session-clock";
import { Kbd } from "@/components/ui/kbd";
import { Panel } from "@/components/ui/panel";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { Waveform } from "@/components/waveform";
import { rich, sentences, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { useLanguage } from "@/stores/hooks";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";
import type { CaptureSource, EngineStatus } from "@/types";
import type { Sound } from "./sound";

/** The services of the running session, or the ones that a start would use now. `null` until that is known. */
function useServices(): EngineStatus | null {
  const { status, running } = useSession();
  const setup = useSetup().status;
  const features = useSettings((settings) => settings.features);
  if (running || status.state === "stopping") return status;
  if (!setup) return null;
  const needed = requiredServices(features);
  const provider = (kind: (typeof needed)[number]) => (needed.includes(kind) ? setup[kind].provider : null);
  return { ...status, recognition: provider("recognition"), translation: provider("translation"), speech: provider("speech") };
}

/** Where sound and text go. This has to be known before the start, not only after it. */
function Privacy({ children }: { children?: string | false }) {
  const services = useServices();
  // Nothing is promised about the privacy before it is certain.
  if (!services) return children;
  const { cloud, text } = describePrivacy(services, "sentence");
  const Icon = services.offline ? CloudOff : cloud ? Cloud : HardDrive;
  return (
    <span className="flex min-w-0 items-start gap-1.5" title={text}>
      <Icon className={cn("mt-0.5 size-3.5 shrink-0", services.offline && "text-warning")} aria-hidden />
      <span className="line-clamp-3 min-w-0">{sentences(children, text)}</span>
    </span>
  );
}

function describeSource(source: CaptureSource): string {
  switch (source.type) {
    case "system":
      return t("Will listen to everything this computer plays.");
    case "application":
      return t("Will listen to {application}.", { application: source.name });
    case "device":
      return t("Will listen to one playback device.");
    case "microphone":
      return t("Will listen to the microphone.");
  }
}

interface FrameProps {
  icon: ReactNode;
  tone?: "neutral" | "live" | "warning";
  title: ReactNode;
  detail: ReactNode;
  /** What stands at the end. It may take up less than half of the card, and the text has the rest. */
  hint?: ReactNode;
  children?: ReactNode;
}

const tones = { neutral: "text-ink-2", live: "text-teal", warning: "text-warning" };

function Frame({ icon, tone = "neutral", title, detail, hint, children }: FrameProps) {
  return (
    <Panel padded={false} className="shrink-0">
      <section aria-label={t("Session")} className="flex min-h-20 items-center gap-x-5 px-4 py-2.5">
        <div className={cn("flex min-w-0 items-center gap-3", children ? "max-w-3/5 shrink-0" : "flex-1")}>
          <span
            className={cn(
              "flex size-9 shrink-0 items-center justify-center rounded-md border border-line bg-raised shadow-raised [&_svg]:size-4.5",
              tones[tone],
            )}
          >
            {icon}
          </span>
          <div className="min-w-0">
            <p className="line-clamp-2 wrap-anywhere font-medium text-md">{title}</p>
            <div className="text-ink-2 text-xs">{detail}</div>
          </div>
        </div>
        {hint && <div className="max-w-2/5 shrink-0">{hint}</div>}
        {children}
      </section>
    </Panel>
  );
}

/** What is going on: what LINGUA hears, where that goes, and for how long already. */
export function Stage({ sound }: { sound: Sound }) {
  const { status, running, starting, stopping } = useSession();
  if (starting) return <Starting detail={status.detail} />;
  if (running || stopping) return <Listening sound={sound} />;
  return <Resting />;
}

function Starting({ detail }: { detail: string | null }) {
  return (
    <Frame
      icon={<Spinner />}
      title={fromBackend(detail) ?? t("Getting everything ready")}
      detail={t("The first start can take about ten seconds, because LINGUA loads its models into memory.")}
    >
      <Progress value={null} label={t("Start##the progress of a start")} className="min-w-24 flex-1" />
    </Frame>
  );
}

function Listening({ sound }: { sound: Sound }) {
  const { status, stopping } = useSession();
  const detected = useLanguage(status.detectedLanguage);
  const automatic = useSettings((settings) => settings.recognition.sourceLanguage === null);
  return (
    <Frame
      icon={stopping ? <Spinner /> : <AudioLines aria-hidden />}
      tone={stopping ? "neutral" : "live"}
      title={
        stopping ? (
          (fromBackend(status.detail) ?? t("Stopping"))
        ) : (
          <span className="text-ink-2">
            {rich("Listening to {source}", {
              source: <span className="text-ink">{fromBackend(status.capture?.label) ?? t("this computer")}</span>,
            })}
          </span>
        )
      }
      detail={
        <Privacy>
          {automatic && detected && t("Hears {language}.", { language: inSentence(detected.name) })}
        </Privacy>
      }
    >
      <div className="relative min-w-0 flex-1">
        <Waveform className="h-10" />
        {sound === "silent" && !stopping && (
          <p className="fade-in-0 absolute inset-0 flex animate-in items-center justify-center duration-150">
            <span className="truncate bg-surface px-3 text-ink-3 text-xs">{t("No sound right now")}</span>
          </p>
        )}
      </div>
      <SessionClock className="shrink-0 font-medium text-md" />
    </Frame>
  );
}

function Resting() {
  const { status } = useSession();
  const { missing } = useSetup();
  const source = useSettings((settings) => settings.audio.source);
  const keys = useStartKeys();
  if (missing.length > 0) {
    const jobs = nameJobs(missing.map(({ service }) => service));
    return (
      <Frame
        icon={<TriangleAlert aria-hidden />}
        tone="warning"
        title={t("Not ready yet")}
        detail={t("Something is still missing for {jobs}. See below.", { jobs })}
      />
    );
  }
  return (
    <Frame
      icon={<AudioLines aria-hidden />}
      title={status.state === "failed" ? t("Stopped by a problem") : t("Ready")}
      detail={<Privacy>{describeSource(source)}</Privacy>}
      hint={
        keys && (
          <p className="flex flex-wrap items-center justify-end gap-x-2 gap-y-1 text-right text-ink-3 text-xs">
            {rich("{keys} works in every program", { keys: <Kbd keys={keys} /> })}
          </p>
        )
      }
    />
  );
}

/** Empty when the user has switched the shortcut off. */
export const useStartKeys = () =>
  useBackend(({ settings }) => settings.shortcuts.find(({ action }) => action === "toggle_listening")?.keys ?? "");
