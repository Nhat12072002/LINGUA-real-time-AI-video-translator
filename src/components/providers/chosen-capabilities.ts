/** What the chosen provider of a job can do right now. On this computer that depends on the models that work. */
import { QUICK_TRANSLATION, useLocalTranslation } from "@/components/models/local-translation";
import { useLocalModels } from "@/components/models/store";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import type { Capabilities, LocalModel, ProviderDescriptor, ServiceKind } from "@/types";
import { useDetectedLanguages } from "./language-support";
import { chosenService, connectionName, describeService, useConnection, useProvider } from "./services";

/** The quick packs work alone. They see one line at a time and know nothing else. */
function useOnlyQuick(): boolean {
  const local = useLocalTranslation();
  const chosen = useSettings((settings) => settings.translation.service.model);
  const { models } = useLocalModels();
  if (local === null || local.large !== null) return false;
  if (!local.automatic) return chosen === QUICK_TRANSLATION;
  // Before the first download it is not decided who will translate.
  return models?.some(({ kind, installed }) => kind === "quick_translation" && installed) ?? false;
}

/** `undefined` for a provider that LINGUA does not know. */
export function useChosenCapabilities(service: ServiceKind): Capabilities | undefined {
  const { connectionId } = useSettings((settings) => chosenService(settings, service));
  const provider = useProvider(useConnection(connectionId)?.kind);
  const detected = useDetectedLanguages();
  const onlyQuick = useOnlyQuick();
  const capabilities = describeService(provider, service)?.capabilities;
  if (!capabilities) return undefined;
  if (service === "recognition") return { ...capabilities, languageDetection: detected === null || detected.length > 0 };
  if (service === "translation" && onlyQuick) return { ...capabilities, context: false, glossary: false, styles: false };
  return capabilities;
}

export interface TranslatorCapability {
  /** Who translates. */
  name: string;
  supported: boolean;
  /** Who else can do it. */
  others: string[];
  /** The model that would add it to the quick packs. */
  download: LocalModel | null;
  /** LINGUA chooses between the quick packs and the large model, and only the large one can do it. */
  isSlower: boolean;
}

/** Whether the chosen translator can do something, and what helps when it cannot. */
export function useTranslatorCapability(capability: keyof Capabilities): TranslatorCapability {
  const connection = useConnection(useSettings((settings) => settings.translation.service.connectionId));
  const provider = useProvider(connection?.kind);
  const providers = useBackend((backend) => backend.providers);
  const capabilities = useChosenCapabilities("translation");
  const onlyQuick = useOnlyQuick();
  const local = useLocalTranslation();
  const { models } = useLocalModels();
  const has = (one: ProviderDescriptor) => describeService(one, "translation")?.capabilities[capability] === true;
  const largeHelps = onlyQuick && provider !== undefined && has(provider);
  const large = models?.find(({ kind, installed }) => kind === "translation" && !installed);
  return {
    name: onlyQuick ? t("Quick translation") : connection ? connectionName(connection) : t("The translator"),
    // A provider that LINGUA does not know hides nothing.
    supported: capabilities?.[capability] ?? true,
    others: [
      ...(largeHelps ? [t("the large model")] : []),
      ...providers.filter((other) => other !== provider && has(other)).map((other) => fromBackend(other.name)),
    ],
    download: (largeHelps && local?.automatic && large) || null,
    isSlower: local !== null && local.automatic && local.large !== null,
  };
}
