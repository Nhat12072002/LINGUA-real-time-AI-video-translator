import { Captions } from "lucide-react";
import { useMemo } from "react";
import { useShownSubtitles } from "@/components/subtitles/preview";
import { type SubtitleLine, SubtitleView } from "@/components/subtitles/SubtitleView";
import "@/components/subtitles/stage.css";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { formatClock } from "@/lib/format";
import { speakerName } from "@/stores/hooks";
import { useSettings } from "@/stores/settings";
import type { SpeakerProfile, TranscriptSegment } from "@/types";
import { showTab } from "./store";

/** The width in which a film is imagined. The stage shows it smaller as a whole, but large enough to read. */
const FILM_WIDTH = 760;

export interface LineStageProps {
  line: TranscriptSegment | undefined;
  speakers: readonly SpeakerProfile[];
  /** Width of the stage in pixels. */
  width: number;
}

/** The chosen line as a subtitle, with the look from the settings. */
export function LineStage({ line, speakers, width }: LineStageProps) {
  const subtitles = useShownSubtitles();
  const showsOriginal = useSettings((settings) => settings.features.originalSubtitles);
  const lines = useMemo(() => (line ? [toSubtitle(line, showsOriginal, speakers)] : []), [line, showsOriginal, speakers]);
  return (
    <figure aria-label={t("The chosen line as a subtitle")} className="flex shrink-0 flex-col gap-1.5">
      <div className="stage w-full rounded-lg" style={{ height: (width * 9) / 16 }}>
        {line ? (
          <div className="stage-window inset-y-2 w-full px-2">
            <SubtitleView lines={lines} settings={subtitles} scale={width / FILM_WIDTH} />
          </div>
        ) : (
          <div className="stage-message">
            <Captions className="size-5" aria-hidden />
            <p>{t("Choose a line to see it as a subtitle.")}</p>
          </div>
        )}
      </div>
      <figcaption className="flex min-h-7 items-center justify-between gap-3 text-ink-2 text-xs tabular-nums">
        {line ? t("{start} to {end}", { start: formatClock(line.startMs), end: formatClock(line.endMs) }) : ""}
        <Button variant="ghost" size="sm" className="-mr-2" onClick={() => showTab("appearance")}>
          {t("Change the look")}
        </Button>
      </figcaption>
    </figure>
  );
}

/** Without a translation the original is all there is to show. */
function toSubtitle(line: TranscriptSegment, showsOriginal: boolean, speakers: readonly SpeakerProfile[]): SubtitleLine {
  const speaker = speakers.find(({ id }) => id === line.speakerId);
  const translation = line.translatedText ? { text: line.translatedText, language: line.targetLanguage } : null;
  const original = line.originalText ? { text: line.originalText, language: line.sourceLanguage } : null;
  return {
    id: line.id,
    speaker: speaker ? speakerName(speaker) : null,
    translation,
    original: showsOriginal || !translation ? original : null,
    missing: line.translationStatus === "failed" && !translation ? "unavailable" : null,
    speaking: false,
    writing: false,
  };
}
