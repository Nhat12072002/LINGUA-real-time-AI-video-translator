import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Textarea } from "@/components/ui/input";
import { Kbd } from "@/components/ui/kbd";
import { msg, t, tr } from "@/i18n";
import { toAppError } from "@/lib/ipc";
import type { AppError, SegmentPatch, TranscriptSegment } from "@/types";
import { type LineDraft, useControls } from "./controls";
import { isTargetLanguage } from "./line";

const KEYS = [
  ["Enter", msg("Save")],
  ["Shift+Enter", msg("New row")],
  ["Esc", msg("Cancel")],
] as const;

/**
 * Edits both texts of a line in its place. Enter saves, Shift+Enter makes a new row, Escape cancels.
 * A field that was not touched follows the line, so a translation that arrives meanwhile is not lost.
 */
export function LineEditor({ line }: { line: TranscriptSegment }) {
  const controls = useControls();
  const [draft, setDraft] = useState<LineDraft>(
    () => controls.drafts.get(line.id) ?? { original: null, translation: null },
  );
  const { original, translation } = draft;
  const [busy, setBusy] = useState(false);
  const [tried, setTried] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const box = useRef<HTMLDivElement>(null);

  // There is nothing to translate when the line was spoken in the target language.
  const hasTranslation = !isTargetLanguage(line) || line.translatedText !== null;
  const emptyOriginal = original !== null && original.trim() === "";
  const emptyTranslation = translation !== null && translation.trim() === "" && Boolean(line.translatedText);

  useEffect(() => {
    const fields = box.current?.querySelectorAll("textarea") ?? [];
    // A wrong translation is the most frequent reason to be here.
    const field = line.translatedText ? fields[fields.length - 1] : fields[0];
    field?.focus({ preventScroll: true });
    field?.setSelectionRange(field.value.length, field.value.length);
    box.current?.scrollIntoView({ block: "nearest" });
    // Only once, when the editor opens.
  }, []);

  const change = (part: Partial<LineDraft>) => {
    const next = { ...draft, ...part };
    controls.drafts.set(line.id, next);
    setDraft(next);
  };

  const save = async () => {
    if (busy) return;
    if (emptyOriginal || emptyTranslation) return setTried(true);
    const patch: SegmentPatch = {};
    if (original !== null && original.trim() !== line.originalText) patch.originalText = original.trim();
    if (translation !== null && translation.trim() !== (line.translatedText ?? "")) {
      patch.translatedText = translation.trim();
    }
    if (Object.keys(patch).length === 0) return controls.closeEditor(line.id);
    setBusy(true);
    setError(null);
    try {
      await controls.save(line, patch);
    } catch (problem) {
      setError(toAppError(problem));
      setBusy(false);
    }
  };

  const onKeyDown = (event: KeyboardEvent) => {
    // While an input method is open, Enter and Escape belong to it.
    if (event.nativeEvent.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      // While the text is being saved it stays here, in case that fails.
      if (!busy) controls.closeEditor(line.id);
    } else if (event.key === "Enter" && !event.shiftKey && event.target instanceof HTMLTextAreaElement) {
      event.preventDefault();
      // The key that has opened the editor may still be held down.
      if (!event.repeat) void save();
    }
  };

  return (
    <div
      ref={box}
      role="group"
      aria-label={t("Edit line")}
      onKeyDown={onKeyDown}
      className="flex flex-col gap-3 pt-1.5 pb-1"
    >
      <Field label={t("Original")} error={tried && emptyOriginal ? t("The original cannot be empty.") : null}>
        <Textarea
          value={original ?? line.originalText}
          onChange={(text) => change({ original: text })}
          lang={line.sourceLanguage ?? undefined}
          dir="auto"
          data-dialogue
          className="min-h-9"
        />
      </Field>
      {hasTranslation && (
        <Field
          label={t("Translation##the translated text")}
          error={tried && emptyTranslation ? t("The translation cannot be empty.") : null}
        >
          <Textarea
            value={translation ?? line.translatedText ?? ""}
            onChange={(text) => change({ translation: text })}
            lang={line.targetLanguage}
            dir="auto"
            data-dialogue
            className="min-h-9 text-md"
          />
        </Field>
      )}
      {error && <ErrorNotice error={error} compact />}
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="primary" size="sm" busy={busy} onClick={() => void save()}>
          {t("Save")}
        </Button>
        <Button variant="ghost" size="sm" disabled={busy} onClick={() => controls.closeEditor(line.id)}>
          {t("Cancel")}
        </Button>
        <span className="ml-auto flex items-center gap-3 text-2xs text-ink-3">
          {KEYS.map(([keys, text]) => (
            <span key={keys} className="flex items-center gap-1.5">
              <Kbd keys={keys} /> {tr(text)}
            </span>
          ))}
        </span>
      </div>
    </div>
  );
}
