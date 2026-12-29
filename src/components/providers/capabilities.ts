/** What the capabilities mean for the person who watches a film. */
import type { Capabilities, ProviderDescriptor, ServiceKind } from "@/types";
import { describeService } from "./services";

export interface CapabilityWords {
  key: keyof Capabilities;
  label: string;
  meaning: string;
}

const ALL: Record<ServiceKind, CapabilityWords[]> = {
  recognition: [
    { key: "languageDetection", label: "Detects the language", meaning: "You do not have to choose the spoken language." },
    { key: "wordTimestamps", label: "Word times", meaning: "Knows when each word was spoken. On this computer and on your own server that depends on the model. Some online services send the times only when you have chosen Accurate." },
    { key: "streaming", label: "Streaming", meaning: "Shows the words while somebody still speaks." },
  ],
  translation: [
    { key: "context", label: "Context", meaning: "Reads the lines before, so that names and forms of address fit." },
    { key: "glossary", label: "Glossary", meaning: "Uses the terms from your glossary." },
    { key: "styles", label: "Styles", meaning: "Can sound casual, formal or cinematic." },
    { key: "streaming", label: "Streaming", meaning: "Shows the first words before the whole line is translated." },
  ],
  speech: [
    { key: "streaming", label: "Streaming", meaning: "Starts to speak before the whole line is ready." },
    { key: "speakingStyle", label: "Speaking style", meaning: "Some voices can sound happy, sad or calm." },
    { key: "stability", label: "Stability", meaning: "You decide how even or lively a voice sounds." },
    { key: "similarity", label: "Similarity", meaning: "You decide how close a voice stays to its original." },
    { key: "voiceCloning", label: "Own voices", meaning: "Speaks with voices that you have cloned at the provider." },
    { key: "speed", label: "Natural tempo", meaning: "Changes the speed itself. For the others, LINGUA changes it in the sound." },
  ],
};

/** The capabilities that at least one provider has for this job. A row of empty cells would tell nothing. */
export const capabilitiesFor = (service: ServiceKind, providers: readonly ProviderDescriptor[]): CapabilityWords[] =>
  ALL[service].filter(({ key }) => providers.some((p) => describeService(p, service)?.capabilities[key]));
