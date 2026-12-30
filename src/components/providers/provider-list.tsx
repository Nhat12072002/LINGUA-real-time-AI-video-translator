import { ChevronRight, Laptop } from "lucide-react";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import type { ProviderDescriptor, ServiceKind } from "@/types";
import { PrivacyNote, ProviderMark } from "./provider-mark";
import { capitalize, nameJobs, SERVICES } from "./services";

/** In the order of the pipeline, not of the descriptor. */
const jobs = (provider: ProviderDescriptor) =>
  SERVICES.filter((service) => provider.services.some((descriptor) => descriptor.service === service));

export interface ProviderListProps {
  /** Only providers that can do this job. */
  service?: ServiceKind;
  onChoose: (provider: ProviderDescriptor) => void;
}

/** The first step of a new connection: what each provider can do, and what is sent to it. */
export function ProviderList({ service, onChoose }: ProviderListProps) {
  const providers = useBackend((backend) => backend.providers);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  // The ones of this computer exist already and need no account.
  const offered = providers.filter((p) => !p.isLocal && (!service || jobs(p).includes(service)));
  return (
    <div className="flex flex-col gap-4">
      <p className="flex items-start gap-2 text-pretty rounded-md bg-hover px-3 py-2.5 text-ink-2 text-xs">
        <Laptop className="mt-0.5 size-3.5 shrink-0" aria-hidden />
        {localOnly
          ? t("Your privacy settings keep everything on this computer. Until you change them, only a server on this computer can be used.")
          : t("You do not need a provider. LINGUA can recognise, translate and speak with models on this computer. A provider can add more languages, other voices or more speed.")}
      </p>
      <ul className="flex flex-col gap-2">
        {offered.map((provider) => {
          const blocked = localOnly && provider.kind !== "open_ai_compatible";
          return (
            <li key={provider.kind}>
              <button
                type="button"
                disabled={blocked}
                onClick={() => onChoose(provider)}
                className="group flex w-full items-start gap-3.5 rounded-lg border border-line-strong bg-raised p-3.5 text-left transition-colors duration-150 hover:bg-hover disabled:opacity-45"
              >
                <ProviderMark kind={provider.kind} name={provider.name} />
                <span className="min-w-0 flex-1">
                  <span className="flex flex-wrap items-baseline justify-between gap-x-3">
                    <span className="font-semibold text-md">{fromBackend(provider.name)}</span>
                    <span className="text-ink-2 text-xs">{capitalize(nameJobs(jobs(provider)))}</span>
                  </span>
                  <span className="mt-0.5 block text-pretty text-ink-2">{fromBackend(provider.summary)}</span>
                  <PrivacyNote local={false} text={fromBackend(provider.privacyNote)} className="mt-2" />
                </span>
                <ChevronRight
                  className="size-4 shrink-0 self-center text-ink-3 transition-colors duration-150 group-hover:text-ink"
                  aria-hidden
                />
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
