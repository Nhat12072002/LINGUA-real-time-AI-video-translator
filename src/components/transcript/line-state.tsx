import { AudioLines, CircleAlert, Clock, type LucideIcon, UserRoundPen, Volume2, VolumeX } from "lucide-react";
import type { ReactNode } from "react";
import { StatusDot } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import type { PreviewState, TranscriptSegment } from "@/types";
import { canRetranslate, isBeingTranslated, isBeingWritten, isCorrected, isSpeaking } from "./line";

/** The replay of this line, which the user has asked for. */
export const usePreview = (id: string): Exclude<PreviewState, "stopped"> | null =>
  useBackend(({ preview }) => (preview?.segmentId === id ? preview.state : null));

/** Appears a moment late, so that a step that takes no time does not flicker. */
function Waiting({ mark, children }: { mark: ReactNode; children: ReactNode }) {
  return (
    <span className="fade-in-0 inline-flex animate-in items-center gap-2 fill-mode-both text-ink-3 text-sm delay-150 duration-150 [&_svg]:size-3.5">
      <span className="flex w-3.5 justify-center">{mark}</span>
      {children}
    </span>
  );
}

/** Both only while a session runs, because a line that is still spoken is never stored. */
function SpeakingState() {
  const transcribing = useBackend(({ activity }) => activity.transcribing > 0 && !activity.hearingSpeech);
  if (transcribing) return <Waiting mark={<Spinner />}>{t("Transcribing")}</Waiting>;
  return <Waiting mark={<StatusDot tone="teal" active />}>{t("Still speaking")}</Waiting>;
}

function Problem({ text, reason, onRetry }: { text: string; reason: string | null; onRetry?: () => void }) {
  return (
    <span className="flex items-start gap-2 text-sm">
      <CircleAlert className="mt-1 size-3.5 shrink-0 text-warning" aria-hidden />
      <span className="wrap-anywhere min-w-0 py-0.5 text-ink-2">
        <span className="font-medium text-warning">{text}</span> {reason}
        {onRetry && (
          <Button variant="ghost" size="sm" className="-my-1 ml-1 h-6 px-2 text-accent hover:text-accent" onClick={onRetry}>
            {t("Try again")}
          </Button>
        )}
      </span>
    </span>
  );
}

export interface TranslationStateProps {
  line: TranscriptSegment;
  /** A new translation was asked for. */
  busy: boolean;
  onRetry?: () => void;
}

/** Stands where the translation will be, and says why there is none. */
export function TranslationState({ line, busy, onRetry }: TranslationStateProps) {
  if (isSpeaking(line)) return <SpeakingState />;
  if (line.transcriptionStatus === "failed") {
    return <Problem text={t("Not recognised.")} reason={fromBackend(line.error)} />;
  }
  if (busy || line.translationStatus === "translating") {
    return <Waiting mark={<Spinner />}>{t("Translating")}</Waiting>;
  }
  if (isBeingTranslated(line)) return <Waiting mark={<Clock aria-hidden />}>{t("Waiting for translation")}</Waiting>;
  return (
    <Problem
      text={t("Translation unavailable.")}
      reason={fromBackend(line.error)}
      onRetry={canRetranslate(line) ? onRetry : undefined}
    />
  );
}

type MarkTone = "quiet" | "live" | "warning";

interface MarkProps {
  icon: LucideIcon | "spinner" | "dot";
  text: string;
  /** Longer explanation. */
  detail?: string;
  tone?: MarkTone;
  /** Only the icon, for a state that needs no attention. The text is still read aloud. */
  iconOnly?: boolean;
}

const tones: Record<MarkTone, string> = { quiet: "text-ink-3", live: "text-teal", warning: "text-warning" };

function Mark({ icon: Icon, text, detail, tone = "quiet", iconOnly }: MarkProps) {
  return (
    <span title={detail ?? (iconOnly ? text : undefined)} className={cn("inline-flex shrink-0 items-center gap-1.5", tones[tone])}>
      {Icon === "spinner" ? (
        <Spinner className="[&_svg]:size-3.5" />
      ) : Icon === "dot" ? (
        <StatusDot tone="teal" active />
      ) : (
        <Icon className="size-3.5" aria-hidden />
      )}
      <span className={cn(iconOnly && "sr-only")}>{text}</span>
    </span>
  );
}

function voiceMark(line: TranscriptSegment, preview: ReturnType<typeof usePreview>): MarkProps | null {
  if (preview === "loading") return { icon: "spinner", text: t("Preparing voice") };
  if (preview === "playing") return { icon: "dot", text: t("Playing##the voice of a line"), tone: "live" };
  // Without a translation there was never anything to say, and that problem is shown already.
  if (!line.translatedText) return null;
  switch (line.voiceStatus) {
    case "generating":
      return { icon: "spinner", text: t("Creating voice") };
    case "ready":
      return { icon: AudioLines, text: t("Voice ready"), detail: t("Plays when it is its turn") };
    case "playing":
      return { icon: "dot", text: t("Playing##the voice of a line"), tone: "live" };
    case "played":
      return { icon: Volume2, text: t("Voice played"), iconOnly: true };
    // Too late, switched off, stopped, broken off: the state is the same, so the text fits all of them.
    case "skipped":
      return { icon: VolumeX, text: t("Voice skipped"), detail: t("This line was not spoken, or not to its end") };
    case "failed":
      return { icon: VolumeX, text: t("Voice failed"), detail: fromBackend(line.error) ?? undefined, tone: "warning" };
    case "off":
    case "pending":
      return null;
  }
}

/** Details at the edge of a row: a new translation on its way, a correction, the voice. */
export function LineMarks({ line, busy, className }: { line: TranscriptSegment; busy: boolean; className?: string }) {
  const voice = voiceMark(line, usePreview(line.id));
  const waits = isBeingTranslated(line) && !isBeingWritten(line);
  const again = line.translatedText && (busy || waits) && !isSpeaking(line);
  const failedAgain = line.translatedText && line.translationStatus === "failed";
  return (
    <span className={cn("flex min-w-0 items-center justify-end gap-3 whitespace-nowrap text-2xs", className)}>
      {again && <Mark icon="spinner" text={t("Translating again")} />}
      {failedAgain && !again && (
        <Mark
          icon={CircleAlert}
          text={t("New translation failed")}
          detail={fromBackend(line.error) ?? undefined}
          tone="warning"
        />
      )}
      {isCorrected(line) && <Mark icon={UserRoundPen} text={t("Corrected by you")} iconOnly />}
      {voice && <Mark {...voice} />}
    </span>
  );
}
