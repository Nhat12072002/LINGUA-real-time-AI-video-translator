import { type FormEvent, useState } from "react";
import { LanguageSelect } from "@/components/language-select";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input, Textarea } from "@/components/ui/input";
import { SettingRow } from "@/components/ui/panel";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import { ipc, toAppError } from "@/lib/ipc";
import { useSettings } from "@/stores/settings";
import type { AppError, GlossaryEntry, GlossaryInput, GlossaryKind } from "@/types";

const KINDS: { value: GlossaryKind; label: string; help: string }[] = [
  { value: "term", label: "Term", help: "A word or phrase with a fixed translation." },
  { value: "character_name", label: "Character name", help: "The name of a person, always written the same way." },
  { value: "keep_original", label: "Keep original", help: "Copied into the translation as it is, for example a brand." },
];

/** The name of a kind, as the dialog shows it. */
export const kindLabel = (kind: GlossaryKind) => KINDS.find(({ value }) => value === kind)?.label ?? kind;

const ANY = { label: "Any language" };

const EMPTY: GlossaryInput = {
  id: null,
  sourceTerm: "",
  targetTerm: "",
  sourceLanguage: null,
  targetLanguage: null,
  kind: "term",
  caseSensitive: false,
  note: null,
  enabled: true,
};

/** What the backend takes to save an entry again. */
export function toInput(entry: GlossaryEntry): GlossaryInput {
  const { createdAt: _, updatedAt: __, ...input } = entry;
  return input;
}

export interface GlossaryDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The entry to edit. Leave it out for a new one. */
  entry?: GlossaryEntry;
  /** First values of a new entry, for example the selected words of a line and its languages. */
  draft?: Partial<GlossaryInput>;
  /** The entry as it was saved, and whether translations use it now. The dialog closes by itself. */
  onSaved?: (entry: GlossaryEntry, hasEffect: boolean) => void;
}

/** Why no entry changes a translation at the moment, as the first part of a sentence. `null` when they work. */
function useObstacle(): string | null {
  const { name, supported } = useTranslatorCapability("glossary");
  const used = useSettings((settings) => settings.translation.useGlossary);
  if (!supported) return `${name} cannot use a glossary`;
  return used ? null : "The glossary is switched off";
}

/** Creates or edits an entry of the glossary. */
export function GlossaryDialog({ open, ...props }: GlossaryDialogProps) {
  const [opened, setOpened] = useState({ open, count: 0 });
  // Every opening starts with fresh fields, while closing keeps them until the dialog is gone.
  if (open !== opened.open) setOpened({ open, count: opened.count + (open ? 1 : 0) });
  return <Form key={opened.count} open={open} {...props} />;
}

function Form({ open, onOpenChange, entry, draft, onSaved }: GlossaryDialogProps) {
  const [input, setInput] = useState<GlossaryInput>(() => (entry ? toInput(entry) : { ...EMPTY, ...draft }));
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const obstacle = useObstacle();
  const change = (values: Partial<GlossaryInput>) => setInput((old) => ({ ...old, ...values }));

  const keepsOriginal = input.kind === "keep_original";
  const sourceTerm = input.sourceTerm.trim();
  const targetTerm = keepsOriginal ? sourceTerm : input.targetTerm.trim();

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    if (!sourceTerm || !targetTerm) return setTried(true);
    setBusy(true);
    setError(null);
    try {
      const saved = await ipc.saveGlossaryEntry({ ...input, sourceTerm, targetTerm, note: input.note?.trim() || null });
      onSaved?.(saved, obstacle === null && saved.enabled);
      onOpenChange(false);
    } catch (problem) {
      setError(toAppError(problem));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !busy && onOpenChange(next)}
      title={entry ? "Edit glossary entry" : "Add to glossary"}
      description={
        obstacle
          ? `${obstacle}, so the entry has no effect yet.`
          : "LINGUA uses it for every line that is translated from now on."
      }
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form="glossary-entry" busy={busy}>
            {entry ? "Save changes" : "Add entry"}
          </Button>
        </>
      }
    >
      <form id="glossary-entry" onSubmit={(event) => void save(event)} className="flex flex-col gap-4">
        <Field label={keepsOriginal ? "Word or phrase" : "Original"} error={tried && !sourceTerm ? "Enter the word or phrase as it is spoken." : null}>
          <Input
            value={input.sourceTerm}
            onChange={(value) => change({ sourceTerm: value })}
            lang={input.sourceLanguage ?? undefined}
            dir="auto"
          />
        </Field>
        {!keepsOriginal && (
          <Field label="Translation" error={tried && !targetTerm ? "Enter the translation." : null}>
            <Input
              value={input.targetTerm}
              onChange={(value) => change({ targetTerm: value })}
              lang={input.targetLanguage ?? undefined}
              dir="auto"
            />
          </Field>
        )}
        <Field label="Kind" help={KINDS.find(({ value }) => value === input.kind)?.help}>
          <SegmentedControl stretch value={input.kind} options={KINDS} onChange={(kind) => change({ kind })} />
        </Field>
        <div className="grid grid-cols-2 gap-4">
          <Field label="Spoken language">
            <LanguageSelect value={input.sourceLanguage} none={ANY} onChange={(sourceLanguage) => change({ sourceLanguage })} />
          </Field>
          <Field label="Translated into">
            <LanguageSelect value={input.targetLanguage} none={ANY} onChange={(targetLanguage) => change({ targetLanguage })} />
          </Field>
        </div>
        <Field label="Note" optional>
          <Textarea value={input.note ?? ""} onChange={(note) => change({ note })} dir="auto" className="max-h-32 min-h-14" />
        </Field>
      </form>
      <div className="mt-4 flex flex-col gap-4">
        <div className="rounded-lg border border-line">
          <SettingRow label="Match case" description="“Mark” then leaves the word “mark” alone." className="px-4 py-2.5">
            <Switch checked={input.caseSensitive} onChange={(caseSensitive) => change({ caseSensitive })} />
          </SettingRow>
          <SettingRow label="Use this entry" description="Switch it off to keep it for later." className="px-4 py-2.5">
            <Switch checked={input.enabled} onChange={(enabled) => change({ enabled })} />
          </SettingRow>
        </div>
        {error && <ErrorNotice error={error} compact />}
      </div>
    </Dialog>
  );
}
