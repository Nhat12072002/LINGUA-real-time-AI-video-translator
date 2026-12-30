import { Copy, Save } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { create } from "zustand";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { SettingRow } from "@/components/ui/panel";
import { Skeleton } from "@/components/ui/progress";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import { type Message, msg, t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { titleOf } from "@/lib/format";
import { ipc, toAppError } from "@/lib/ipc";
import { showSuccess } from "@/lib/notify";
import { useAsync } from "@/lib/useAsync";
import type { AppError, ExportContent, ExportFormat, ExportOptions } from "@/types";
import { copyText } from "./copy";

interface Format {
  value: ExportFormat;
  label: string;
  /** Its name in the window of Windows that asks for a file name. */
  kind: string;
  help: string;
}

const listFormats = (): Format[] => [
  { value: "srt", label: "SRT", kind: t("SubRip subtitles"), help: t("Subtitles for nearly every video player.") },
  { value: "vtt", label: "WebVTT", kind: t("WebVTT subtitles"), help: t("Subtitles for videos on web pages.") },
  { value: "txt", label: t("Text"), kind: t("Text"), help: t("The dialogue to read, without a video.") },
];

const CONTENTS: { value: ExportContent; label: Message }[] = [
  { value: "translated", label: msg("Translation##the translated text") },
  { value: "original", label: msg("Original") },
  { value: "both", label: msg("Both##original and translation") },
];

const PREVIEW_ROWS = 40;
const LONGEST_SHIFT_S = 24 * 60 * 60;

interface LastChoice extends Omit<ExportOptions, "offsetMs" | "unnamedSpeaker"> {
  /** As typed, in seconds. It belongs to one video, so it is only remembered for that session. */
  shift: { sessionId: string; text: string };
}

/** The last choice, for as long as LINGUA runs. */
const useChoices = create<LastChoice>(() => ({
  format: "srt",
  content: "translated",
  includeSpeakers: false,
  includeTimestamps: true,
  shift: { sessionId: "", text: "0" },
}));

/** "1.5", "-2" and "1,5" in milliseconds. `null` for anything else. */
export function parseShift(text: string): number | null {
  const plain = text.trim().replace(",", ".").replace("−", "-");
  if (plain === "") return 0;
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(plain) || Math.abs(Number(plain)) > LONGEST_SHIFT_S) return null;
  return Math.round(Number(plain) * 1000);
}

export interface ExportDialogProps {
  sessionId: string;
  /** A button that opens the dialog. Leave it out and use `open` to open it from somewhere else. */
  trigger?: ReactNode;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
}

/** Saves or copies a session as subtitles or text, with a preview of the real file. */
export function ExportDialog({ sessionId, trigger, open: openFromOutside, onOpenChange }: ExportDialogProps) {
  const [openHere, setOpenHere] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const { shift, ...choice } = useChoices();
  const formats = listFormats();
  const open = openFromOutside ?? openHere;

  const { format, content, includeSpeakers, includeTimestamps } = choice;
  const hasTimes = format !== "txt" || includeTimestamps;
  const shiftText = shift.sessionId === sessionId ? shift.text : "0";
  const offsetMs = hasTimes ? parseShift(shiftText) : 0;
  // While a shift is not a number yet, the preview keeps the last one.
  const shownOffset = useRef(0);
  if (offsetMs !== null) shownOffset.current = offsetMs;
  const options: ExportOptions = {
    ...choice,
    offsetMs: shownOffset.current,
    // The backend puts the number in.
    unnamedSpeaker: t("Speaker {number}", { number: "{number}" }),
  };

  const preview = useAsync(
    async () => (open ? ipc.renderExport(sessionId, options) : undefined),
    [open, sessionId, format, content, includeSpeakers, includeTimestamps, options.offsetMs],
    { keepData: true },
  );
  const text = preview.data;
  const isEmpty = text !== undefined && text.replace("WEBVTT", "").trim() === "";
  const ready = offsetMs !== null && text !== undefined && !isEmpty && !preview.error;

  const setOpen = (next: boolean) => {
    if (saving) return;
    setError(null);
    setOpenHere(next);
    onOpenChange?.(next);
  };

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const kind = formats.find(({ value }) => value === format)?.kind ?? format;
      const { session } = await ipc.getSession(sessionId);
      const path = await ipc.exportSession(sessionId, options, kind, titleOf(session));
      // Without a path the user has closed the window for the file name, and may want to try again.
      if (path === null) return;
      setOpenHere(false);
      onOpenChange?.(false);
      showSuccess(t("File saved"), path);
    } catch (problem) {
      setError(toAppError(problem));
    } finally {
      setSaving(false);
    }
  };

  const copy = async () => {
    setError(null);
    try {
      // Not the text of the preview, which may still belong to the choice before.
      await copyText(await ipc.renderExport(sessionId, options), t("Copied to the clipboard"));
    } catch (problem) {
      setError(toAppError(problem));
    }
  };

  return (
    <Dialog
      trigger={trigger}
      open={open}
      onOpenChange={setOpen}
      size="lg"
      title={t("Export")}
      description={t("Only the text is saved, never sound or video.")}
      footer={
        <>
          <Button icon={Copy} disabled={!ready} onClick={() => void copy()}>
            {t("Copy")}
          </Button>
          <Button variant="primary" icon={Save} busy={saving} disabled={!ready} onClick={() => void save()}>
            {t("Save file")}
          </Button>
        </>
      }
    >
      <div className="grid grid-cols-[minmax(0,20rem)_minmax(0,1fr)] gap-6">
        <div className="flex flex-col gap-5">
          <Field label={t("Format")} help={formats.find(({ value }) => value === format)?.help}>
            <SegmentedControl stretch value={format} options={formats} onChange={(next) => useChoices.setState({ format: next })} />
          </Field>
          <Field
            label={t("Content")}
            help={content === "translated" ? t("A line without a translation keeps its original.") : undefined}
          >
            <SegmentedControl
              stretch
              value={content}
              options={CONTENTS.map((option) => ({ ...option, label: tr(option.label) }))}
              onChange={(next) => useChoices.setState({ content: next })}
            />
          </Field>
          <div className="rounded-lg border border-line">
            <SettingRow label={t("Speaker names")} className="px-4 py-3">
              <Switch checked={includeSpeakers} onChange={(next) => useChoices.setState({ includeSpeakers: next })} />
            </SettingRow>
            <SettingRow
              label={t("Times")}
              description={format === "txt" ? undefined : t("Subtitles always have them.")}
              className="px-4 py-3"
            >
              <Switch
                checked={hasTimes}
                disabled={format !== "txt"}
                onChange={(next) => useChoices.setState({ includeTimestamps: next })}
              />
            </SettingRow>
          </div>
          <Field
            label={t("Shift##the times of a file")}
            error={offsetMs === null ? t("Enter seconds, for example 1.5 or -2.") : null}
            help={
              hasTimes
                ? t("Lines the file up with the video. 2 shows every line two seconds later, -2 earlier.")
                : t("Text without times has nothing to shift.")
            }
          >
            <Input
              value={shiftText}
              onChange={(next) => useChoices.setState({ shift: { sessionId, text: next } })}
              inputMode="decimal"
              disabled={!hasTimes}
              end={<span className="pr-2">{t("seconds")}</span>}
              className="[&_input]:pr-18"
            />
          </Field>
        </div>
        <section aria-label={t("Preview")} className="flex min-w-0 flex-col gap-1.5">
          <h3 className="font-medium">{t("Preview")}</h3>
          <Preview
            text={text}
            isEmpty={isEmpty}
            isShifted={options.offsetMs !== 0}
            error={preview.error}
            onRetry={preview.reload}
          />
        </section>
      </div>
      {error && <ErrorNotice error={error} compact className="mt-5" />}
    </Dialog>
  );
}

interface PreviewProps {
  text: string | undefined;
  isEmpty: boolean;
  /** The backend leaves out lines that end before zero after the shift. */
  isShifted: boolean;
  error: AppError | null;
  onRetry: () => void;
}

/** The first rows are enough to see the format, and thousands would be slow to draw. */
function Preview({ text, isEmpty, isShifted, error, onRetry }: PreviewProps) {
  if (error) return <ErrorNotice error={error} onRetry={onRetry} compact />;
  const frame = "min-h-0 flex-1 basis-80 rounded-lg border border-line bg-frame";
  if (text === undefined) {
    return (
      <div className={cn(frame, "fade-in-0 flex animate-in flex-col gap-2.5 fill-mode-both p-4 delay-200 duration-150")}>
        {["w-1/6", "w-3/5", "w-4/5", "w-2/5"].map((width) => (
          <Skeleton key={width} className={cn("h-3", width)} />
        ))}
      </div>
    );
  }
  if (isEmpty) {
    return (
      <p className={cn(frame, "flex items-center justify-center p-6 text-center text-ink-2")}>
        {isShifted ? t("With this shift, no line is left in the file.") : t("This session has no lines to export.")}
      </p>
    );
  }
  const rows = text.trimEnd().split("\n");
  return (
    <div className={cn(frame, "relative overflow-hidden")}>
      <div
        tabIndex={0}
        role="region"
        aria-label={t("First lines of the file")}
        className="absolute inset-0 overflow-auto rounded-lg p-4 focus-visible:-outline-offset-2"
      >
        {/* `plaintext` gives every row the direction of its own text. */}
        <pre className="wrap-anywhere select-text whitespace-pre-wrap font-mono text-ink-2 text-xs [unicode-bidi:plaintext]">
          {rows.slice(0, PREVIEW_ROWS).join("\n")}
        </pre>
        {rows.length > PREVIEW_ROWS && (
          <p className="mt-3 text-ink-3 text-xs">{t("The file goes on after these rows.")}</p>
        )}
      </div>
    </div>
  );
}
