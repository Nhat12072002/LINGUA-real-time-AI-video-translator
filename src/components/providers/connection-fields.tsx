import { ChevronRight, Eye, EyeOff, RotateCw } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import { cn } from "@/lib/cn";
import { Button, IconButton } from "@/components/ui/button";
import { ExternalLink } from "@/components/ui/external-link";
import { Field } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Slider } from "@/components/ui/slider";
import { type Message, msg, plural, sentences, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import type { ProviderDescriptor, ServiceDescriptor } from "@/types";
import { errorText, jobsWithoutModel, MAX_RETRIES, PRESETS, type StoredKey, TIMEOUT_S } from "./connection-form";
import { ModelInput } from "./model-field";
import { PlaceBadge } from "./provider-mark";
import { hasModels, isThisComputer, JOB_WORDS, nameJobs, SERVICES } from "./services";
import type { ConnectionForm } from "./use-connection-form";
import { useServiceModels } from "./use-service-models";

interface PartProps {
  form: ConnectionForm;
  provider: ProviderDescriptor;
}

const KEPT = msg("Kept in the Windows Credential Manager. LINGUA never shows it again.");

const KEY_HELP: Record<StoredKey, Message> = {
  none: KEPT,
  kept: KEPT,
  removed: msg("The key is removed as soon as you save. LINGUA then uses this server without one."),
  foreign: msg("The stored key belongs to another address. LINGUA does not send it to this one, and removes it as soon as you save."),
};

function KeyField({ form, provider }: PartProps) {
  const [visible, setVisible] = useState(false);
  const { draft, storedKey, change } = form;
  const help = KEY_HELP[draft.apiKey ? "none" : storedKey];
  return (
    <Field
      label={t("API key")}
      optional={!provider.needsKey}
      error={form.errors.apiKey}
      help={
        <span className="flex flex-wrap gap-x-3">
          <span className={cn(help !== KEPT && "text-warning")}>{tr(help)}</span>
          {provider.keyUrl && <ExternalLink href={provider.keyUrl}>{t("Create a key")}</ExternalLink>}
        </span>
      }
    >
      <div className="flex items-center gap-2">
        <Input
          type={visible ? "text" : "password"}
          value={draft.apiKey}
          onChange={(apiKey) => change({ apiKey })}
          placeholder={storedKey === "kept" ? t("A key is stored. Enter a new one to replace it") : t("Paste your key")}
          end={
            draft.apiKey && (
              <IconButton
                icon={visible ? EyeOff : Eye}
                size="sm"
                label={visible ? t("Hide the key") : t("Show the key")}
                onClick={() => setVisible(!visible)}
              />
            )
          }
        />
        {!provider.needsKey && (storedKey === "kept" || storedKey === "removed") && (
          <Button className="shrink-0" onClick={() => change({ apiKey: "", removesKey: storedKey === "kept" })}>
            {storedKey === "kept" ? t("Remove the key") : t("Keep the key")}
          </Button>
        )}
      </div>
    </Field>
  );
}

function ServerAddress({ form, provider }: PartProps) {
  const { endpoint } = form.draft;
  const preset = PRESETS.find((known) => known.endpoint === endpoint.trim());
  const choose = (next: (typeof PRESETS)[number]) => {
    const { name } = form.draft;
    // A name that the user has written stays.
    const isOurs = PRESETS.some((known) => known.name === name) || name.startsWith(fromBackend(provider.name));
    const replace = form.saved === null && isOurs;
    form.change({ endpoint: next.endpoint, ...(replace && { name: next.name }) });
  };
  return (
    <>
      <div role="group" aria-label={t("Known servers")} className="flex flex-wrap items-center gap-2">
        {PRESETS.map((known) => (
          <Button
            key={known.name}
            size="sm"
            aria-pressed={known === preset}
            onClick={() => choose(known)}
            className={cn(known === preset && "border-accent")}
          >
            {known.name}
          </Button>
        ))}
      </div>
      <Field
        label={t("Address of the server")}
        error={form.errors.endpoint}
        help={
          <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
            {endpoint.trim() !== "" && <PlaceBadge kind="open_ai_compatible" local={isThisComputer(endpoint)} />}
            <span>{preset ? tr(preset.hint) : t("The part before /models, mostly ending in /v1.")}</span>
          </span>
        }
      >
        <Input
          value={endpoint}
          onChange={(next) => form.change({ endpoint: next })}
          placeholder="http://localhost:8000/v1"
          inputMode="url"
        />
      </Field>
    </>
  );
}

function ModelRow({ form, provider, descriptor }: PartProps & { descriptor: ServiceDescriptor }) {
  const { service } = descriptor;
  // The list belongs to the saved address and key, so other ones have to be saved first.
  const { options, loading, error, reload } = useServiceModels(
    provider.kind,
    service,
    form.accessChanged ? null : form.saved,
  );
  const known = descriptor.models.find((model) => model.id === descriptor.defaultModel);
  return (
    <Field
      label={tr(JOB_WORDS[service].label)}
      help={
        error ? (
          <span className="flex flex-wrap items-center gap-x-2">
            {sentences(t("The list of models could not be loaded."), errorText(error))}
            <Button variant="ghost" size="sm" icon={RotateCw} busy={loading} onClick={reload}>
              {t("Try again")}
            </Button>
          </span>
        ) : loading ? (
          t("Loading the models of the account")
        ) : undefined
      }
    >
      <ModelInput
        value={form.draft.models[service]}
        onChange={(model) => form.change({ models: { ...form.draft.models, [service]: model } })}
        options={options}
        defaultName={fromBackend(known?.name) ?? descriptor.defaultModel ?? undefined}
      />
    </Field>
  );
}

function Models({ form, provider }: PartProps) {
  const services = SERVICES.flatMap(
    (kind) => provider.services.find((s) => s.service === kind && hasModels(provider.kind, s)) ?? [],
  );
  if (services.length === 0) return null;
  const ownServer = provider.kind === "open_ai_compatible";
  const without = jobsWithoutModel(form.draft.models, services.map((s) => s.service));
  return (
    <section aria-label={t("Models")} className="flex flex-col gap-4 border-line border-t pt-5">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 className="font-semibold text-md">{t("Models")}</h3>
          <p className="text-pretty text-ink-2 text-xs">
            {ownServer
              ? t("This server has no default. Choose a model for every job it should do, and leave the others empty.")
              : t("The default is a good choice for live use.")}
          </p>
        </div>
        {ownServer && form.accessChanged && (
          <Button size="sm" busy={form.busy === "saving"} onClick={() => void form.save()}>
            {t("Save and load models")}
          </Button>
        )}
      </div>
      {services.map((descriptor) => (
        <ModelRow key={descriptor.service} form={form} provider={provider} descriptor={descriptor} />
      ))}
      {ownServer && without.length === services.length && (
        <p className="text-warning text-xs">{t("Without a model, this server cannot do any job yet.")}</p>
      )}
      {ownServer && without.length > 0 && without.length < services.length && (
        <p className="text-ink-2 text-xs">{t("Not available with this server: {jobs}.", { jobs: nameJobs(without) })}</p>
      )}
    </section>
  );
}

function Advanced({ open: openFromOutside, children }: { open: boolean; children: ReactNode }) {
  const [openHere, setOpenHere] = useState(false);
  const id = useId();
  // An error inside must be seen.
  const open = openHere || openFromOutside;
  return (
    <section className="border-line border-t pt-4">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpenHere(!open)}
        className="-ml-1 flex items-center gap-1.5 rounded-sm px-1 py-0.5 font-medium text-ink-2 transition-colors duration-150 hover:text-ink"
      >
        <ChevronRight className={cn("size-4 transition-transform duration-150", open && "rotate-90")} aria-hidden />
        {t("Advanced")}
      </button>
      {open && (
        <div id={id} className="mt-4 flex flex-col gap-4">
          {children}
        </div>
      )}
    </section>
  );
}

const seconds = (value: number) => t("{seconds} s", { seconds: value });
const attempts = (value: number) => (value === 0 ? t("Never##no new attempt") : plural(value, "Once", "{count} times"));

/** All fields of a connection. Which ones there are depends on the provider. */
export function ConnectionFields({ form, provider }: PartProps) {
  const { draft, errors, change } = form;
  const ownServer = provider.kind === "open_ai_compatible";
  return (
    <div className="flex flex-col gap-5">
      {ownServer && <ServerAddress form={form} provider={provider} />}
      <KeyField form={form} provider={provider} />
      {provider.needsRegion && (
        <Field
          label={t("Region")}
          error={errors.region}
          help={t("The region of your resource. Not needed when you enter an address of your own under {section}.", {
            section: t("Advanced"),
          })}
        >
          <Input value={draft.region} onChange={(region) => change({ region })} placeholder="westeurope" />
        </Field>
      )}
      <Field label={t("Name")} error={errors.name} help={t("Helps you to tell several accounts apart.")}>
        <Input value={draft.name} onChange={(name) => change({ name })} />
      </Field>
      <Models form={form} provider={provider} />
      <Advanced open={!ownServer && errors.endpoint !== undefined}>
        {provider.customEndpoint && !ownServer && (
          <Field
            label={t("Address")}
            optional
            error={errors.endpoint}
            help={t("Only for a regional address or a server between LINGUA and the provider.")}
          >
            <Input
              value={draft.endpoint}
              onChange={(endpoint) => change({ endpoint })}
              placeholder={provider.defaultEndpoint ?? "https://"}
              inputMode="url"
            />
          </Field>
        )}
        <Field label={t("Give up after")} help={t("How long LINGUA waits for an answer before it reports an error.")}>
          <Slider
            {...TIMEOUT_S}
            value={Math.round(draft.timeoutMs / 1000)}
            onChange={(value) => change({ timeoutMs: value * 1000 })}
            format={seconds}
          />
        </Field>
        <Field
          label={t("Try again##how often, a setting")}
          help={t("LINGUA tries again only after a short disturbance. A wrong key or an empty account is reported at once.")}
        >
          <Slider
            value={draft.maxRetries}
            min={0}
            max={MAX_RETRIES}
            onChange={(maxRetries) => change({ maxRetries })}
            format={attempts}
          />
        </Field>
      </Advanced>
    </div>
  );
}
