/** The rules of the form for a connection, without any drawing. */
import { type Message, msg, sentences, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import type {
  AppError,
  Connection,
  ConnectionInput,
  ProviderDescriptor,
  ProviderKind,
  ServiceKind,
  ServiceModels,
} from "@/types";
import { isThisComputer, parseAddress } from "./services";

export interface Draft {
  id: string | null;
  kind: ProviderKind;
  name: string;
  /** Only what is typed right now. A stored key never comes back. */
  apiKey: string;
  /** The user wants to go on without the stored key. */
  removesKey: boolean;
  endpoint: string;
  region: string;
  timeoutMs: number;
  maxRetries: number;
  models: ServiceModels;
}

export type DraftField = "endpoint" | "apiKey" | "region" | "name" | "models";
export type DraftErrors = Partial<Record<DraftField, string>>;

/** The limits of the backend. */
export const TIMEOUT_S = { min: 5, max: 120, step: 5 };
export const MAX_RETRIES = 5;

export interface Preset {
  name: string;
  endpoint: string;
  /** What this kind of server is good for. */
  hint: Message;
}

export const PRESETS: readonly Preset[] = [
  { name: "Ollama", endpoint: "http://localhost:11434/v1", hint: msg("Runs language models on this computer. They can translate.") },
  { name: "LM Studio", endpoint: "http://localhost:1234/v1", hint: msg("Runs language models on this computer. They can translate. Switch its server on first.") },
  { name: "faster-whisper", endpoint: "http://localhost:8000/v1", hint: msg("Recognises speech on this computer, for example with speaches. Change the port if your server uses another one.") },
  { name: "Groq", endpoint: "https://api.groq.com/openai/v1", hint: msg("An online service for recognition and translation. It needs a key from your Groq account.") },
];

const NO_MODELS: ServiceModels = { recognition: null, translation: null, speech: null };

/** "OpenAI", or "OpenAI 2" when there already is one. */
export function freeName(name: string, connections: readonly Pick<Connection, "name">[]): string {
  const taken = new Set(connections.map((connection) => connection.name.trim().toLowerCase()));
  let free = name;
  for (let number = 2; taken.has(free.toLowerCase()); number += 1) free = `${name} ${number}`;
  return free;
}

export const newDraft = (provider: ProviderDescriptor, connections: readonly Connection[]): Draft => ({
  id: null,
  kind: provider.kind,
  name: freeName(fromBackend(provider.name), connections),
  apiKey: "",
  removesKey: false,
  endpoint: "",
  region: "",
  // A server at home loads its model with the first request, which can take a while.
  timeoutMs: provider.kind === "open_ai_compatible" ? 60_000 : 20_000,
  maxRetries: 2,
  models: NO_MODELS,
});

export const draftOf = ({ id, kind, name, endpoint, region, timeoutMs, maxRetries, models }: Connection): Draft => ({
  id,
  kind,
  name,
  apiKey: "",
  removesKey: false,
  endpoint: endpoint ?? "",
  region: region ?? "",
  timeoutMs,
  maxRetries,
  models,
});

export const toInput = ({ apiKey, removesKey, name, endpoint, region, ...rest }: Draft): ConnectionInput => ({
  ...rest,
  name: name.trim(),
  endpoint: endpoint.trim() || null,
  region: region.trim() || null,
  // An empty text removes the stored key, `null` keeps it.
  apiKey: apiKey.trim() || (removesKey ? "" : null),
});

/** Scheme, host and port. `null` when the address cannot be read. */
const serverOf = (endpoint: string | null, { defaultEndpoint }: ProviderDescriptor) =>
  parseAddress(endpoint?.trim() || (defaultEndpoint ?? ""))?.origin ?? null;

/**
 * What saving does with the stored key, unless a new one takes its place. A key is only for the server for which it was
 * entered. With the address of another one, the backend deletes it instead of sending it there.
 */
export type StoredKey = "none" | "kept" | "removed" | "foreign";

export function storedKey(draft: Draft, saved: Connection | null, provider: ProviderDescriptor): StoredKey {
  if (!saved?.hasKey) return "none";
  if (serverOf(draft.endpoint, provider) !== serverOf(saved.endpoint, provider)) return "foreign";
  return draft.removesKey ? "removed" : "kept";
}

/** Problems that can be seen without asking anybody. */
export function validate(draft: Draft, provider: ProviderDescriptor, hasKey: boolean): DraftErrors {
  const errors: DraftErrors = {};
  const endpoint = draft.endpoint.trim();
  const region = draft.region.trim();
  if (!draft.name.trim()) errors.name = t("Enter a name, so that you recognise it later.");
  if (provider.needsKey && !hasKey && !draft.apiKey.trim()) errors.apiKey = t("Enter the key of your account.");
  if (endpoint === "") {
    if (provider.kind === "open_ai_compatible") errors.endpoint = t("Enter the address of the server.");
    if (provider.needsRegion && region === "") errors.region = t("Enter the region, for example westeurope.");
    else if (provider.needsRegion && !/^[a-z0-9 ]+$/i.test(region)) {
      errors.region = t("A region has only letters and digits, for example westeurope.");
    }
  } else {
    const url = parseAddress(endpoint);
    if (!url) errors.endpoint = t("The address must start with http:// or https://.");
    else if (url.protocol === "http:" && provider.needsKey && !isThisComputer(endpoint)) {
      errors.endpoint = t("Use an address that starts with https://, so that nobody can read the key.");
    }
  }
  return errors;
}

/** The field that an answer of the provider is about, or `null` when it is about none of them. */
export function fieldOf({ code }: AppError, draft: Draft, provider: ProviderDescriptor): DraftField | null {
  const ownAddress = draft.endpoint.trim() !== "";
  switch (code) {
    case "missing_api_key":
    case "invalid_api_key":
      return "apiKey";
    case "invalid_input":
    case "provider_not_configured":
      if (ownAddress) return code === "invalid_input" ? "endpoint" : null;
      if (provider.needsRegion) return "region";
      return provider.kind === "open_ai_compatible" ? "endpoint" : null;
    case "offline":
    case "timeout":
    case "not_found":
    case "invalid_response":
      return ownAddress ? "endpoint" : null;
    default:
      return null;
  }
}

/** Message and hint of the backend in one text, for the place below a field. */
export const errorText = ({ message, hint }: Pick<AppError, "message" | "hint">) =>
  sentences(fromBackend(message), fromBackend(hint));

/** The jobs that cannot work yet, because this server has no default model. */
export const jobsWithoutModel = (models: ServiceModels, services: readonly ServiceKind[]) =>
  services.filter((service) => !models[service]);
