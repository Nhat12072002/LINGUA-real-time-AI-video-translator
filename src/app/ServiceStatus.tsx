import { Cloud, RotateCw, ServerCog } from "lucide-react";
import { useSyncExternalStore } from "react";
import { IconButton } from "@/components/ui/button";
import { StatusDot, type Tone } from "@/components/ui/badge";
import { Popover } from "@/components/ui/popover";
import { Tooltip } from "@/components/ui/tooltip";
import { type Message, msg, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { navigate, type SettingsSection } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";
import type { ActiveService, ServiceKind } from "@/types";

const JOBS: { service: ServiceKind; label: Message; section: SettingsSection }[] = [
  { service: "recognition", label: msg("Recognition"), section: "recognition" },
  { service: "translation", label: msg("Translation"), section: "translation" },
  { service: "speech", label: msg("Voice"), section: "speech" },
];

interface Job {
  service: ServiceKind;
  label: Message;
  section: SettingsSection;
  provider: ActiveService | null;
  tone: Tone;
  /** One sentence for the tooltip and for screen readers. */
  state: string;
}

/** The backend has named "This computer". The other names belong to products or come from the user. */
const nameOf = ({ name, isLocal }: ActiveService) => (isLocal ? fromBackend(name) : name);

/** The same in as few letters as the language allows. */
const shortNameOf = (service: ActiveService) =>
  service.isLocal && service.name === "This computer" ? t("This computer##in a narrow place") : nameOf(service);

/** Letters of a cloud service that fit behind the longest job, which is "Reconhecimento" in Portuguese. */
const SHORT_NAME = 8;

function describe(service: ActiveService): string {
  const { isLocal } = service;
  // "Quick translation" is no product.
  const model = isLocal ? fromBackend(service.model) : service.model;
  const provider = nameOf(service);
  if (isLocal) return model ? t("{provider}, {model}", { provider, model }) : provider;
  return model ? t("{provider}, {model} (cloud)", { provider, model }) : t("{provider} (cloud)", { provider });
}

/** A running session tells what it uses. Without one, the last check tells what it would use. */
function useJobs(): Job[] {
  const { status: engine, running } = useSession();
  const { status: setup, checking } = useSetup();
  const features = useSettings((settings) => settings.features);
  const needed = requiredServices(running ? engine.features : features);
  return JOBS.map((job) => {
    const state = setup?.[job.service];
    const provider = (running ? engine[job.service] : null) ?? state?.provider ?? null;
    if (!needed.includes(job.service)) return { ...job, provider: null, tone: "neutral", state: t("Switched off") };
    const known = provider && { provider: describe(provider) };
    if (running && engine[job.service]) {
      return { ...job, provider, tone: "success", state: known ? t("In use: {provider}", known) : t("In use") };
    }
    // The session goes on without it, whatever the last check said. It is loading, or a notice has told why.
    if (running) return { ...job, provider, tone: "neutral", state: t("Not available at the moment") };
    if (!state) return { ...job, provider, tone: "neutral", state: checking ? t("Checking") : t("Not checked") };
    if (state.ready) return { ...job, provider, tone: "success", state: known ? t("Ready: {provider}", known) : t("Ready") };
    return { ...job, provider, tone: "warning", state: fromBackend(state.problem?.message) ?? t("Not ready") };
  });
}

const subscribeOnline = (onChange: () => void) => {
  window.addEventListener("online", onChange);
  window.addEventListener("offline", onChange);
  return () => {
    window.removeEventListener("online", onChange);
    window.removeEventListener("offline", onChange);
  };
};

function useConnection(jobs: Job[]): { tone: Tone; text: string } {
  const computerOnline = useSyncExternalStore(subscribeOnline, () => navigator.onLine);
  const { running, status } = useSession();
  const measured = useBackend((backend) => backend.metrics?.network);
  const cloud = jobs.some((job) => job.provider && !job.provider.isLocal);
  if (!cloud) return { tone: "success", text: t("Works without internet") };
  // The session really talks to the services. What Windows reports is only a guess.
  const offline = running ? status.offline || measured === "offline" : !computerOnline;
  return offline ? { tone: "danger", text: t("No internet connection") } : { tone: "success", text: t("Online") };
}

function Details({ jobs, connection }: { jobs: Job[]; connection: ReturnType<typeof useConnection> }) {
  const { error, refresh } = useSetup();
  // The longest job decides where all three states begin, unless that would cut off a name such as "ElevenLabs".
  const isAligned = jobs.every(({ provider }) => !provider || provider.isLocal || nameOf(provider).length <= SHORT_NAME);
  return (
    <div className={cn("grid", isAligned ? "grid-cols-[auto_auto_minmax(0,1fr)]" : "grid-cols-1")}>
      {jobs.map(({ service, label, section, provider, tone, state }) => (
        <Tooltip key={service} label={state} side="right">
          <button
            type="button"
            aria-label={t("{service}: {state}", { service: tr(label), state })}
            onClick={() => navigate({ page: "settings", section })}
            className={cn(
              "min-h-7 min-w-0 items-center gap-2 rounded-md px-2 py-0.5 text-left text-xs transition-colors duration-150 hover:bg-hover",
              isAligned ? "col-span-full grid grid-cols-subgrid" : "flex",
            )}
          >
            <StatusDot tone={tone} className="size-1.5" />
            <span className="min-w-18.5 text-ink-2">{tr(label)}</span>
            {tone === "warning" ? (
              // Two short lines rather than half a word.
              <span className="min-w-0 flex-1 text-pretty text-warning">{t("Needs setup")}</span>
            ) : (
              <span className="flex min-w-0 flex-1 items-center gap-2">
                <span className="min-w-0 flex-1 truncate">
                  {provider ? shortNameOf(provider) : <span className="text-ink-3">{state}</span>}
                </span>
                {provider && !provider.isLocal && <Cloud className="size-3 shrink-0 text-ink-3" aria-hidden />}
              </span>
            )}
          </button>
        </Tooltip>
      ))}
      <div className="col-span-full mt-1 flex min-h-7 items-center gap-2 border-line border-t px-2 pt-1 text-ink-2 text-xs">
        <StatusDot tone={error ? "warning" : connection.tone} className="size-1.5" />
        <span className="min-w-0 flex-1 text-pretty">{error ? t("Providers could not be checked") : connection.text}</span>
        {error && <IconButton icon={RotateCw} size="sm" label={fromBackend(error.message)} onClick={() => void refresh()} />}
      </div>
    </div>
  );
}

/** Which services do the work, whether they are ready, and whether the internet is needed. */
export function ServiceStatus({ compact }: { compact: boolean }) {
  const jobs = useJobs();
  const connection = useConnection(jobs);
  if (!compact) {
    return (
      <section aria-label={t("Providers")} className="rounded-lg border border-line bg-surface/70 p-1.5 shadow-panel">
        <Details jobs={jobs} connection={connection} />
      </section>
    );
  }
  const problem = jobs.some((job) => job.tone === "warning") || connection.tone === "danger";
  return (
    <div className="relative flex justify-center">
      <Popover
        label={t("Providers")}
        side="right"
        align="end"
        className="w-64 p-1.5"
        trigger={
          <IconButton
            icon={ServerCog}
            label={problem ? t("Providers need attention") : t("Providers")}
            side="right"
          />
        }
      >
        <Details jobs={jobs} connection={connection} />
      </Popover>
      <StatusDot tone={problem ? "warning" : "success"} className="pointer-events-none absolute top-1 right-2 size-1.5" />
    </div>
  );
}
