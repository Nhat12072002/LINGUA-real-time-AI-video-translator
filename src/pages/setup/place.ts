/** Where recognition and translation run: on this computer, or with an account of the user. */
import { useState } from "react";
import { describeService, isLocal, LOCAL_CONNECTION } from "@/components/providers/services";
import { useBackend } from "@/stores/backend";
import { updateSettings, useSettings } from "@/stores/settings";
import type { Connection, ProviderDescriptor, ServiceChoice } from "@/types";

export type Place = "local" | "account";

const JOBS = ["recognition", "translation"] as const;
type Choices = Partial<Record<(typeof JOBS)[number], ServiceChoice>>;

const LOCAL: ServiceChoice = { connectionId: LOCAL_CONNECTION, model: null };

const choose = (choices: Choices) =>
  updateSettings(({ recognition, translation }) => ({
    ...(choices.recognition && { recognition: { ...recognition, service: choices.recognition } }),
    ...(choices.translation && { translation: { ...translation, service: choices.translation } }),
  }));

/** Gives a connection both jobs, as far as its provider can do them. */
export function giveJobs(connection: Connection, provider: ProviderDescriptor | undefined) {
  const choice = { connectionId: connection.id, model: null };
  return choose(
    Object.fromEntries(JOBS.filter((job) => describeService(provider, job)).map((job) => [job, choice])),
  );
}

export interface PlaceControl {
  place: Place;
  setPlace: (place: Place) => void;
  /** The connections that the user has added. */
  accounts: Connection[];
}

export function usePlace(): PlaceControl {
  const recognition = useSettings((settings) => settings.recognition.service);
  const translation = useSettings((settings) => settings.translation.service);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  /** "With an account" counts already while the first account is still missing. */
  const [wanted, setWanted] = useState<Place | null>(null);
  /** Comes back when the user looks at the other choice and returns. */
  const [before, setBefore] = useState<Choices>({});

  const isAccount = ({ connectionId }: ServiceChoice) => connectionId !== LOCAL_CONNECTION;
  const accounts = connections.filter((connection) => !connection.builtin);
  const usesAccount = isAccount(recognition) || isAccount(translation);

  function setPlace(place: Place) {
    setWanted(place);
    if (place === "local") {
      if (usesAccount) setBefore({ recognition, translation });
      void choose({ recognition: LOCAL, translation: LOCAL });
      return;
    }
    if (usesAccount) return;
    if (before.recognition || before.translation) return void choose(before);
    const usable = accounts
      .map((connection) => ({ connection, provider: providers.find(({ kind }) => kind === connection.kind) }))
      .find(
        ({ connection, provider }) =>
          (connection.status === "ready" || connection.status === "unknown") &&
          describeService(provider, "translation") &&
          (!localOnly || isLocal(connection, provider)),
      );
    if (usable) void giveJobs(usable.connection, usable.provider);
  }

  return { place: usesAccount ? "account" : (wanted ?? "local"), setPlace, accounts };
}
