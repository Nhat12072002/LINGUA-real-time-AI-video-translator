import { Avatar, initialOf, speakerColor } from "@/components/avatar";
import { cn } from "@/lib/cn";
import { speakerName } from "@/stores/hooks";
import type { SpeakerProfile } from "@/types";
import "./transcript.css";

export interface SpeakerNameProps {
  speaker: Pick<SpeakerProfile, "name" | "number">;
  className?: string;
}

/** The name of a speaker with a mark in the same colour. */
export function SpeakerName({ speaker, className }: SpeakerNameProps) {
  const color = speakerColor(speaker.number);
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-1.5 font-medium", className)} style={{ color }}>
      <Avatar mark={speaker.name ? initialOf(speaker.name) : speaker.number} color={color} className="size-4.5 text-[10px]" />
      <span className="truncate" dir="auto">
        {speakerName(speaker)}
      </span>
    </span>
  );
}
