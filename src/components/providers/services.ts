/** Names and facts about the three jobs and the connections that do them. */
import { AudioLines, Languages, type LucideIcon, Volume2 } from "lucide-react";
import { interfaceLanguage, type Message, msg, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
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

interface JobWords {
  label: Message;
  /** The label in the middle of a sentence. */
  name: Message;
  icon: LucideIcon;
  /** Where the user chooses who does this job. */
  section: SettingsSection;
}

export const JOB_WORDS: Record<ServiceKind, JobWords> = {
  recognition: { label: msg("Recognition"), name: msg("recognition"), icon: AudioLines, section: "recognition" },
  translation: { label: msg("Translation"), name: msg("translation"), icon: Languages, section: "translation" },
  speech: { label: msg("Voice"), name: msg("voice"), icon: Volume2, section: "speech" },
};

const LISTS = { and: "conjunction", or: "disjunction" } as const;

/** "a, b and c". A plain list has only the commas. */
export function joinWords(words: readonly string[], list: keyof typeof LISTS | "plain" = "and"): string {
  const language = interfaceLanguage();
  if (list === "plain") return words.join(/^(zh|ja)/.test(language) ? "、" : ", ");
  if (!/^(zh|th)/.test(language)) {
    // American English has a comma before the "and".
    return new Intl.ListFormat(language === "en" ? "en-GB" : language, { type: LISTS[list] }).format(words);
  }
  // Chinese and Thai write no spaces, but the texts of LINGUA have one beside Latin letters. Otherwise "and" would run
  // into names such as "DeepL". The "and" of Thai also leaves out the commas before it, which its "or" has.
  const isThai = language === "th";
  const latin = /[A-Za-z0-9()]/;
  return new Intl.ListFormat(language, { type: isThai ? "disjunction" : LISTS[list] })
    .formatToParts(words)
    .map(({ type, value }, index, parts) => {
      if (type !== "literal" || !/\p{L}/u.test(value)) return value;
      const before = latin.test(parts[index - 1]?.value.at(-1) ?? "") ? " " : "";
      const after = latin.test(parts[index + 1]?.value.at(0) ?? "") ? " " : "";
      return before + (isThai && list === "and" ? "และ" : value.trim()) + after;
    })
    .join("");
}

/** "recognition, translation and voice" */
export const nameJobs = (services: readonly ServiceKind[]) =>
  joinWords(services.map((service) => tr(JOB_WORDS[service].name)));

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

/** The backend has named the connections that every computer has, and the user all others. */
export const connectionName = ({ name, builtin }: Pick<Connection, "name" | "builtin">) =>
  builtin ? fromBackend(name) : name;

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
