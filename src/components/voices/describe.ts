/** Turns the facts of a voice into words. What a provider does not document is left out. */
import { useMemo } from "react";
import { type Message, msg, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { useAutomaticVoice, useVoice } from "@/stores/voices";
import type { Connection, Gender, ServiceDescriptor, Voice, VoiceRef } from "@/types";

const GENDERS: Record<Gender, Message | null> = {
  female: msg("Female"),
  male: msg("Male"),
  neutral: msg("Neutral"),
  unknown: null,
};
const AGES: Record<string, Message> = { young: msg("Young"), "middle-aged": msg("Middle-aged"), old: msg("Older") };

/** "customer-service" becomes "Customer service". A trait or style that LINGUA knows is translated. */
export function toWords(text: string): string {
  const known = fromBackend(text);
  const words = known === text ? text.replace(/[-_]+/g, " ").trim() : known;
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function genderName(gender: Gender): string | null {
  const name = GENDERS[gender];
  return name && tr(name);
}

export function ageName(age: string): string {
  const name = AGES[age];
  return name ? tr(name) : toWords(age);
}

/** Gender, age and accent, for example `["Female", "Young", "Northern"]`. */
export const voiceFacts = ({ gender, age, accent }: Voice): string[] =>
  [genderName(gender), age && ageName(age), fromBackend(accent)].flatMap((fact) => fact || []);

/** Languages in words, the wanted one first. An empty list means every language of the model. */
export function useLanguageNames({ languages }: Pick<Voice, "languages">, first: string): string[] {
  const all = useBackend((backend) => backend.languages);
  return useMemo(() => {
    const names = new Map(all.map((language) => [language.code, language.name]));
    const sorted = languages.includes(first) ? [first, ...languages.filter((code) => code !== first)] : languages;
    return sorted.map((code) => names.get(code) ?? code);
  }, [all, languages, first]);
}

export const useConnection = (id: string | undefined): Connection | undefined =>
  useBackend((backend) => backend.connections.find((connection) => connection.id === id));

/** What a connection offers for the voice. `undefined` when it cannot speak at all. */
export const useSpeechService = (connectionId: string): ServiceDescriptor | undefined =>
  useBackend(({ connections, providers }) => {
    const kind = connections.find((connection) => connection.id === connectionId)?.kind;
    const provider = providers.find((descriptor) => descriptor.kind === kind);
    return provider?.services.find(({ service }) => service === "speech");
  });

/** Whether the user can choose a model for the voice. The voices then speak the languages of that model. */
export const useHasSpeechModels = (connectionId: string) => (useSpeechService(connectionId)?.models ?? []).length > 0;

export interface CurrentVoice {
  /** The choice of the user for this language. `null` means that LINGUA chooses. */
  chosen: VoiceRef | null;
  /** The voice that speaks now. Also set when a server does not list the chosen voice, with the id as its name. */
  voice: Voice | undefined;
  /** The connection that speaks. All speakers of a session use the same one. */
  connectionId: string;
}

/** The voice for a target language, chosen by the user or by LINGUA. */
export function useCurrentVoice(language: string): CurrentVoice {
  const chosen = useSettings(({ dubbing }) => dubbing.voices[language] ?? null);
  const service = useSettings(({ dubbing }) => dubbing.service.connectionId);
  const listed = useVoice(chosen);
  const automatic = useAutomaticVoice(service, language);
  const voice = useMemo(
    () => (chosen ? (listed ?? typedVoice(chosen)) : automatic),
    [chosen, listed, automatic],
  );
  return { chosen, voice, connectionId: chosen?.connectionId ?? service };
}

/** A voice that the user named by its id, because the server has no list. */
export const typedVoice = ({ connectionId, voiceId }: VoiceRef): Voice => ({
  connectionId,
  voiceId,
  name: voiceId,
  providerName: "",
  languages: [],
  accent: null,
  gender: "unknown",
  age: null,
  description: null,
  tags: [],
  styles: [],
  installed: true,
  modelId: null,
  license: null,
  favorite: false,
});

/** Connections whose voices can be named by their id. A server without a speech model would refuse to speak. */
export function useServersWithVoiceIds(): Connection[] {
  const connections = useBackend((backend) => backend.connections);
  const service = useSettings(({ dubbing }) => dubbing.service);
  return useMemo(
    () =>
      connections.filter(
        ({ id, kind, models }) =>
          kind === "open_ai_compatible" && (models.speech || (service.connectionId === id && service.model)),
      ),
    [connections, service],
  );
}
