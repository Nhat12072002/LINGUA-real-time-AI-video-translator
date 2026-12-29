import { type KeyboardEvent, memo, useId, useLayoutEffect, useRef } from "react";
import { useStore } from "zustand";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { formatClock } from "@/lib/format";
import { useLanguage } from "@/stores/hooks";
import type { SpeakerProfile, TranscriptSegment } from "@/types";
import { type Density, useControls, useListState } from "./controls";
import { copyText } from "./copy";
import { Highlight } from "./highlight";
import {
  canRetranslate,
  canSpeak,
  goesOn,
  isBeingTranslated,
  isBeingWritten,
  isOriginalOnly,
  isSpeaking,
  isTargetLanguage,
} from "./line";
import { LineActions } from "./line-actions";
import { LineEditor } from "./line-editor";
import { LineMarks, TranslationState, usePreview } from "./line-state";
import { SpeakerMenu } from "./speaker-menu";
import { SpeakerName } from "./speaker-name";

export interface TranscriptLineProps {
  line: TranscriptSegment;
  speakers: readonly SpeakerProfile[];
  density: Density;
  /** The language is shown, because it differs from the line before. */
  showLanguage: boolean;
  /** The Tab key enters the list at this row. */
  tabbable: boolean;
  position: number;
  /** -1 while the dialogue still grows. */
  total: number;
}

/**
 * One line of the dialogue. The original comes first, because it is there first: when the translation arrives,
 * it fills the place below, and nothing moves.
 */
export const TranscriptLine = memo(function TranscriptLine({
  line,
  speakers,
  density,
  showLanguage,
  tabbable,
  position,
  total,
}: TranscriptLineProps) {
  const controls = useControls();
  const row = useRef<HTMLElement>(null);
  const offer = useRef<HTMLButtonElement>(null);
  const id = useId();
  const editing = useListState((state) => state.editing.includes(line.id));
  const outdated = useListState((state) => state.outdated.includes(line.id));
  const busy = useListState((state) => state.translating.includes(line.id));
  const isMatch = useStore(controls.search, (state) => state.current === line.id);
  const preview = usePreview(line.id);
  const speaker = speakers.find((candidate) => candidate.id === line.speakerId);
  const comfortable = density === "comfortable";
  const speaking = isSpeaking(line);

  // The editor takes the focus with it when it closes.
  const wasEditing = useRef(editing);
  useLayoutEffect(() => {
    if (wasEditing.current && !editing && document.activeElement === document.body) {
      (offer.current ?? row.current)?.focus({ preventScroll: true });
    }
    wasEditing.current = editing;
  }, [editing]);

  /** The offer disappears, so the focus goes back to the row first. */
  const answer = (action: () => void) => {
    row.current?.focus({ preventScroll: true });
    action();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.target !== event.currentTarget) {
      // Out of the buttons of the row, back to the row itself.
      if (event.key === "Escape" && !editing && row.current?.contains(document.activeElement)) row.current.focus();
      return;
    }
    if (speaking || editing) return;
    // A key that is held down acts once. The voice would start and stop, and the editor open and close, again and again.
    const once = (action: () => void) => {
      event.preventDefault();
      if (!event.repeat) action();
    };
    const copied = line.translatedText || line.originalText;
    if (event.key === "Enter" || event.key === "F2") once(() => controls.openEditor(line.id));
    else if (event.key === " " && preview !== null) once(controls.stop);
    else if (event.key === " " && canSpeak(line)) once(() => controls.play(line));
    else if (event.key === "c" && event.ctrlKey && window.getSelection()?.isCollapsed !== false && copied) {
      once(() => void copyText(copied, line.translatedText ? t("Translation copied") : t("Original copied")));
    }
  };

  return (
    <article
      ref={row}
      data-line={line.id}
      tabIndex={tabbable ? 0 : -1}
      aria-labelledby={`${id}-meta`}
      aria-describedby={editing ? undefined : `${id}-text`}
      aria-posinset={position}
      aria-setsize={total}
      onKeyDown={onKeyDown}
      className={cn(
        "group/line relative grid grid-cols-[minmax(0,1fr)_auto] rounded-lg transition-colors duration-150 ease-out focus-visible:-outline-offset-2",
        !editing && "hover:bg-hover/45 focus-within:bg-hover/45 has-data-[state=open]:bg-hover/45",
        editing && "bg-surface ring-1 ring-line",
        isMatch && !editing && "bg-accent/8",
        comfortable
          ? "gap-y-1 px-4 py-2.5"
          : "gap-x-4 gap-y-0.5 px-3 py-2 @2xl:grid-cols-[11rem_minmax(0,1fr)_7.5rem]",
      )}
    >
      <header
        id={`${id}-meta`}
        className={cn(
          "flex h-5 min-w-0 items-center gap-2.5 text-xs",
          // Columns: the time, and next to it the speaker with the language below.
          !comfortable && "@2xl:grid @2xl:h-auto @2xl:auto-rows-[1.25rem] @2xl:gap-y-0 @2xl:grid-cols-[3rem_minmax(0,1fr)] @2xl:self-start",
        )}
      >
        <time className="shrink-0 text-ink-3 tabular-nums">{formatClock(line.startMs)}</time>
        {/* Who speaks is decided again when the line is complete, so a choice would not last. */}
        {speaker && speaking && <SpeakerName speaker={speaker} />}
        {speaker && !speaking && (
          <SpeakerMenu line={line} speaker={speaker} speakers={speakers} tabbable={tabbable} />
        )}
        {showLanguage && line.sourceLanguage && (
          <LanguageName code={line.sourceLanguage} className={comfortable ? undefined : "@2xl:col-start-2"} />
        )}
      </header>

      {!editing && (
        <LineMarks
          line={line}
          busy={busy}
          className={cn(
            "col-start-2 row-start-1 h-5 transition-[translate,padding] duration-150 ease-out",
            // Makes room for the buttons, which appear at the same place.
            "group-hover/line:pr-30 group-focus-within/line:pr-30 group-has-data-[state=open]/line:pr-30",
            !comfortable &&
              "@2xl:col-start-3 @2xl:pr-0! @2xl:group-focus-within/line:translate-y-5.5 @2xl:group-hover/line:translate-y-5.5 @2xl:group-has-data-[state=open]/line:translate-y-5.5",
          )}
        />
      )}

      <div
        id={`${id}-text`}
        className={cn(
          "col-span-2 min-w-0",
          !comfortable && "@2xl:col-span-1 @2xl:col-start-2 @2xl:row-start-1",
          editing && "@2xl:col-span-2",
        )}
      >
        {editing ? (
          <LineEditor line={line} />
        ) : (
          <Texts line={line} busy={busy} comfortable={comfortable} onRetry={() => controls.retranslate(line)} />
        )}
        {outdated && !editing && !busy && canRetranslate(line) && (
          <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border border-line bg-raised py-1.5 pr-1.5 pl-3">
            <p className="min-w-0 flex-1 basis-56 text-ink-2 text-xs">
              {line.translationStatus === "edited"
                ? t("The original has changed. A new translation replaces the one you wrote.")
                : t("The original has changed. The translation may no longer fit.")}
            </p>
            <div className="flex gap-1">
              <Button variant="ghost" size="sm" onClick={() => answer(() => controls.keepTranslation(line.id))}>
                {line.translatedText ? t("Keep it") : t("Not now")}
              </Button>
              <Button ref={offer} size="sm" onClick={() => answer(() => void controls.translate(line))}>
                {line.translatedText ? t("Translate again") : t("Translate")}
              </Button>
            </div>
          </div>
        )}
      </div>

      {!editing && !speaking && (
        <LineActions
          line={line}
          tabbable={tabbable}
          className="absolute top-1.5 right-2 opacity-0 transition-opacity duration-150 ease-out group-focus-within/line:opacity-100 group-hover/line:opacity-100 group-has-data-[state=open]/line:opacity-100"
        />
      )}
    </article>
  );
});

function LanguageName({ code, className }: { code: string; className?: string }) {
  const language = useLanguage(code);
  return <span className={cn("min-w-0 truncate text-ink-3", className)}>{language?.name ?? code}</span>;
}

interface TextsProps {
  line: TranscriptSegment;
  busy: boolean;
  comfortable: boolean;
  onRetry: () => void;
}

function Texts({ line, busy, comfortable, onRetry }: TextsProps) {
  // Longer rows are hard to read.
  const text = "wrap-anywhere max-w-3xl whitespace-pre-wrap";
  const main = cn(text, "text-ink", comfortable ? "text-lg" : "text-md");
  const second = cn(text, comfortable ? "text-sm" : "text-xs");
  const original = <Highlight text={line.originalText} lineId={line.id} />;
  const speaking = isSpeaking(line);

  if (isOriginalOnly(line) && !busy) {
    return (
      <>
        {isTargetLanguage(line) && <AlreadyTranslated code={line.targetLanguage} className={second} />}
        <p data-part="original" data-dialogue lang={line.sourceLanguage ?? undefined} dir="auto" className={cn(main, "select-text")}>
          {original}
        </p>
      </>
    );
  }
  const writing = isBeingWritten(line);
  // The old translation gives way to a new one.
  const redoing = busy || (isBeingTranslated(line) && !writing);
  return (
    <>
      {line.originalText !== "" && (
        <p
          data-part="original"
          data-dialogue
          lang={line.sourceLanguage ?? undefined}
          dir="auto"
          className={cn(second, "select-text", line.translatedText || speaking ? "text-ink-2" : "text-ink")}
        >
          {original}
          {speaking && goesOn(line.originalText) && <span aria-hidden>…</span>}
        </p>
      )}
      {line.translatedText ? (
        <p
          data-part="translation"
          data-dialogue
          lang={line.targetLanguage}
          dir="auto"
          className={cn(main, "select-text transition-opacity duration-150", redoing && "opacity-55")}
        >
          <Highlight text={line.translatedText} lineId={line.id} />
          {writing && !redoing && goesOn(line.translatedText) && <span aria-hidden>…</span>}
        </p>
      ) : (
        // As high as one row of the translation, so that the row does not grow when it arrives.
        <div data-dialogue lang={line.targetLanguage} className={cn(main, "flex min-h-[1lh] items-center")}>
          <TranslationState line={line} busy={busy} onRetry={onRetry} />
        </div>
      )}
    </>
  );
}

function AlreadyTranslated({ code, className }: { code: string; className: string }) {
  const language = useLanguage(code);
  return (
    <p className={cn(className, "text-ink-3")}>
      {t("Already in {language}", { language: inSentence(language?.name ?? code) })}
    </p>
  );
}
