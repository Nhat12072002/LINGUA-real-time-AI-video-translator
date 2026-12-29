import { fromBackend } from "@/i18n/backend";
import { ipc } from "@/lib/ipc";
import { useAsync } from "@/lib/useAsync";
import type { AppError, Connection, ModelOption, ServiceKind } from "@/types";
import { describeService, hasModels, useProvider } from "./services";

export interface ServiceModelList {
  options: readonly ModelOption[];
  loading: boolean;
  /** The account could not be asked. `options` then are the ones that LINGUA knows. */
  error: AppError | null;
  reload: () => void;
}

/**
 * The models of an account for one job. While the account is asked, and when it cannot be asked, the list
 * holds the models that LINGUA knows. Without a `connection` nobody is asked.
 */
export function useServiceModels(
  kind: Connection["kind"],
  service: ServiceKind,
  connection: Pick<Connection, "id" | "hasKey"> | null,
): ServiceModelList {
  const provider = useProvider(kind);
  const descriptor = describeService(provider, service);
  const usable = connection !== null && (connection.hasKey || !provider?.needsKey);
  const id = usable && descriptor && hasModels(kind, descriptor) ? connection.id : null;
  const { data, error, loading, reload } = useAsync(
    async () => (id === null ? null : ipc.listServiceModels(id, service)),
    [id, service],
  );
  const models = data && data.length > 0 ? data : (descriptor?.models ?? []);
  const options = models.map((model) => ({
    ...model,
    name: model.name === model.id ? model.name : fromBackend(model.name),
    description: fromBackend(model.description),
  }));
  return { options, loading: id !== null && loading, error, reload };
}
