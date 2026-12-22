/** Small selectors that several pages need. */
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
  speaker.name?.trim() || `Speaker ${speaker.number}`;

export const useLanguage = (code: string | null): Language | undefined =>
  useBackend((backend) => (code === null ? undefined : backend.languages.find((language) => language.code === code)));

/** The name of a connection. A deleted one has no name any more. */
export const useProviderName = (connectionId: string): string =>
  useBackend((backend) => backend.connections.find((c) => c.id === connectionId)?.name ?? "Removed provider");
