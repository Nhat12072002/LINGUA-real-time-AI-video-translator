/** Which lines of a session the editor shows. */
import { hasFailed, isCorrected } from "@/components/transcript/line";
import { t } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { speakerName } from "@/stores/hooks";
import type { SpeakerProfile, TranscriptSegment } from "@/types";

/** A speaker id, or one of the fixed choices. */
export type LineFilter = "all" | "problems" | "corrected" | "nobody" | (string & {});

export function belongsTo(filter: LineFilter, line: TranscriptSegment): boolean {
  switch (filter) {
    case "all":
      return true;
    case "problems":
      return hasFailed(line);
    case "corrected":
      return isCorrected(line);
    case "nobody":
      return line.speakerId === null;
    default:
      return line.speakerId === filter;
  }
}

/** Only choices that show something, each with its number of lines. The chosen one stays, also when its last line is done. */
export function filterOptions(lines: readonly TranscriptSegment[], speakers: readonly SpeakerProfile[], chosen: LineFilter) {
  const choices: [LineFilter, string][] = [
    ["all", t("All lines")],
    ["problems", t("Without translation")],
    ["corrected", t("Corrected by you")],
    ...speakers.map((speaker): [LineFilter, string] => [speaker.id, speakerName(speaker)]),
    ...(speakers.length > 0 ? [["nobody", t("No speaker")] satisfies [LineFilter, string]] : []),
  ];
  return choices.flatMap(([value, label]) => {
    const count = lines.filter((line) => belongsTo(value, line)).length;
    return count > 0 || value === "all" || value === chosen ? [{ value, label: `${label} (${formatNumber(count)})` }] : [];
  });
}
