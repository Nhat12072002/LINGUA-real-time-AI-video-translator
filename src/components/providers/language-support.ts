/** Which languages a provider knows, which ones it tells apart by itself, and who knows the others. */
import { QUICK_TRANSLATION } from "@/components/models/local-translation";
import { useLocalModels } from "@/components/models/store";
import { interfaceLanguage, sentences, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { inSentence } from "@/i18n/names";
import { formatLanguage } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import type { Language, LocalModel, LocalModelKind, ProviderDescriptor, ServiceKind } from "@/types";
import { capitalize, describeService, joinWords, useConnection, useProvider } from "./services";

const MODEL_KINDS: Record<ServiceKind, readonly LocalModelKind[]> = {
  recognition: ["recognition"],
  translation: ["translation", "quick_translation"],
  speech: ["voice"],
};

/** The models of this computer that can do a job. */
export const modelsFor = (service: ServiceKind, models: readonly LocalModel[]) =>
  models.filter((entry) => MODEL_KINDS[service].includes(entry.kind));

/** The models that do a job: the chosen one, or all that are installed. Before the first download, all that could be. */
function modelsInUse(service: ServiceKind, models: readonly LocalModel[], model: string | null): readonly LocalModel[] {
  const all = modelsFor(service, models);
  const chosen = all.filter(({ id, kind }) =>
    model === QUICK_TRANSLATION ? kind === "quick_translation" : id === model,
  );
  const possible = chosen.length > 0 ? chosen : all;
  const installed = possible.filter((entry) => entry.installed);
  return installed.length > 0 ? installed : possible;
}

/** `null` when it is not known, because it depends on the model of a provider. */
export function languagesOf(
  provider: ProviderDescriptor,
  service: ServiceKind,
  models: readonly LocalModel[],
  model: string | null = null,
): readonly string[] | null {
  if (provider.kind !== "local") return describeService(provider, service)?.languages ?? null;
  const used = modelsInUse(service, models, model);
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
        .map((other) => fromBackend(other.name)),
      downloads:
        provider.kind === "local"
          ? modelsFor(service, models)
              .filter((entry) => !entry.installed && entry.languages.includes(code))
              .map((entry) => fromBackend(entry.name))
          : [],
    }));
}

/**
 * The languages that LINGUA tells apart by itself with the chosen recognition. `null` when there is no limit, or
 * none that is known. The list is empty when the user has to choose the language.
 */
export function useDetectedLanguages(): readonly string[] | null {
  const { connectionId, model } = useSettings((settings) => settings.recognition.service);
  const provider = useProvider(useConnection(connectionId)?.kind);
  const languages = useBackend((backend) => backend.languages);
  const { models } = useLocalModels();
  const { status } = useSetup();
  if (!provider) return null;
  if (provider.kind !== "local") {
    return describeService(provider, "recognition")?.capabilities.languageDetection ? null : [];
  }
  // Before the first download only the check knows which model it will be.
  const wanted = status?.recognition.missingModels ?? [];
  const listening = modelsInUse("recognition", models ?? [], model).filter(
    ({ id, installed }) => installed || wanted.includes(id),
  );
  const able = listening.filter((entry) => entry.detectsLanguage);
  if (listening.length === 0 || able.some((entry) => entry.languages.length === 0)) return null;
  const known = able.flatMap((entry) => entry.languages);
  return languages.every(({ code }) => known.includes(code)) ? null : known;
}

/** The names of spoken languages, sorted. Chinese is written in two ways, but it sounds the same. */
export function nameSpoken(codes: readonly string[], languages: readonly Language[]): string[] {
  const names = new Intl.DisplayNames(interfaceLanguage(), { type: "language" });
  const spoken = codes.map((code) => {
    const [language = code, writing] = code.split("-");
    return writing ? capitalize(names.of(language) ?? code) : formatLanguage(code, languages);
  });
  return [...new Set(spoken)].sort((a, b) => a.localeCompare(b, interfaceLanguage()));
}

/** "Auto detect" is chosen, and nobody who listens can do it. */
export function useDetectionWarning(): string | null {
  const { sourceLanguage, service } = useSettings((settings) => settings.recognition);
  const provider = useProvider(useConnection(service.connectionId)?.kind);
  const { models } = useLocalModels();
  const detected = useDetectedLanguages();
  if (!provider || sourceLanguage !== null || detected === null || detected.length > 0) return null;
  const isLocal = provider.kind === "local";
  const able = isLocal ? modelsFor("recognition", models ?? []).filter((entry) => entry.detectsLanguage) : [];
  const reason = !isLocal
    ? t("{name} cannot tell which language is spoken.", { name: fromBackend(provider.name) })
    : service.model === null
      ? t("Your models on this computer cannot tell which language is spoken.")
      : t("The chosen model cannot tell which language is spoken.");
  const help =
    able.length > 0
      ? t("Choose the spoken language yourself, or use a model that can: {models}.", {
          models: joinWords(able.map(({ name }) => fromBackend(name)), "or"),
        })
      : t("Choose the spoken language yourself.");
  return sentences(reason, help);
}

/** A chosen language that a provider does not know. */
export interface LanguageProblem {
  /** "DeepL does not support Thai." */
  reason: string;
  /** Which models and providers do. Empty when there are none. */
  help: string;
}

/** Compares what a provider knows with the languages that the user has chosen. */
export function useLanguageProblems(
  provider: ProviderDescriptor | undefined,
  service: ServiceKind,
  model: string | null,
): LanguageProblem[] {
  const providers = useBackend((backend) => backend.providers);
  const languages = useBackend((backend) => backend.languages);
  const source = useBackend((backend) => backend.settings.recognition.sourceLanguage);
  const target = useBackend((backend) => backend.settings.translation.targetLanguage);
  const { models } = useLocalModels();
  if (!provider) return [];
  return findUnsupported(provider, service, { source, target }, { providers, models: models ?? [], model }).map(
    ({ code, others, downloads }) => {
      const language = inSentence(formatLanguage(code, languages));
      const help = [
        downloads.length > 0 &&
          t("You can download a model for {language}: {models}.", { language, models: joinWords(downloads, "or") }),
        others.length > 0 &&
          t("Providers that support {language}: {providers}.", { language, providers: joinWords(others) }),
      ];
      return {
        reason:
          provider.kind !== "local"
            ? t("{name} does not support {language}.", { name: fromBackend(provider.name), language })
            : model === null
              ? t("Your models on this computer do not know {language}.", { language })
              : t("The chosen model does not know {language}.", { language }),
        help: sentences(...help),
      };
    },
  );
}
