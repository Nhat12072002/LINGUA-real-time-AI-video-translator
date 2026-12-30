import { Pencil } from "lucide-react";
import { useState } from "react";
import { totalSize } from "@/components/models/describe";
import { useLocalModels } from "@/components/models/store";
import { StatusDot } from "@/components/ui/badge";
import { Button, IconButton } from "@/components/ui/button";
import { plural, t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { formatBytes, formatLatency, formatRelativeDate } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { useSettings } from "@/stores/settings";
import type { Connection, ConnectionTest } from "@/types";
import { useShallow } from "zustand/react/shallow";
import { ConnectionDialog } from "./connection-dialog";
import { draftOf, toInput } from "./connection-form";
import { describeState, type StateWords } from "./connection-state";
import { DeleteConnection } from "./delete-connection";
import { PlaceBadge, ProviderMark } from "./provider-mark";
import {
  connectionName,
  describeService,
  isLocal,
  jobsOf,
  LOCAL_CONNECTION,
  nameJobs,
  SERVICES,
  useProvider,
} from "./services";

/** The models on this computer have no key and no server, so their state is what is installed. */
function useLocalState(): StateWords {
  const { models } = useLocalModels();
  if (models === null) return { tone: "neutral", label: t("Checking"), detail: null };
  const installed = models.filter((model) => model.installed);
  if (installed.length === 0) {
    return { tone: "warning", label: t("No models yet"), detail: t("Download a model to start.") };
  }
  return {
    tone: "success",
    label: plural(installed.length, "{count} model installed", "{count} models installed"),
    detail: t("Space used on the disk: {size}.", { size: formatBytes(totalSize(installed)) }),
  };
}

function useTest(connection: Connection) {
  const [result, setResult] = useState<{ test: ConnectionTest; of: Connection } | null>(null);
  const [testing, setTesting] = useState(false);
  const run = async () => {
    setTesting(true);
    setResult(null);
    try {
      setResult({ test: await ipc.testConnection(toInput(draftOf(connection))), of: connection });
    } catch (error) {
      showError(error);
    } finally {
      setTesting(false);
    }
  };
  // After an edit the answer says nothing any more. A new time of the last check is no edit.
  const current = result && toKey(result.of) === toKey(connection) ? result.test : null;
  return { result: current, testing, run };
}

const toKey = (connection: Connection) => JSON.stringify([toInput(draftOf(connection)), connection.hasKey]);

interface RowStateProps {
  state: StateWords;
  latencyMs: number | null;
  checkedAt: number | null;
}

function RowState({ state, latencyMs, checkedAt }: RowStateProps) {
  return (
    <p className="wrap-anywhere select-text text-pretty text-ink-2 text-xs">
      <span
        className={cn(
          "mr-1.5 font-medium",
          { neutral: "text-ink-2", accent: "", teal: "", success: "text-success", warning: "text-warning", danger: "text-danger" }[state.tone],
        )}
      >
        <StatusDot tone={state.tone} className="mr-1.5 size-1.5 align-middle" />
        {state.label}
      </span>
      {state.detail && `${state.detail} `}
      {latencyMs !== null && t("Answered in {time}.", { time: formatLatency(latencyMs) })}
      {latencyMs === null && checkedAt !== null && (
        <span className="text-ink-3">{t("Checked: {date}", { date: inSentence(formatRelativeDate(checkedAt)) })}</span>
      )}
    </p>
  );
}

/** One account or server: what it can do, what it does, whether it works. */
export function ConnectionRow({ connection }: { connection: Connection }) {
  const [editing, setEditing] = useState(false);
  const provider = useProvider(connection.kind);
  const selected = useSettings(useShallow((settings) => jobsOf(settings, connection.id)));
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const { result, testing, run } = useTest(connection);
  const localState = useLocalState();
  const isModels = connection.id === LOCAL_CONNECTION;
  const local = isLocal(connection, provider);
  const blocked = localOnly && !local;
  const others = SERVICES.filter((service) => !selected.includes(service) && describeService(provider, service));
  const name = connectionName(connection);

  const state: StateWords = blocked
    ? { tone: "neutral", label: t("Not allowed"), detail: t("Your privacy settings keep everything on this computer.") }
    : isModels
      ? localState
      : describeState(connection, result);

  return (
    <li className="flex items-start gap-3.5 border-line border-t px-5 py-4 first:border-t-0">
      <ProviderMark kind={connection.kind} name={connection.name} />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
          <h3 className="wrap-anywhere min-w-0 font-medium">{name}</h3>
          <PlaceBadge kind={connection.kind} local={local} />
        </div>
        <p className="text-ink-2 text-xs">
          {selected.length > 0 && (
            <span className="text-ink">{t("Selected for {jobs}.", { jobs: nameJobs(selected) })} </span>
          )}
          {others.length > 0 &&
            (selected.length > 0
              ? t("Also available for {jobs}.", { jobs: nameJobs(others) })
              : t("Available for {jobs}.", { jobs: nameJobs(others) }))}
        </p>
        <RowState state={state} latencyMs={blocked ? null : (result?.latencyMs ?? null)} checkedAt={blocked || isModels ? null : connection.checkedAt} />
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {!isModels && !blocked && (
          <Button
            size="sm"
            busy={testing}
            aria-label={t("Test {name}", { name })}
            onClick={() => void run()}
            className={cn(!connection.builtin && "mr-1")}
          >
            {t("Test")}
          </Button>
        )}
        {!connection.builtin && (
          <>
            <IconButton icon={Pencil} label={t("Edit {name}", { name })} onClick={() => setEditing(true)} />
            <DeleteConnection connection={connection} />
            <ConnectionDialog open={editing} onOpenChange={setEditing} connection={connection} />
          </>
        )}
      </div>
    </li>
  );
}
