import { Check, Cloud, Laptop, Server } from "lucide-react";
import { useState } from "react";
import { useLocalModels } from "@/components/models/store";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import type { ProviderDescriptor, ServiceKind } from "@/types";
import { capabilitiesFor } from "./capabilities";
import { languagesOf } from "./language-support";
import { chosenService, describeService, SERVICE_WORDS, SERVICES } from "./services";

const VIEWS = SERVICES.map((service) => ({
  value: service,
  label: SERVICE_WORDS[service].label,
  icon: SERVICE_WORDS[service].icon,
}));

/** The provider of this computer counts the languages of all its models, installed or not. */
function useLanguageCount(service: ServiceKind) {
  const { models } = useLocalModels();
  return (provider: ProviderDescriptor): string => {
    const known = languagesOf(provider, service, (models ?? []).map((model) => ({ ...model, installed: true })));
    return known === null || known.length === 0 ? "Varies" : String(new Set(known).size);
  };
}

function placeOf({ kind, isLocal }: ProviderDescriptor) {
  if (kind === "open_ai_compatible") return { icon: Server, label: "a server of your choice" };
  return isLocal ? { icon: Laptop, label: "on this computer" } : { icon: Cloud, label: "cloud" };
}

const cell = "border-line border-t px-2 py-2.5 text-center last:pr-0";

/** What each provider can do, one job at a time. Everything comes from the descriptions of the providers. */
export function CapabilityMatrix({ service: fixed }: { service?: ServiceKind }) {
  const [chosen, setChosen] = useState<ServiceKind>("recognition");
  const service = fixed ?? chosen;
  const providers = useBackend((backend) => backend.providers);
  const usedKind = useBackend(({ settings, connections }) => {
    const { connectionId } = chosenService(settings, service);
    return connections.find((connection) => connection.id === connectionId)?.kind;
  });
  const countLanguages = useLanguageCount(service);
  const rows = providers.filter((provider) => describeService(provider, service));
  const columns = capabilitiesFor(service, providers);
  return (
    <div className="flex flex-col gap-4">
      {!fixed && (
        <SegmentedControl label="Job" value={service} options={VIEWS} onChange={setChosen} className="self-start" />
      )}
      <div className="overflow-x-auto">
        <table className="w-full border-separate border-spacing-0 text-xs">
          <thead>
            <tr className="align-bottom text-ink-2">
              <th scope="col" className="pr-3 pb-2 text-left font-medium">
                Provider
              </th>
              <th scope="col" className="px-2 pb-2 font-medium last:pr-0">
                Languages
              </th>
              {columns.map(({ key, label }) => (
                <th key={key} scope="col" className="px-2 pb-2 font-medium last:pr-0">
                  {label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((provider) => {
              const place = placeOf(provider);
              return (
                <tr key={provider.kind}>
                  <th scope="row" className="border-line border-t py-2.5 pr-3 text-left font-medium text-ink text-sm">
                    <span className="flex items-center gap-2">
                      <place.icon className="size-3.5 shrink-0 text-ink-3" aria-hidden />
                      <span>
                        {provider.name}
                        <span className="sr-only"> ({place.label})</span>
                        {provider.kind === usedKind && (
                          <span className="block font-normal text-accent text-xs">Selected</span>
                        )}
                      </span>
                    </span>
                  </th>
                  <td className={cn(cell, "text-ink-2 tabular-nums")}>{countLanguages(provider)}</td>
                  {columns.map(({ key }) => (
                    <td key={key} className={cell}>
                      {describeService(provider, service)?.capabilities[key] ? (
                        <>
                          <Check className="inline size-4 text-ink" aria-hidden />
                          <span className="sr-only">Yes</span>
                        </>
                      ) : (
                        <>
                          <span className="inline-block h-px w-2 bg-track align-middle" aria-hidden />
                          <span className="sr-only">No</span>
                        </>
                      )}
                    </td>
                  ))}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <dl className="grid gap-x-8 gap-y-1.5 border-line border-t pt-4 text-xs sm:grid-cols-2">
        {columns.map(({ key, label, meaning }) => (
          <div key={key}>
            <dt className="inline font-medium text-ink-2">{label}. </dt>
            <dd className="inline text-ink-3">{meaning}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
