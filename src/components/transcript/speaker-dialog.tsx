import { useRef, useState } from "react";
import { speakerColor } from "@/components/avatar";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { t } from "@/i18n";
import { toAppError } from "@/lib/ipc";
import { speakerName } from "@/stores/hooks";
import type { AppError, SpeakerProfile, TranscriptSegment } from "@/types";
import { useControls } from "./controls";

const NEW = "new";

interface SpeakerDialogProps {
  line: TranscriptSegment;
  speakers: readonly SpeakerProfile[];
  /** Starts with the name of a new speaker. */
  addNew: boolean;
  onClose: () => void;
}

/** Says who has spoken a line: somebody from this session, or a new speaker with a name. */
export function SpeakerDialog({ line, speakers, addNew, onClose }: SpeakerDialogProps) {
  const controls = useControls();
  const isNew = addNew || speakers.length === 0;
  const [choice, setChoice] = useState<string | null>(isNew ? NEW : line.speakerId);
  const [name, setName] = useState("");
  const [missing, setMissing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  // When the speaker was added but the line could not be changed, the next try must not add a second one.
  const added = useRef<{ name: string; id: string } | null>(null);

  const save = async () => {
    const wanted = name.trim();
    if (choice === null || (choice === NEW && wanted === "")) return setMissing(true);
    setBusy(true);
    setError(null);
    try {
      let speakerId = choice;
      if (choice === NEW) {
        if (added.current?.name !== wanted) {
          added.current = { name: wanted, id: (await controls.addSpeaker(line, wanted)).id };
        }
        speakerId = added.current.id;
      }
      if (speakerId !== line.speakerId) await controls.setSpeaker(line, speakerId);
      onClose();
    } catch (problem) {
      setError(toAppError(problem));
      setBusy(false);
    }
  };

  const dot = (number: number) => (
    <span className="flex size-4 items-center justify-center" style={{ color: speakerColor(number) }}>
      <span className="size-2 rounded-full bg-current" />
    </span>
  );
  const form = `speaker-of-${line.id}`;

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && onClose()}
      title={isNew ? t("New speaker") : t("Change speaker")}
      description={t("Only this line changes. The other lines keep their speaker.")}
      size="sm"
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={onClose}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" type="submit" form={form} busy={busy}>
            {choice === NEW ? t("Add speaker") : t("Change speaker")}
          </Button>
        </>
      }
    >
      <form
        id={form}
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        {!isNew && (
          <Field label={t("Speaker")} error={missing && choice === null ? t("Choose who says this line.") : null}>
            <Select
              value={choice}
              onChange={setChoice}
              placeholder={t("Choose a speaker")}
              options={[
                ...speakers.map((speaker) => ({
                  value: speaker.id,
                  label: speakerName(speaker),
                  icon: dot(speaker.number),
                })),
                { value: NEW, label: t("New speaker…") },
              ]}
            />
          </Field>
        )}
        {choice === NEW && (
          <Field label={t("Name")} error={missing && name.trim() === "" ? t("Enter a name.") : null}>
            <Input value={name} onChange={setName} dir="auto" maxLength={60} placeholder={t("For example Mara")} />
          </Field>
        )}
        {error && <ErrorNotice error={error} compact />}
      </form>
    </Dialog>
  );
}
