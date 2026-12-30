import { Check, Cloud, Laptop, Server } from "lucide-react";
import { useState } from "react";
import { useLocalModels } from "@/components/models/store";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { formatNumber } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { ProviderDescriptor, ServiceKind } from "@/types";
import { capabilitiesFor } from "./capabilities";
import { languagesOf } from "./language-support";
import { chosenService, describeService, JOB_WORDS, SERVICES } from "./services";

/** The provider of this computer counts the languages of all its models, installed or not. */
function useLanguageCount(service: ServiceKind) {
  const { models } = useLocalModels();
  return (provider: ProviderDescriptor): string => {
    const known = languagesOf(provider, service, (models ?? []).map((model) => ({ ...model, installed: true })));
    return known === null || known.length === 0 ? t("Varies") : formatNumber(new Set(known).size);
  };
}

function placeOf({ kind, isLocal }: ProviderDescriptor) {
  if (kind === "open_ai_compatible") return { icon: Server, label: t("a server of your choice") };
  return isLocal ? { icon: Laptop, label: t("on this computer") } : { icon: Cloud, label: t("cloud") };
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
  const views = SERVICES.map((value) => ({ value, label: tr(JOB_WORDS[value].label), icon: JOB_WORDS[value].icon }));
  return (
    <div className="flex flex-col gap-4">
      {!fixed && (
        <SegmentedControl label={t("Job")} value={service} options={views} onChange={setChosen} className="self-start" />
      )}
      {/* "relative" keeps the words for screen readers inside, or the whole page could be moved sideways. */}
      <div className="relative overflow-x-auto">
        <table className="w-full border-separate border-spacing-0 text-xs">
          <thead>
            <tr className="align-bottom text-ink-2">
              <th scope="col" className="pr-3 pb-2 text-left font-medium">
                {t("Provider")}
              </th>
              <th scope="col" className="px-2 pb-2 font-medium last:pr-0">
                {t("Languages")}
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
                        {fromBackend(provider.name)}
                        <span className="sr-only"> ({place.label})</span>
                        {provider.kind === usedKind && (
                          <span className="block font-normal text-accent text-xs">{t("Selected")}</span>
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
                          <span className="sr-only">{t("Yes")}</span>
                        </>
                      ) : (
                        <>
                          <span className="inline-block h-px w-2 bg-track align-middle" aria-hidden />
                          <span className="sr-only">{t("No")}</span>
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
            <dt className="mr-1.5 inline font-medium text-ink-2">{label}</dt>
            <dd className="inline text-ink-3">{meaning}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
