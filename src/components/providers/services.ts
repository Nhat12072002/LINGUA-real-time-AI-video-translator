/** Names and facts about the three jobs and the connections that do them. */
import { AudioLines, Languages, type LucideIcon, Volume2 } from "lucide-react";
import { useBackend } from "@/stores/backend";
import type { SettingsSection } from "@/stores/router";
import { updateSection } from "@/stores/settings";
import type {
  Connection,
  ProviderDescriptor,
  ServiceChoice,
  ServiceDescriptor,
  ServiceKind,
  Settings,
} from "@/types";

export const LOCAL_CONNECTION = "local";

export const SERVICES: readonly ServiceKind[] = ["recognition", "translation", "speech"];

interface ServiceWords {
  label: string;
  icon: LucideIcon;
  /** Where the user chooses who does this job. */
  section: SettingsSection;
}

export const SERVICE_WORDS: Record<ServiceKind, ServiceWords> = {
  recognition: { label: "Recognition", icon: AudioLines, section: "recognition" },
  translation: { label: "Translation", icon: Languages, section: "translation" },
  speech: { label: "Voice", icon: Volume2, section: "speech" },
};

const lists = {
  and: new Intl.ListFormat("en-GB", { type: "conjunction" }),
  or: new Intl.ListFormat("en-GB", { type: "disjunction" }),
};
/** "a, b and c" */
export const joinWords = (words: readonly string[], word: keyof typeof lists = "and") => lists[word].format(words);

/** "recognition, translation and voice" */
export const nameJobs = (services: readonly ServiceKind[]) =>
  joinWords(services.map((service) => SERVICE_WORDS[service].label.toLowerCase()));

export const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** The settings call the section of the voices "dubbing". */
const SECTIONS = { recognition: "recognition", translation: "translation", speech: "dubbing" } as const;

export const chosenService = (settings: Settings, service: ServiceKind): ServiceChoice =>
  settings[SECTIONS[service]].service;

export const chooseService = (service: ServiceKind, choice: ServiceChoice) =>
  updateSection(SECTIONS[service], { service: choice });

/** The jobs that this connection is selected for. */
export const jobsOf = (settings: Settings, connectionId: string) =>
  SERVICES.filter((service) => chosenService(settings, service).connectionId === connectionId);

export const describeService = (provider: ProviderDescriptor | undefined, service: ServiceKind) =>
  provider?.services.find((descriptor) => descriptor.service === service);

export const useConnection = (id: string | undefined): Connection | undefined =>
  useBackend((backend) => backend.connections.find((connection) => connection.id === id));

export const useProvider = (kind: Connection["kind"] | undefined): ProviderDescriptor | undefined =>
  useBackend((backend) => backend.providers.find((provider) => provider.kind === kind));

export function parseAddress(address: string): URL | null {
  try {
    const url = new URL(address);
    return ["http:", "https:"].includes(url.protocol) && url.hostname !== "" ? url : null;
  } catch {
    return null;
  }
}

/** The same rule as `is_loopback` in the backend. */
export function isThisComputer(address: string): boolean {
  const host = parseAddress(address.trim())?.hostname ?? "";
  return host === "localhost" || host.endsWith(".localhost") || /^127(\.\d+){3}$/.test(host) || host === "[::1]";
}

/** Nothing leaves this computer: its own models and voices, or a server that runs here. */
export const isLocal = ({ kind, endpoint }: Pick<Connection, "kind" | "endpoint">, provider?: ProviderDescriptor) =>
  provider?.isLocal === true || (kind === "open_ai_compatible" && endpoint !== null && isThisComputer(endpoint));

/** A service without models of its own lets the voice decide, or has only one way to work. */
export const hasModels = (kind: Connection["kind"], descriptor: ServiceDescriptor) =>
  descriptor.models.length > 0 || kind === "open_ai_compatible";

/** A server has no default model, so it can do only the jobs for which the user has chosen one. */
export function canDo(connection: Connection, provider: ProviderDescriptor | undefined, service: ServiceKind): boolean {
  const descriptor = describeService(provider, service);
  if (!descriptor) return false;
  const model = connection.models[service] ?? descriptor.defaultModel;
  return model !== null || !hasModels(connection.kind, descriptor);
}
