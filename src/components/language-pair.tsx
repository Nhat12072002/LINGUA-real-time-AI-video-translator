import { ArrowLeftRight } from "lucide-react";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { updateSettings, useSettings } from "@/stores/settings";
import type { ServiceKind } from "@/types";
import { AUTO_DETECT, LanguageSelect, rememberLanguage } from "./language-select";
import { nameSpoken, useDetectedLanguages } from "./providers/language-support";
import { IconButton } from "./ui/button";

/** What the chosen provider supports. `undefined` when that depends on its model. */
function useSupported(service: Extract<ServiceKind, "recognition" | "translation">) {
  const connectionId = useSettings((settings) => settings[service].service.connectionId);
  return useBackend(({ connections, providers }) => {
    const kind = connections.find((connection) => connection.id === connectionId)?.kind;
    const provider = providers.find((descriptor) => descriptor.kind === kind);
    const languages = provider?.services.find((descriptor) => descriptor.service === service)?.languages;
    return languages?.length ? languages : undefined;
  });
}

/** The first choice of the spoken language, with what the chosen recognition can do. */
function useAutoDetect() {
  const languages = useBackend((backend) => backend.languages);
  const detected = useDetectedLanguages();
  if (detected === null) return AUTO_DETECT;
  const count = nameSpoken(detected, languages).length;
  return { ...AUTO_DETECT, detail: count === 0 ? "Not with this model" : `Recognises ${count} languages` };
}

function setLanguages(next: { source?: string | null; target?: string }) {
  void updateSettings(({ recognition, translation }) => ({
    ...(next.source !== undefined && { recognition: { ...recognition, sourceLanguage: next.source } }),
    ...(next.target !== undefined && { translation: { ...translation, targetLanguage: next.target } }),
  }));
}

/** The same as a choice in "Translate into", for a button that already names the language. */
export function translateInto(code: string) {
  rememberLanguage(code);
  setLanguages({ target: code });
}

/** The source and target language of the settings, with a button that swaps them. */
export function LanguagePair({ disabled, className }: { disabled?: boolean; className?: string }) {
  const source = useSettings((settings) => settings.recognition.sourceLanguage);
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const detected = useBackend((backend) => backend.status.detectedLanguage);
  const sources = useSupported("recognition");
  const targets = useSupported("translation");
  const autoDetect = useAutoDetect();

  // With "Auto detect" there is something to swap as soon as a language was heard.
  const spoken = source ?? detected;
  const canSwap =
    spoken !== null && spoken !== target && (sources?.includes(target) ?? true) && (targets?.includes(spoken) ?? true);

  return (
    <div className={cn("flex min-w-0 items-center gap-1.5", className)}>
      <LanguageSelect
        label="Spoken language"
        value={source}
        none={autoDetect}
        supported={sources}
        disabled={disabled}
        onChange={(code) => setLanguages({ source: code })}
      />
      <IconButton
        icon={ArrowLeftRight}
        label={canSwap ? "Swap languages" : "Choose two different languages to swap them"}
        disabled={disabled || !canSwap}
        onClick={() => spoken !== null && setLanguages({ source: target, target: spoken })}
      />
      <LanguageSelect
        label="Translate into"
        value={target}
        supported={targets}
        disabled={disabled}
        onChange={(code) => code !== null && setLanguages({ target: code })}
      />
    </div>
  );
}
