import type { CSSProperties } from "react";
import { cn } from "@/lib/cn";
import { speakerName } from "@/stores/hooks";
import type { SpeakerProfile } from "@/types";
import "./transcript.css";

const COLORS = 8;

/** The colour of a speaker number, the same in every list. Use it only next to the name. */
export const speakerColor = (number: number) => `var(--speaker-${((number - 1) % COLORS) + 1})`;

export interface SpeakerNameProps {
  speaker: Pick<SpeakerProfile, "name" | "number">;
  className?: string;
}

/** The name of a speaker with a dot in the same colour. */
export function SpeakerName({ speaker, className }: SpeakerNameProps) {
  const style: CSSProperties = { color: speakerColor(speaker.number) };
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-1.5 font-medium", className)} style={style}>
      <span className="size-1.5 shrink-0 rounded-full bg-current" aria-hidden />
      <span className="truncate" dir="auto">
        {speakerName(speaker)}
      </span>
    </span>
  );
}
