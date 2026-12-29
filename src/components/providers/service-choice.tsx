import { Check, Plus, TriangleAlert } from "lucide-react";
import { RadioGroup } from "radix-ui";
import { useState } from "react";
import { QUICK_TRANSLATION } from "@/components/models/local-translation";
import { useLocalModels } from "@/components/models/store";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Select, type SelectOption } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { interfaceLanguage, type Message, msg, plural, rich, sentences, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import type { Connection, LocalModel, ProviderDescriptor, ServiceDescriptor, ServiceKind, ServiceState } from "@/types";
import { capabilitiesFor } from "./capabilities";
import { useChosenCapabilities } from "./chosen-capabilities";
import { ConnectionDialog } from "./connection-dialog";
import { errorText } from "./connection-form";
import { describeState } from "./connection-state";
import { DetectedLanguages } from "./detected-languages";
import { modelsFor, useDetectedLanguages, useDetectionWarning, useLanguageProblems } from "./language-support";
import { ModelInput } from "./model-field";
import { PlaceBadge, PrivacyNote, ProviderMark } from "./provider-mark";
import {
  canDo,
  chooseService,
  chosenService,
  connectionName,
  describeService,
  hasModels,
  isLocal,
  joinWords,
} from "./services";
import { SetupNeed } from "./setup-need";
import { useServiceModels } from "./use-service-models";

interface Option {
  connection: Connection;
  provider: ProviderDescriptor;
  descriptor: ServiceDescriptor;
}

type PartProps = Option & { service: ServiceKind };

const LABELS: Record<ServiceKind, Message> = {
  recognition: msg("Provider for recognition"),
  translation: msg("Provider for translation"),
  speech: msg("Provider for voice"),
};

/** The packs of the quick translation belong together, so they are one choice. */
function localChoices(models: readonly LocalModel[]): SelectOption<string>[] {
  const packs = models.filter(({ kind }) => kind === "quick_translation");
  const installed = packs.filter((pack) => pack.installed).length;
  const choices = models
    .filter((entry) => !packs.includes(entry))
    .map((entry) => ({
      value: entry.id,
      label: fromBackend(entry.name),
      description: entry.installed
        ? t("Installed")
        : t("Not installed, {size}", { size: formatBytes(entry.downloadBytes) }),
    }));
  if (packs.length === 0) return choices;
  const description =
    installed === 0
      ? t("Always the small packs, no pack is installed")
      : plural(
          installed,
          "Always the small packs, {count} pack is installed",
          "Always the small packs, {count} packs are installed",
        );
  return [...choices, { value: QUICK_TRANSLATION, label: t("Quick translation"), description }];
}

/** One of the models on this computer. With only one there is nothing to choose. */
function LocalModelField({ service, model }: { service: ServiceKind; model: string | null }) {
  const { models } = useLocalModels();
  const choices = localChoices(modelsFor(service, models ?? []));
  // Every voice belongs to a model, so there the voice decides.
  if (service === "speech" || choices.length < 2) return null;
  return (
    <Field label={t("Model")}>
      <Select
        value={model}
        onChange={(next) => void chooseService(service, { connectionId: "local", model: next })}
        options={[
          {
            value: null,
            label: t("Automatic"),
            description:
              service === "translation"
                ? t("The small packs where they are good enough, the large model for the rest")
                : t("The best installed model for the spoken language"),
          },
          ...choices,
        ]}
      />
    </Field>
  );
}

function CloudModelField({ service, connection, descriptor, model }: PartProps & { model: string | null }) {
  const { options, loading, error } = useServiceModels(connection.kind, service, connection);
  const ownDefault = connection.models[service] ?? descriptor.defaultModel;
  const defaultName = options.find((option) => option.id === ownDefault)?.name ?? ownDefault ?? undefined;
  return (
    <Field
      label={t("Model")}
      help={
        error
          ? sentences(t("The list of the account could not be loaded."), errorText(error))
          : loading
            ? t("Loading the models of the account")
            : undefined
      }
    >
      <ModelInput
        value={model}
        options={options}
        defaultName={defaultName}
        commitOnBlur
        onChange={(next) => void chooseService(service, { connectionId: connection.id, model: next })}
      />
    </Field>
  );
}

/** Only German writes nouns with a capital letter in the middle of a line. */
const small = (label: string) => (interfaceLanguage() === "de" ? label : label.toLowerCase());

function CapabilityLine({ service }: { service: ServiceKind }) {
  const providers = useBackend((backend) => backend.providers);
  const capabilities = useChosenCapabilities(service);
  const detected = useDetectedLanguages();
  const all = capabilitiesFor(service, providers);
  const has = all.filter(({ key }) => capabilities?.[key]);
  const lacks = all.filter(({ key }) => !capabilities?.[key]);
  return (
    <p className="flex flex-wrap gap-x-4 gap-y-1 text-xs">
      {has.map(({ key, label, meaning }) => (
        <span key={key} title={meaning} className="inline-flex items-center gap-1.5">
          <Check className="size-3.5 text-ink-2" aria-hidden />
          {key === "languageDetection" && detected ? (
            <span>{rich("Detects {languages}", { languages: <DetectedLanguages codes={detected} /> })}</span>
          ) : (
            label
          )}
        </span>
      ))}
      {lacks.length > 0 && (
        <span className="text-ink-3">
          {t("Without: {capabilities}", { capabilities: joinWords(lacks.map(({ label }) => small(label)), "plain") })}
        </span>
      )}
    </p>
  );
}

/**
 * What the last check says about this connection. It can be about another one: about the provider that was selected
 * before, or about the one of the chosen voice.
 */
function useAnswer(service: ServiceKind, connection: Connection): ServiceState | null {
  const state = useSetup().status?.[service];
  return state && (!state.provider || state.provider.connectionId === connection.id) ? state : null;
}

/** What the selected provider means for the user. */
function Details(props: PartProps) {
  const { service, connection, provider, descriptor } = props;
  const model = useSettings((settings) => chosenService(settings, service).model);
  const { error, refresh } = useSetup();
  const state = useAnswer(service, connection);
  const problems = useLanguageProblems(provider, service, model);
  const detection = useDetectionWarning();
  const warnings = [
    // `SetupNeed` says the same, with the reason of the backend.
    ...(state?.problem?.code === "unsupported_language" ? [] : problems.map(({ reason, help }) => sentences(reason, help))),
    ...(service === "recognition" && detection ? [detection] : []),
  ];
  return (
    <div className="flex flex-col gap-3.5 pb-4">
      {error && <ErrorNotice compact error={error} onRetry={() => void refresh()} />}
      {state && <SetupNeed state={state} offerChoice={false} />}
      {warnings.map((warning) => (
        <p key={warning} className="flex items-start gap-2 text-pretty text-warning text-xs">
          <TriangleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
          {warning}
        </p>
      ))}
      <div className="max-w-96 empty:hidden">
        {provider.kind === "local" ? (
          <LocalModelField service={service} model={model} />
        ) : (
          hasModels(provider.kind, descriptor) && <CloudModelField key={connection.id} {...props} model={model} />
        )}
      </div>
      <CapabilityLine service={service} />
      <PrivacyNote local={isLocal(connection, provider)} text={fromBackend(provider.privacyNote)} />
    </div>
  );
}

function StateMark({ service, connection, selected }: PartProps & { selected: boolean }) {
  const { checking } = useSetup();
  const state = useAnswer(service, connection);
  if (selected && checking) return <Spinner label={t("Checking")} className="text-ink-3 [&_svg]:size-3.5" />;
  if (selected && state) {
    return state.ready ? (
      <span className="text-success text-xs">{t("Ready")}</span>
    ) : (
      <span className="text-warning text-xs">{t("Not ready")}</span>
    );
  }
  const { tone, label } = describeState(connection);
  return tone === "warning" || tone === "danger" ? (
    <span className={cn("text-xs", tone === "danger" ? "text-danger" : "text-warning")}>{label}</span>
  ) : null;
}

export interface ServiceChoiceProps {
  service: ServiceKind;
}

/**
 * Who does one job, and with which model. Every change is saved at once.
 * The rows reach the edges: put it into `<Panel title="…" padded={false}>`.
 */
export function ServiceChoice({ service }: ServiceChoiceProps) {
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const selectedId = useSettings((settings) => chosenService(settings, service).connectionId);
  const [adding, setAdding] = useState(false);

  const options = connections.flatMap((connection): Option[] => {
    const provider = providers.find((entry) => entry.kind === connection.kind);
    const descriptor = describeService(provider, service);
    return provider && descriptor ? [{ connection, provider, descriptor }] : [];
  });
  const allowed = (connection: Connection, provider?: ProviderDescriptor) => !localOnly || isLocal(connection, provider);
  const select = (connectionId: string) => void chooseService(service, { connectionId, model: null });

  return (
    <div>
      {!options.some(({ connection }) => connection.id === selectedId) && (
        <p className="border-line border-b px-5 py-3.5 text-warning text-xs">
          {t("The selected provider does not exist any more. Choose another one.")}
        </p>
      )}
      <RadioGroup.Root aria-label={tr(LABELS[service])} value={selectedId} onValueChange={select}>
        {options.map((option) => {
          const { connection, provider } = option;
          const selected = connection.id === selectedId;
          const blocked = !allowed(connection, provider);
          return (
            <div key={connection.id} className="border-line border-t px-5 first:border-t-0">
              <RadioGroup.Item
                value={connection.id}
                disabled={blocked}
                className="group flex w-full items-center gap-3.5 rounded-md py-3.5 text-left focus-visible:outline-offset-0"
              >
                <span className="flex size-4 shrink-0 items-center justify-center rounded-full border border-track transition-colors duration-150 group-enabled:group-hover:border-ink-2 group-data-[state=checked]:border-accent-solid group-data-[state=checked]:bg-accent-solid">
                  <RadioGroup.Indicator className="size-1.5 rounded-full bg-white" />
                </span>
                <ProviderMark kind={connection.kind} name={connection.name} className={cn(blocked && "opacity-50")} />
                <span className="min-w-0 flex-1">
                  <span className={cn("flex flex-wrap items-center gap-x-2.5 gap-y-1", blocked && "opacity-50")}>
                    <span className="wrap-anywhere min-w-0 font-medium">{connectionName(connection)}</span>
                    <PlaceBadge kind={connection.kind} local={isLocal(connection, provider)} />
                  </span>
                  <span className={cn("mt-0.5 block text-pretty text-ink-2 text-xs", !selected && "line-clamp-2")}>
                    {blocked
                      ? t("Not allowed: your privacy settings keep everything on this computer.")
                      : fromBackend(provider.summary)}
                  </span>
                </span>
                <StateMark {...option} service={service} selected={selected} />
              </RadioGroup.Item>
              {selected && (
                <div className="pl-20">
                  <Details {...option} service={service} />
                </div>
              )}
            </div>
          );
        })}
      </RadioGroup.Root>
      <div className="border-line border-t px-5 py-2.5">
        <Button variant="ghost" size="sm" icon={Plus} className="-ml-2.5" onClick={() => setAdding(true)}>
          {t("Add a provider")}
        </Button>
      </div>
      <ConnectionDialog
        open={adding}
        onOpenChange={setAdding}
        service={service}
        // Somebody who adds a provider here wants it to do this job.
        onSaved={(connection) => {
          const provider = providers.find((entry) => entry.kind === connection.kind);
          if (allowed(connection, provider) && canDo(connection, provider, service)) select(connection.id);
        }}
      />
    </div>
  );
}
