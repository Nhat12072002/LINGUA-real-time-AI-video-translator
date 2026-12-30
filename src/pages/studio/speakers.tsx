import { type KeyboardEvent, useMemo, useState } from "react";
import { Input } from "@/components/ui/input";
import { Panel } from "@/components/ui/panel";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { VoicePreviewButton } from "@/components/voices/preview-button";
import { SpeakerMark } from "@/components/voices/speaker-mark";
import { VoicePicker } from "@/components/voices/voice-picker";
import { t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { speakerName } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { useBackend } from "@/stores/backend";
import { useLanguage } from "@/stores/hooks";
import { refOf, useVoice } from "@/stores/voices";
import type { SpeakerPatch, SpeakerProfile, TranscriptSegment } from "@/types";
import { lineCount } from "../history/describe";

export interface SpeakersProps {
  speakers: readonly SpeakerProfile[];
  segments: readonly TranscriptSegment[];
  /** The voices have to speak this language. */
  language: string;
  /** A speaker as the backend has saved it. */
  onSpeaker: (speaker: SpeakerProfile) => void;
}

/** Everybody in a stored session, with name and voice. `SpeakerVoices` does the same for the running one. */
export function Speakers({ speakers, segments, language, onSpeaker }: SpeakersProps) {
  const counts = useMemo(() => {
    const result = new Map<string | null, number>();
    for (const { speakerId } of segments) result.set(speakerId, (result.get(speakerId) ?? 0) + 1);
    return result;
  }, [segments]);

  /** Resolves to false when it could not be saved; the user has been told why. */
  const save = async (id: string, patch: SpeakerPatch) => {
    try {
      onSpeaker(await ipc.updateSpeaker(id, patch));
      return true;
    } catch (error) {
      showError(error);
      return false;
    }
  };

  return (
    // In a tall window only the list scrolls. A small one has no room for that, so there the whole column does.
    <Panel
      title={t("Speakers")}
      className="shrink-0 [@media(min-height:720px)]:min-h-0 [@media(min-height:720px)]:shrink"
      contentClassName="px-4 pb-4 [@media(min-height:720px)]:overflow-y-auto"
    >
      {speakers.length === 0 ? (
        <p className="text-pretty text-ink-2">
          {t("Nobody was told apart in this session. To add somebody, choose “{entry}” in the menu of a line.", {
            entry: t("Change speaker…"),
          })}
        </p>
      ) : (
        <div className="flex flex-col gap-4">
          <ul aria-label={t("Speakers")} className="flex flex-col gap-4">
            {speakers.map((speaker) => (
              <Speaker key={speaker.id} speaker={speaker} lines={counts.get(speaker.id) ?? 0} language={language} onSave={save} />
            ))}
          </ul>
          <div className="flex flex-col gap-1.5 border-line border-t pt-3 text-ink-3 text-xs">
            <p className="text-pretty">
              {t(
                "A new voice counts for lines that are played from now on. “{entry}” in the menu of a line replaces what you have heard before.",
                { entry: t("Create voice again") },
              )}
            </p>
            <AiVoiceNote />
          </div>
        </div>
      )}
    </Panel>
  );
}

interface SpeakerProps {
  speaker: SpeakerProfile;
  lines: number;
  language: string;
  onSave: (id: string, patch: SpeakerPatch) => Promise<boolean>;
}

function Speaker({ speaker, lines, language, onSave }: SpeakerProps) {
  const voice = useVoice(speaker.voice);
  const languageName = useLanguage(language)?.name ?? language;
  // While its session runs, one provider speaks for everybody.
  const connectionId = useBackend(({ status }) =>
    status.sessionId === speaker.sessionId ? status.speech?.connectionId : undefined,
  );
  return (
    <li className="flex min-w-0 items-start gap-2.5">
      <SpeakerMark number={speaker.number} className="mt-1" />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <SpeakerNameField speaker={speaker} lines={lines} onSave={(name) => onSave(speaker.id, { name })} />
        <div className="flex min-w-0 items-center gap-1.5">
          <VoicePicker
            label={t("Voice of {name}", { name: speakerName(speaker) })}
            automatic={t("The voice for {language}", { language: inSentence(languageName) })}
            language={language}
            connectionId={connectionId}
            value={speaker.voice}
            onChange={(next) => void onSave(speaker.id, next ? { voice: refOf(next) } : { automaticVoice: true })}
          />
          {voice && <VoicePreviewButton voice={voice} language={language} size="md" />}
        </div>
      </div>
    </li>
  );
}

/** Enter and leaving the field save, Escape takes the change back. */
function SpeakerNameField({ speaker, lines, onSave }: { speaker: SpeakerProfile; lines: number; onSave: (name: string) => Promise<boolean> }) {
  const saved = speaker.name ?? "";
  const [draft, setDraft] = useState<string | null>(null);

  const save = async () => {
    if (draft === null) return;
    // After a failure the text stays, so that the user can try again.
    if (draft.trim() === saved || (await onSave(draft.trim()))) setDraft(null);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter" && !event.nativeEvent.isComposing) event.currentTarget.blur();
    if (event.key === "Escape" && draft !== null) {
      event.stopPropagation();
      setDraft(null);
    }
  };
  return (
    <Input
      label={t("Name of speaker {number}", { number: speaker.number })}
      value={draft ?? saved}
      placeholder={t("Speaker {number}", { number: speaker.number })}
      maxLength={60}
      onChange={setDraft}
      onBlur={() => void save()}
      onKeyDown={onKeyDown}
      end={<span className="pointer-events-none pr-2 tabular-nums">{lineCount(lines)}</span>}
      className="[&_input]:pr-20 [&_input]:font-medium [&_input]:placeholder:text-ink"
    />
  );
}
