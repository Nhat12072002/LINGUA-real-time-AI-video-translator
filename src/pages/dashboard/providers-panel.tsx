import { describeState, type StateWords } from "@/components/providers/connection-state";
import { ProviderMark } from "@/components/providers/provider-mark";
import { capitalize, chosenService, connectionName, JOB_WORDS, nameJobs } from "@/components/providers/services";
import { StatusDot } from "@/components/ui/badge";
import { Panel } from "@/components/ui/panel";
import { plural, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";
import type { Connection, ServiceKind } from "@/types";
import { More } from "./more";

/** The accounts of the user and everything that does a job right now. */
export function ProvidersPanel() {
  const settings = useSettings((all) => all);
  const connections = useBackend((backend) => backend.connections);
  const { status } = useSetup();
  const { status: engine, running } = useSession();
  // A running session knows best. Otherwise the last check does: the voice of a language can belong to another
  // provider than the general choice.
  const workerOf = (service: ServiceKind) =>
    (running && engine[service]?.connectionId) ||
    (status?.[service].provider?.connectionId ?? chosenService(settings, service).connectionId);
  const jobs = requiredServices(running ? engine.features : settings.features);
  const shown = connections
    .map((connection) => ({ connection, jobs: jobs.filter((service) => workerOf(service) === connection.id) }))
    .filter((entry) => entry.jobs.length > 0 || !entry.connection.builtin);
  return (
    <Panel
      title={t("Providers")}
      padded={false}
      actions={<More label={t("Manage")} to={{ page: "settings", section: "translation" }} />}
    >
      <ul className="p-1.5">
        {shown.map((entry) => (
          <Row key={entry.connection.id} {...entry} />
        ))}
      </ul>
    </Panel>
  );
}

const TEXT = { success: "text-ink-2", neutral: "text-ink-3", warning: "text-warning", danger: "text-danger" };

/** The check of the current jobs is newer than the last test of the connection, and knows about missing models. */
function useWords(connection: Connection, jobs: readonly ServiceKind[]): Pick<StateWords, "label" | "detail"> & { tone: keyof typeof TEXT } {
  const { status } = useSetup();
  const { status: engine, running } = useSession();
  // The session goes on without it, whatever the last check said.
  const missing = running ? jobs.filter((service) => engine[service] === null) : [];
  if (missing.length > 0) {
    const label =
      missing.length < jobs.length
        ? plural(missing.length, "{jobs} not available", "{jobs} not available", {
            jobs: capitalize(nameJobs(missing)),
          })
        : t("Not available");
    return { tone: "neutral", label, detail: null };
  }
  const states = jobs.flatMap((service) => status?.[service] ?? []);
  if (states.length > 0 && states.every((state) => state.provider?.connectionId === connection.id)) {
    const problem = states.find((state) => !state.ready);
    if (problem) return { tone: "warning", label: t("Not ready"), detail: fromBackend(problem.problem?.message) };
    return { tone: "success", label: t("Ready"), detail: null };
  }
  const { tone, label, detail } = describeState(connection);
  return { tone: tone === "accent" || tone === "teal" ? "neutral" : tone, label, detail };
}

function Row({ connection, jobs }: { connection: Connection; jobs: readonly ServiceKind[] }) {
  const { tone, label, detail } = useWords(connection, jobs);
  const [first] = jobs;
  const section = first ? JOB_WORDS[first].section : "translation";
  return (
    <li>
      <button
        type="button"
        title={detail ?? undefined}
        onClick={() => navigate({ page: "settings", section })}
        className="flex w-full items-center gap-3 rounded-md px-3.5 py-2 text-left transition-colors duration-150 ease-out hover:bg-hover"
      >
        <ProviderMark kind={connection.kind} name={connection.name} className="size-8" />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{connectionName(connection)}</span>
          <span className="block text-pretty text-ink-3 text-xs">
            {jobs.length > 0 ? capitalize(nameJobs(jobs)) : t("Not in use")}
          </span>
        </span>
        <span className={cn("flex shrink-0 items-center gap-1.5 text-xs", TEXT[tone])}>
          <StatusDot tone={tone} className="size-1.5" />
          {label}
        </span>
      </button>
    </li>
  );
}
