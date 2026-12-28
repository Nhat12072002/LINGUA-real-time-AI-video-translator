import { Cloud, RotateCw, ServerCog } from "lucide-react";
import { useSyncExternalStore } from "react";
import { IconButton } from "@/components/ui/button";
import { StatusDot, type Tone } from "@/components/ui/badge";
import { Popover } from "@/components/ui/popover";
import { Tooltip } from "@/components/ui/tooltip";
import { useBackend } from "@/stores/backend";
import { navigate, type SettingsSection } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";
import type { ActiveService, ServiceKind } from "@/types";

const JOBS: { service: ServiceKind; label: string; section: SettingsSection }[] = [
  { service: "recognition", label: "Recognition", section: "recognition" },
  { service: "translation", label: "Translation", section: "translation" },
  { service: "speech", label: "Voice", section: "speech" },
];

interface Job {
  service: ServiceKind;
  label: string;
  section: SettingsSection;
  provider: ActiveService | null;
  tone: Tone;
  /** One sentence for the tooltip and for screen readers. */
  state: string;
}

const describe = ({ name, model, isLocal }: ActiveService) =>
  `${model ? `${name}, ${model}` : name}${isLocal ? "" : " (cloud)"}`;

/** A running session tells what it uses. Without one, the last check tells what it would use. */
function useJobs(): Job[] {
  const { status: engine, running } = useSession();
  const { status: setup, checking } = useSetup();
  const features = useSettings((settings) => settings.features);
  const needed = requiredServices(running ? engine.features : features);
  return JOBS.map((job) => {
    const state = setup?.[job.service];
    const provider = (running ? engine[job.service] : null) ?? state?.provider ?? null;
    if (!needed.includes(job.service)) return { ...job, provider: null, tone: "neutral", state: "Switched off" };
    if (running && engine[job.service]) {
      return { ...job, provider, tone: "success", state: provider ? `In use: ${describe(provider)}` : "In use" };
    }
    // The session goes on without it, whatever the last check said. It is loading, or a notice has told why.
    if (running) return { ...job, provider, tone: "neutral", state: "Not available at the moment" };
    if (!state) return { ...job, provider, tone: "neutral", state: checking ? "Checking" : "Not checked" };
    if (state.ready) return { ...job, provider, tone: "success", state: provider ? `Ready: ${describe(provider)}` : "Ready" };
    return { ...job, provider, tone: "warning", state: state.problem?.message ?? "Not ready" };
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
  if (!cloud) return { tone: "success", text: "Works without internet" };
  // The session really talks to the services. What Windows reports is only a guess.
  const offline = running ? status.offline || measured === "offline" : !computerOnline;
  return offline ? { tone: "danger", text: "No internet connection" } : { tone: "success", text: "Online" };
}

function Details({ jobs, connection }: { jobs: Job[]; connection: ReturnType<typeof useConnection> }) {
  const { error, refresh } = useSetup();
  return (
    <div className="flex flex-col">
      {jobs.map(({ service, label, section, provider, tone, state }) => (
        <Tooltip key={service} label={state} side="right">
          <button
            type="button"
            aria-label={`${label}: ${state}`}
            onClick={() => navigate({ page: "settings", section })}
            className="flex h-7 min-w-0 items-center gap-2 rounded-md px-2 text-left text-xs transition-colors duration-150 hover:bg-hover"
          >
            <StatusDot tone={tone} className="size-1.5" />
            <span className="w-18.5 shrink-0 text-ink-2">{label}</span>
            <span className="min-w-0 flex-1 truncate">
              {tone === "warning" && <span className="text-warning">Needs setup</span>}
              {tone !== "warning" && (provider?.name ?? <span className="text-ink-3">{state}</span>)}
            </span>
            {tone !== "warning" && provider && !provider.isLocal && <Cloud className="size-3 shrink-0 text-ink-3" aria-hidden />}
          </button>
        </Tooltip>
      ))}
      <div className="mt-1 flex h-7 items-center gap-2 border-line border-t px-2 pt-1 text-ink-2 text-xs">
        <StatusDot tone={error ? "warning" : connection.tone} className="size-1.5" />
        <span className="flex-1 truncate">{error ? "Providers could not be checked" : connection.text}</span>
        {error && <IconButton icon={RotateCw} size="sm" label={error.message} onClick={() => void refresh()} />}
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
      <section aria-label="Providers" className="rounded-lg border border-line bg-surface/70 p-1.5 shadow-panel">
        <Details jobs={jobs} connection={connection} />
      </section>
    );
  }
  const problem = jobs.some((job) => job.tone === "warning") || connection.tone === "danger";
  return (
    <div className="relative flex justify-center">
      <Popover
        label="Providers"
        side="right"
        align="end"
        className="w-64 p-1.5"
        trigger={<IconButton icon={ServerCog} label={problem ? "Providers need attention" : "Providers"} side="right" />}
      >
        <Details jobs={jobs} connection={connection} />
      </Popover>
      <StatusDot tone={problem ? "warning" : "success"} className="pointer-events-none absolute top-1 right-2 size-1.5" />
    </div>
  );
}
