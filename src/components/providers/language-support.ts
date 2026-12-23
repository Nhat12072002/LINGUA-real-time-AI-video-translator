/** Which of the chosen languages a provider does not know, and who does. */
import { QUICK_TRANSLATION } from "@/components/models/local-translation";
import { useLocalModels } from "@/components/models/store";
import { formatLanguage } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel, LocalModelKind, ProviderDescriptor, ServiceKind } from "@/types";
import { describeService, joinWords } from "./services";

const MODEL_KINDS: Record<ServiceKind, readonly LocalModelKind[]> = {
  recognition: ["recognition"],
  translation: ["translation", "quick_translation"],
  speech: ["voice"],
};

/** The models of this computer that can do a job. */
export const modelsFor = (service: ServiceKind, models: readonly LocalModel[]) =>
  models.filter((entry) => MODEL_KINDS[service].includes(entry.kind));

/** `null` when it is not known, because it depends on the model of a provider. */
export function languagesOf(
  provider: ProviderDescriptor,
  service: ServiceKind,
  models: readonly LocalModel[],
  model: string | null = null,
): readonly string[] | null {
  if (provider.kind !== "local") return describeService(provider, service)?.languages ?? null;
  const all = modelsFor(service, models);
  const chosen = all.filter(({ id, kind }) =>
    model === QUICK_TRANSLATION ? kind === "quick_translation" : id === model,
  );
  const possible = chosen.length > 0 ? chosen : all;
  const installed = possible.filter((entry) => entry.installed);
  const used = installed.length > 0 ? installed : possible;
  if (used.length === 0 || used.some((entry) => entry.languages.length === 0)) return null;
  return used.flatMap((entry) => entry.languages);
}

const knows = (languages: readonly string[] | null, code: string) =>
  languages !== null && languages.length > 0 && languages.includes(code);

export interface ChosenLanguages {
  /** `null` detects the language. */
  source: string | null;
  target: string;
}

const neededBy = (service: ServiceKind, { source, target }: ChosenLanguages): string[] => {
  const spoken = source === null ? [] : [source];
  return { recognition: spoken, translation: [...spoken, target], speech: [target] }[service];
};

export interface Unsupported {
  code: string;
  /** Names of other providers that know the language. */
  others: string[];
  /** Local models that know it and are not installed. */
  downloads: string[];
}

export function findUnsupported(
  provider: ProviderDescriptor,
  service: ServiceKind,
  chosen: ChosenLanguages,
  { providers, models, model }: { providers: readonly ProviderDescriptor[]; models: readonly LocalModel[]; model: string | null },
): Unsupported[] {
  const known = languagesOf(provider, service, models, model);
  if (known === null || known.length === 0) return [];
  return neededBy(service, chosen)
    .filter((code) => !known.includes(code))
    .map((code) => ({
      code,
      others: providers
        .filter((other) => other.kind !== provider.kind && describeService(other, service))
        .filter((other) => knows(languagesOf(other, service, models), code))
        .map((other) => other.name),
      downloads:
        provider.kind === "local"
          ? modelsFor(service, models)
              .filter((entry) => !entry.installed && entry.languages.includes(code))
              .map((entry) => entry.name)
          : [],
    }));
}

/** One sentence for every language that the provider does not know. */
export function useLanguageWarnings(
  provider: ProviderDescriptor | undefined,
  service: ServiceKind,
  model: string | null,
): string[] {
  const providers = useBackend((backend) => backend.providers);
  const languages = useBackend((backend) => backend.languages);
  const source = useBackend((backend) => backend.settings.recognition.sourceLanguage);
  const target = useBackend((backend) => backend.settings.translation.targetLanguage);
  const { models } = useLocalModels();
  if (!provider) return [];
  const warnings = findUnsupported(provider, service, { source, target }, { providers, models: models ?? [], model }).map(
    ({ code, others, downloads }) => {
      const language = formatLanguage(code, languages);
      const local = provider.kind === "local";
      return [
        !local
          ? `${provider.name} does not support ${language}.`
          : model === null
            ? `Your models on this computer do not know ${language}.`
            : `The chosen model does not know ${language}.`,
        downloads.length > 0 && `You can download one that does: ${joinWords(downloads, "or")}.`,
        others.length > 0 && `${local ? "Providers that support it" : "Supported by"}: ${joinWords(others)}.`,
      ]
        .filter(Boolean)
        .join(" ");
    },
  );
  if (service === "recognition" && source === null) {
    if (!describeService(provider, service)?.capabilities.languageDetection) {
      warnings.push(`${provider.name} cannot detect the language. Choose the spoken language yourself.`);
    }
  }
  return warnings;
}
