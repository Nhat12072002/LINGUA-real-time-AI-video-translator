/** What the capabilities mean for the person who watches a film. */
import { type Message, msg, t, tr } from "@/i18n";
import type { Capabilities, ProviderDescriptor, ServiceKind } from "@/types";
import { describeService } from "./services";

export interface CapabilityWords {
  key: keyof Capabilities;
  label: string;
  meaning: string;
}

interface Capability {
  key: keyof Capabilities;
  label: Message;
  /** `{accurate}` is the choice with this name in "Speed or accuracy". */
  meaning: Message<"accurate">;
}

const ALL: Record<ServiceKind, Capability[]> = {
  recognition: [
    {
      key: "languageDetection",
      label: msg("Language detection"),
      meaning: msg("You do not have to choose the spoken language."),
    },
    {
      key: "wordTimestamps",
      label: msg("Word times"),
      meaning: msg(
        "Knows when each word was spoken. On this computer and on your own server that depends on the model. Some online services send the times only when you have chosen {accurate}.",
      ),
    },
    { key: "streaming", label: msg("Live text"), meaning: msg("Shows the words while somebody still speaks.") },
  ],
  translation: [
    {
      key: "context",
      label: msg("Context"),
      meaning: msg("Reads the lines before, so that names and forms of address fit."),
    },
    { key: "glossary", label: msg("Glossary"), meaning: msg("Uses the terms from your glossary.") },
    { key: "styles", label: msg("Styles"), meaning: msg("Can sound casual, formal or cinematic.") },
    {
      key: "streaming",
      label: msg("Early start"),
      meaning: msg("Shows the first words before the whole line is translated."),
    },
  ],
  speech: [
    { key: "streaming", label: msg("Early start"), meaning: msg("Starts to speak before the whole line is ready.") },
    { key: "speakingStyle", label: msg("Speaking style"), meaning: msg("Some voices can sound happy, sad or calm.") },
    { key: "stability", label: msg("Stability"), meaning: msg("You decide how even or lively a voice sounds.") },
    {
      key: "similarity",
      label: msg("Similarity"),
      meaning: msg("You decide how close a voice stays to its original."),
    },
    {
      key: "voiceCloning",
      label: msg("Own voices"),
      meaning: msg("Speaks with voices that you have cloned at the provider."),
    },
    {
      key: "speed",
      label: msg("Natural tempo"),
      meaning: msg("Changes the speed itself. For the others, LINGUA changes it in the sound."),
    },
  ],
};

/** The capabilities that at least one provider has for this job. A row of empty cells would tell nothing. */
export const capabilitiesFor = (service: ServiceKind, providers: readonly ProviderDescriptor[]): CapabilityWords[] =>
  ALL[service]
    .filter(({ key }) => providers.some((p) => describeService(p, service)?.capabilities[key]))
    .map(({ key, label, meaning }) => ({ key, label: tr(label), meaning: tr(meaning, { accurate: t("Accurate") }) }));
