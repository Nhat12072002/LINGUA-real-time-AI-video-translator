/** Who does the three jobs with the current settings, whether a session runs or not. */
import { chosenService, isLocal, SERVICES } from "@/components/providers/services";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices } from "@/stores/setup";
import type { Connection, ProviderDescriptor, ServiceKind } from "@/types";

export interface UsedService {
  connection: Connection;
  provider: ProviderDescriptor;
  local: boolean;
  /** The privacy settings do not allow it, so its jobs are not done. */
  blocked: boolean;
  jobs: ServiceKind[];
}

/** Every connection that has a job, with its jobs. A job that is switched off does not count. */
export function useUsedServices(): UsedService[] {
  const settings = useSettings((all) => all);
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  const describe = (id: string | undefined): UsedService | undefined => {
    const connection = connections.find((known) => known.id === id);
    const provider = providers.find(({ kind }) => kind === connection?.kind);
    if (!connection || !provider) return undefined;
    const local = isLocal(connection, provider);
    return { connection, provider, local, blocked: settings.privacy.localOnly && !local, jobs: [] };
  };

  const used: UsedService[] = [];
  const needed = requiredServices(settings.features);
  for (const job of SERVICES.filter((service) => needed.includes(service))) {
    const service = describe(chosenService(settings, job).connectionId);
    // The same rule as in the backend: a voice that must not be used gives way to the general choice.
    const own = job === "speech" ? describe(settings.dubbing.voices[settings.translation.targetLanguage]?.connectionId) : undefined;
    const doing = own && !own.blocked ? own : service;
    if (!doing) continue;
    const known = used.find(({ connection }) => connection.id === doing.connection.id);
    if (known) known.jobs.push(job);
    else used.push({ ...doing, jobs: [job] });
  }
  return used;
}
