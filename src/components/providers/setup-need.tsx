import { Download, KeyRound, Laptop, Pencil, RotateCw, Shuffle, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { TotalProgress, useModelSet } from "@/components/models/download-panel";
import { cancelDownload, useStartDownloads } from "@/components/models/store";
import { UseRules } from "@/components/models/use-rules";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { ExternalLink } from "@/components/ui/external-link";
import { type Message, msg, sentences, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { navigate } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import { chooseVoice } from "@/stores/voices";
import type { Connection, ProviderDescriptor, ServiceKind, ServiceState } from "@/types";
import { ConnectionDialog } from "./connection-dialog";
import { useLanguageProblems } from "./language-support";
import {
  chooseService,
  chosenService,
  describeService,
  isLocal,
  JOB_WORDS,
  joinWords,
  LOCAL_CONNECTION,
  useConnection,
  useProvider,
} from "./services";

export interface SetupNeedProps {
  /** From `useSetup().missing`, or `useSetup().status[service]`. Nothing is drawn when it is ready. */
  state: ServiceState;
  /** `false` where the user already sees the list of providers. */
  offerChoice?: boolean;
  className?: string;
}

/** "This job is not ready": the reason and the shortest way out. */
export function SetupNeed({ state, offerChoice = true, className }: SetupNeedProps) {
  if (state.ready) return null;
  return state.missingModels.length > 0 ? (
    <MissingModels state={state} offerChoice={offerChoice} className={className} />
  ) : (
    <MissingSetup state={state} offerChoice={offerChoice} className={className} />
  );
}

const frame = "rounded-lg border border-warning/30 bg-warning/8 p-3.5";

function Reason({ title, hint }: { title: string; hint?: string | null }) {
  return (
    <div className="flex items-start gap-2.5">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
      <div className="wrap-anywhere min-w-0 flex-1 select-text">
        <p className="font-medium">{title}</p>
        {hint && <p className="text-pretty text-ink-2 text-xs">{hint}</p>}
      </div>
    </div>
  );
}

const NOT_READY: Record<ServiceKind, Message> = {
  recognition: msg("Recognition is not ready."),
  translation: msg("Translation is not ready."),
  speech: msg("Voice is not ready."),
};

function ChooseAnother({ service }: { service: ServiceKind }) {
  return (
    <Button size="sm" icon={Shuffle} onClick={() => navigate({ page: "settings", section: JOB_WORDS[service].section })}>
      {t("Choose another provider")}
    </Button>
  );
}

function MissingModels({ state, offerChoice, className }: SetupNeedProps) {
  const { models, sum, error, reload } = useModelSet(state.missingModels);
  const { starting, start } = useStartDownloads();
  const { checking, refresh } = useSetup();
  if (error && !models) return <ErrorNotice compact error={error} onRetry={() => void reload()} className={className} />;
  const open = models?.filter((model) => !model.installed) ?? [];
  const failed = sum.failed[0]?.error;
  const names = joinWords(open.map((model) => fromBackend(model.name)), "plain");
  const label = tr(NOT_READY[state.service]);
  return (
    <section aria-label={label} className={cn(frame, className)}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <div className="min-w-0 flex-1 basis-56">
          <Reason
            title={fromBackend(failed?.message ?? state.problem?.message) ?? label}
            hint={
              failed
                ? fromBackend(failed.hint)
                : names && t("{models}. Works on this computer, without an account.", { models: names })
            }
          />
        </div>
        {sum.active > 0 ? (
          <Button size="sm" onClick={onFirstClick(() => open.forEach((model) => void cancelDownload(model.id)))}>
            {t("Cancel download")}
          </Button>
        ) : models !== null && open.length === 0 ? (
          // Everything is there by now, only the last check is older.
          <Button size="sm" icon={RotateCw} busy={checking} onClick={() => void refresh()}>
            {t("Check again")}
          </Button>
        ) : (
          <div className="flex flex-wrap gap-2">
            {offerChoice && <ChooseAnother service={state.service} />}
            <Button
              variant="primary"
              size="sm"
              icon={failed ? RotateCw : Download}
              busy={starting || models === null}
              onClick={onFirstClick(() => void start(open.map((model) => model.id)))}
            >
              {failed ? t("Try again") : t("Download {size}", { size: formatBytes(sum.totalBytes - sum.loadedBytes) })}
            </Button>
          </div>
        )}
      </div>
      <UseRules models={open} className="mt-3 pl-6.5" />
      {sum.active > 0 && (
        <div className="mt-3 pl-6.5">
          <TotalProgress sum={sum} />
        </div>
      )}
    </section>
  );
}

interface FixProps {
  state: ServiceState;
  connection: Connection;
  provider: ProviderDescriptor;
  /** `null` when the user has chosen no model of this connection. */
  model: string | null;
}

/** What the user can do about a connection. A key that is right does not help an account without credit. */
function Fix({ state: { service, problem }, connection, provider, model }: FixProps) {
  const [editing, setEditing] = useState(false);
  const { checking, refresh } = useSetup();
  const code = problem?.code;
  if (code === "unsupported_language" || (code === "not_found" && model !== null)) {
    // Neither another key nor another check teaches a model a language.
    return model === null ? null : (
      <Button size="sm" variant="primary" onClick={() => void chooseService(service, { connectionId: connection.id, model: null })}>
        {connection.id === LOCAL_CONNECTION ? t("Choose the model automatically") : t("Use the default model")}
      </Button>
    );
  }
  if (problem?.retryable || connection.builtin) {
    return (
      <Button size="sm" icon={RotateCw} busy={checking} onClick={() => void refresh()}>
        {t("Check again")}
      </Button>
    );
  }
  if (code === "quota_exceeded") {
    return provider.keyUrl ? <ExternalLink href={provider.keyUrl}>{t("Go to your account")}</ExternalLink> : null;
  }
  const aboutKey = code === "missing_api_key" || code === "invalid_api_key";
  return (
    <>
      <Button size="sm" variant="primary" icon={aboutKey ? KeyRound : Pencil} onClick={() => setEditing(true)}>
        {code === "missing_api_key"
          ? t("Enter a key")
          : aboutKey
            ? t("Change the key")
            : t("Set up {name}", { name: connection.name })}
      </Button>
      <ConnectionDialog open={editing} onOpenChange={setEditing} connection={connection} />
    </>
  );
}

function MissingSetup({ state, offerChoice, className }: SetupNeedProps) {
  const { service, problem } = state;
  const choice = useSettings((settings) => chosenService(settings, service));
  // A chosen voice brings its own provider, and only the backend knows whether that one speaks.
  const connection = useConnection(state.provider?.connectionId ?? choice.connectionId);
  const provider = useProvider(connection?.kind);
  const model = connection?.id === choice.connectionId ? choice.model : null;
  const whoKnows = useLanguageProblems(provider, service, model).map(({ help }) => help);
  const reason = fromBackend(problem?.hint);
  const hint = problem?.code === "unsupported_language" ? sentences(reason, ...whoKnows) : reason;
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const localProvider = useProvider("local");
  const blocked = localOnly && connection !== undefined && !isLocal(connection, provider);
  const canUseLocal = connection?.id !== LOCAL_CONNECTION && describeService(localProvider, service) !== undefined;
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const voice = useSettings((settings) => settings.dubbing.voices[target]);
  const switchToLocal = () => {
    void chooseService(service, { connectionId: LOCAL_CONNECTION, model: null });
    // With its voice, the provider would go on speaking.
    if (service === "speech" && voice?.connectionId === connection?.id) void chooseVoice(target, null);
  };
  const label = tr(NOT_READY[service]);
  return (
    <section aria-label={label} className={cn(frame, className)}>
      <Reason
        title={fromBackend(problem?.message) ?? label}
        // The button next to it says the same.
        hint={problem?.code === "missing_api_key" ? null : hint}
      />
      <div className="mt-3 flex flex-wrap items-center gap-2 pl-6.5 empty:hidden">
        {blocked ? (
          <Button size="sm" onClick={() => navigate({ page: "settings", section: "privacy" })}>
            {t("Privacy settings")}
          </Button>
        ) : (
          connection && provider && <Fix state={state} connection={connection} provider={provider} model={model} />
        )}
        {canUseLocal && (
          <Button size="sm" icon={Laptop} onClick={switchToLocal}>
            {t("Use this computer")}
          </Button>
        )}
        {offerChoice && <ChooseAnother service={service} />}
      </div>
    </section>
  );
}
