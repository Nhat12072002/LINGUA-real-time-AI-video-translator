import { Users, VolumeOff } from "lucide-react";
import { type KeyboardEvent, useState } from "react";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Switch } from "@/components/ui/switch";
import { type Message, msg, t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatDuration, speakerName } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { useBackend } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { updateSection, useSection, useSettings } from "@/stores/settings";
import { refOf, useVoice, useVoices } from "@/stores/voices";
import type { Gender, SpeakerPatch, SpeakerProfile } from "@/types";
import { typedVoice, useConnection, useCurrentVoice } from "./describe";
import { ModelDownload } from "./model-download";
import { VoicePreviewButton } from "./preview-button";
import { SpeakerMark } from "./speaker-mark";
import { VoicePicker } from "./voice-picker";

const SAME_FOR_ALL = msg("Same voice for all");

/** A longer list scrolls by itself. */
const MANY = 8;

const ESTIMATES: Record<Gender, Message | null> = {
  female: msg("sounds female"),
  male: msg("sounds male"),
  neutral: msg("sounds neutral"),
  unknown: null,
};

/** Resolves to false when it could not be saved; the user has been told why. */
async function saveSpeaker(id: string, patch: SpeakerPatch): Promise<boolean> {
  try {
    // The change comes back as a `speakers` event.
    await ipc.updateSpeaker(id, patch);
    return true;
  } catch (error) {
    showError(error);
    return false;
  }
}

/**
 * Everybody who was recognised in this session, with name and voice, and the switch for automatic voices.
 * Fits a sidebar and a wide panel. Give it a padded surface.
 */
export function SpeakerVoices() {
  const speakers = useBackend((backend) => backend.speakers);
  const [{ autoAssign }, setDubbing] = useSection("dubbing");
  const voiceOn = useSettings((settings) => settings.features.voice);
  const identify = useSettings((settings) => settings.recognition.identifySpeakers);

  if (!identify) {
    return (
      <EmptyState
        icon={Users}
        title={t("Speakers are not told apart")}
        description={t(
          "All lines get the same voice. LINGUA can recognise who is speaking. This always happens on this computer.",
        )}
        action={
          <Button onClick={() => void updateSection("recognition", { identifySpeakers: true })}>
            {t("Tell speakers apart")}
          </Button>
        }
        className="px-2 py-8"
      />
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {!voiceOn && <VoiceIsOff />}
      <div className="flex items-center justify-between gap-4">
        <div className="min-w-0" aria-hidden>
          <p className="font-medium">{t("A voice for every speaker")}</p>
          <p className="text-pretty text-ink-2 text-xs">
            {t("LINGUA picks one that fits the original. Voices you choose yourself stay.")}
          </p>
        </div>
        <Switch
          label={t("A voice for every speaker")}
          checked={autoAssign}
          onChange={(next) => void setDubbing({ autoAssign: next })}
        />
      </div>
      {speakers.length > 0 ? (
        // A film can have a hundred. What stands below the list must stay within reach.
        <ul
          aria-label={t("Speakers")}
          className={cn("flex flex-col", speakers.length > MANY && "-mr-3 max-h-[65vh] overflow-y-auto pr-3 pb-1")}
        >
          {speakers.map((speaker) => (
            <SpeakerRow key={speaker.id} speaker={speaker} autoAssign={autoAssign} />
          ))}
        </ul>
      ) : (
        <NobodyYet />
      )}
    </div>
  );
}

function VoiceIsOff() {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md bg-hover/60 px-3 py-2.5">
      <VolumeOff className="size-4 shrink-0 text-ink-2" aria-hidden />
      <p className="min-w-40 flex-1 text-pretty text-xs">
        {t("The translated voice is switched off, so nobody is dubbed.")}
      </p>
      <Button size="sm" onClick={() => void updateSection("features", { voice: true })}>
        {t("Switch voice on")}
      </Button>
    </div>
  );
}

function NobodyYet() {
  const { running } = useSession();
  const { models } = useVoices();
  // Without this model the list would stay empty for ever.
  const missing = models.find(({ kind, installed }) => kind === "speaker_identification" && !installed);
  return (
    <div className="rounded-md border border-line border-dashed px-4 py-5 text-center">
      <p className="font-medium">{t("No speaker recognised yet")}</p>
      <p className="mx-auto mt-0.5 max-w-xs text-balance text-ink-2 text-xs">
        {missing
          ? t("Telling speakers apart needs a small model. It works as soon as the model is downloaded.")
          : running
            ? t("Somebody appears here after the first sentence that is long enough to know the voice.")
            : t("Start translating, and everybody who speaks appears here.")}
      </p>
      {missing && <ModelDownload modelId={missing.id} className="mx-auto mt-3 max-w-60" />}
    </div>
  );
}

function SpeakerRow({ speaker, autoAssign }: { speaker: SpeakerProfile; autoAssign: boolean }) {
  const language = useSettings((settings) => settings.translation.targetLanguage);
  const { connectionId: chosenConnection } = useCurrentVoice(language);
  // One provider speaks for a whole session, so a voice of another one would be ignored.
  const connectionId = useBackend(({ status }) => status.speech?.connectionId) ?? chosenConnection;
  const ownVoice = autoAssign || speaker.voiceLocked ? speaker.voice : null;
  // While nobody gets a voice automatically, there is a way back only for a speaker with a chosen one.
  const automatic = autoAssign
    ? t("LINGUA chooses one that fits this speaker")
    : ownVoice !== null && tr(SAME_FOR_ALL);
  const listed = useVoice(ownVoice);
  // A compatible server speaks with voices that it does not list.
  const isServer = useConnection(ownVoice?.connectionId)?.kind === "open_ai_compatible";
  const voice = listed ?? (ownVoice && isServer ? typedVoice(ownVoice) : undefined);
  const estimate = ESTIMATES[speaker.voiceType];
  const details = [
    speaker.speechMs > 0 ? t("Spoke for {duration}", { duration: formatDuration(speaker.speechMs) }) : null,
    estimate && tr(estimate),
    speaker.voiceLocked ? t("voice chosen by you") : null,
  ].filter((detail) => detail !== null);
  return (
    <li className="flex min-w-0 items-start gap-3 border-line border-t py-3 last:pb-0">
      <SpeakerMark number={speaker.number} className="mt-1" />
      <div className="flex min-w-0 flex-1 flex-wrap gap-x-4 gap-y-2">
        <div className="min-w-32 flex-1 basis-36">
          <SpeakerName speaker={speaker} />
          <p className="text-pretty text-2xs text-ink-3 tabular-nums">{details.join(" · ")}</p>
        </div>
        <div className="flex min-w-0 flex-1 basis-48 items-center gap-1.5 self-start">
          <VoicePicker
            label={t("Voice of {name}", { name: speakerName(speaker) })}
            placeholder={tr(SAME_FOR_ALL)}
            automatic={automatic}
            language={language}
            connectionId={connectionId}
            value={ownVoice}
            onChange={(next) => void saveSpeaker(speaker.id, next ? { voice: refOf(next) } : { automaticVoice: true })}
          />
          {voice && <VoicePreviewButton voice={voice} language={language} size="md" />}
        </div>
      </div>
    </li>
  );
}

/** Looks like text until it is touched. Enter and leaving the field save, Escape takes the change back. */
function SpeakerName({ speaker }: { speaker: SpeakerProfile }) {
  const saved = speaker.name ?? "";
  const [draft, setDraft] = useState<string | null>(null);

  const save = async () => {
    if (draft === null) return;
    // After a failure the text stays, so that the user can try again.
    if (draft.trim() === saved || (await saveSpeaker(speaker.id, { name: draft.trim() }))) setDraft(null);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter" && !event.nativeEvent.isComposing) event.currentTarget.blur();
    if (event.key === "Escape" && draft !== null) {
      // The dialog or popover around it stays open.
      event.stopPropagation();
      setDraft(null);
    }
  };
  return (
    <input
      aria-label={t("Name of speaker {number}", { number: speaker.number })}
      value={draft ?? saved}
      placeholder={t("Speaker {number}", { number: speaker.number })}
      maxLength={60}
      autoComplete="off"
      spellCheck={false}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => void save()}
      onKeyDown={onKeyDown}
      className="-mx-2.25 h-8.5 w-[calc(100%+18px)] truncate rounded-md border border-transparent bg-transparent px-2 font-medium transition-colors duration-150 placeholder:text-ink hover:border-line-strong focus-visible:border-accent focus-visible:bg-raised focus-visible:outline-1 focus-visible:outline-offset-0"
    />
  );
}
