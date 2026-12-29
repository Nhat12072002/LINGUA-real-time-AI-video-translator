/** Small selectors that several pages need. */
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import type { Language, SpeakerProfile, TranscriptSegment } from "@/types";
import { useBackend } from "./backend";

/** Ids of the lines on screen, in the order of the dialogue. Changes only when a line is added or removed. */
export const useLineIds = () => useBackend((backend) => backend.lineIds);

/** One line. A component that uses it renders only when this line changes. */
export const useLine = (id: string): TranscriptSegment | undefined => useBackend((backend) => backend.lines[id]);

/** A speaker of the current session. */
export const useSpeaker = (id: string | null): SpeakerProfile | undefined =>
  useBackend((backend) => (id === null ? undefined : backend.speakers.find((speaker) => speaker.id === id)));

export const speakerName = (speaker: Pick<SpeakerProfile, "name" | "number">) =>
  speaker.name?.trim() || t("Speaker {number}", { number: speaker.number });

export const useLanguage = (code: string | null): Language | undefined =>
  useBackend((backend) => (code === null ? undefined : backend.languages.find((language) => language.code === code)));

/**
 * Whether words can appear while somebody still speaks. A cloud service gets only whole lines. A running session tells
 * who recognises them, and without one the last check does.
 */
export const useHasLiveText = (): boolean =>
  useBackend(({ settings, setup, status }) => {
    const { originalSubtitles, translatedSubtitles } = status.features;
    const service = status.recognition ?? setup.status?.recognition.provider;
    return settings.recognition.livePreview && (originalSubtitles || translatedSubtitles) && service?.isLocal !== false;
  });

/** The name of a connection. A deleted one has no name any more. */
export const useProviderName = (connectionId: string): string =>
  useBackend(({ connections }) => {
    const connection = connections.find((c) => c.id === connectionId);
    if (!connection) return t("Removed provider");
    return connection.builtin ? fromBackend(connection.name) : connection.name;
  });
