/** What the chosen provider of a job can do right now. On this computer that depends on the models that work. */
import { useSettings } from "@/stores/settings";
import type { Capabilities, ServiceKind } from "@/types";
import { useDetectedLanguages } from "./language-support";
import { chosenService, describeService, useConnection, useProvider } from "./services";

/** `undefined` for a provider that LINGUA does not know. */
export function useChosenCapabilities(service: ServiceKind): Capabilities | undefined {
  const { connectionId } = useSettings((settings) => chosenService(settings, service));
  const provider = useProvider(useConnection(connectionId)?.kind);
  const detected = useDetectedLanguages();
  const capabilities = describeService(provider, service)?.capabilities;
  if (!capabilities || service !== "recognition") return capabilities;
  return { ...capabilities, languageDetection: detected === null || detected.length > 0 };
}
