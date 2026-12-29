import { type FormEvent, useMemo, useState } from "react";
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
import { type Message, msg, t, tr } from "@/i18n";
import { ipc, toAppError } from "@/lib/ipc";
import { useSettings } from "@/stores/settings";
import type { AppError, GlossaryEntry, GlossaryInput, GlossaryKind } from "@/types";

const KINDS: { value: GlossaryKind; label: Message; help: Message }[] = [
  { value: "term", label: msg("Term"), help: msg("A word or phrase with a fixed translation.") },
  {
    value: "character_name",
    label: msg("Character name"),
    help: msg("The name of a person, always written the same way."),
  },
  {
    value: "keep_original",
    label: msg("Keep original"),
    help: msg("Copied into the translation as it is, for example a brand."),
  },
];

const findKind = (kind: GlossaryKind) => KINDS.find(({ value }) => value === kind);

/** The name of a kind, as the dialog shows it. */
export function kindLabel(kind: GlossaryKind): string {
  const found = findKind(kind);
  return found ? tr(found.label) : kind;
}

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

/** Why no entry changes a translation at the moment. `null` when they work. */
function useObstacle(): string | null {
  const { name, supported } = useTranslatorCapability("glossary");
  const used = useSettings((settings) => settings.translation.useGlossary);
  if (!supported) return t("{name} cannot use a glossary, so the entry has no effect yet.", { name });
  return used ? null : t("The glossary is switched off, so the entry has no effect yet.");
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
  // The lists of languages are made again for every new object.
  const anyLanguage = useMemo(() => ({ label: t("Any language") }), []);
  const change = (values: Partial<GlossaryInput>) => setInput((old) => ({ ...old, ...values }));

  const kind = findKind(input.kind);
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
      title={entry ? t("Edit glossary entry") : t("Add to glossary")}
      description={obstacle ?? t("LINGUA uses it for every line that is translated from now on.")}
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={() => onOpenChange(false)}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" type="submit" form="glossary-entry" busy={busy}>
            {entry ? t("Save changes") : t("Add entry")}
          </Button>
        </>
      }
    >
      <form id="glossary-entry" onSubmit={(event) => void save(event)} className="flex flex-col gap-4">
        <Field
          label={keepsOriginal ? t("Word or phrase") : t("Original")}
          error={tried && !sourceTerm ? t("Enter the word or phrase as it is spoken.") : null}
        >
          <Input
            value={input.sourceTerm}
            onChange={(value) => change({ sourceTerm: value })}
            lang={input.sourceLanguage ?? undefined}
            dir="auto"
          />
        </Field>
        {!keepsOriginal && (
          <Field
            label={t("Translation##the translated text")}
            error={tried && !targetTerm ? t("Enter the translation.") : null}
          >
            <Input
              value={input.targetTerm}
              onChange={(value) => change({ targetTerm: value })}
              lang={input.targetLanguage ?? undefined}
              dir="auto"
            />
          </Field>
        )}
        <Field label={t("Kind")} help={kind && tr(kind.help)}>
          <SegmentedControl
            stretch
            value={input.kind}
            options={KINDS.map(({ value, label }) => ({ value, label: tr(label) }))}
            onChange={(next) => change({ kind: next })}
          />
        </Field>
        <div className="grid grid-cols-2 gap-4">
          <Field label={t("Spoken language")}>
            <LanguageSelect
              value={input.sourceLanguage}
              none={anyLanguage}
              onChange={(sourceLanguage) => change({ sourceLanguage })}
            />
          </Field>
          <Field label={t("Translated into")}>
            <LanguageSelect
              value={input.targetLanguage}
              none={anyLanguage}
              onChange={(targetLanguage) => change({ targetLanguage })}
            />
          </Field>
        </div>
        <Field label={t("Note")} optional>
          <Textarea value={input.note ?? ""} onChange={(note) => change({ note })} dir="auto" className="max-h-32 min-h-14" />
        </Field>
      </form>
      <div className="mt-4 flex flex-col gap-4">
        <div className="rounded-lg border border-line">
          <SettingRow
            label={t("Match case")}
            description={t("“Mark” then leaves the word “mark” alone.")}
            className="px-4 py-2.5"
          >
            <Switch checked={input.caseSensitive} onChange={(caseSensitive) => change({ caseSensitive })} />
          </SettingRow>
          <SettingRow
            label={t("Use this entry")}
            description={t("Switch it off to keep it for later.")}
            className="px-4 py-2.5"
          >
            <Switch checked={input.enabled} onChange={(enabled) => change({ enabled })} />
          </SettingRow>
        </div>
        {error && <ErrorNotice error={error} compact />}
      </div>
    </Dialog>
  );
}
