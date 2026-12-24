import type { CSSProperties } from "react";
import { cn } from "@/lib/cn";

const TINTS = 8;

/** The colour of a speaker number, the same in every list. Colour never stands alone: a name or number is next to it. */
export const speakerColor = (number: number) => `var(--speaker-${((number - 1) % TINTS) + 1})`;

/** Always the same colour for the same name, so that a voice is easy to find again. */
export function colorOf(name: string): string {
  let hash = 0;
  for (const letter of name) hash = (hash * 31 + (letter.codePointAt(0) ?? 0)) >>> 0;
  return speakerColor((hash % TINTS) + 1);
}

/** A round mark in the colour of a person, with the first letter of the name or the number of a speaker without one. */
export function Avatar({ mark, color, className }: { mark: string | number; color: string; className?: string }) {
  const style: CSSProperties = {
    color,
    backgroundColor: "color-mix(in srgb, currentColor 16%, transparent)",
    boxShadow: "inset 0 0 0 1px color-mix(in srgb, currentColor 32%, transparent)",
  };
  return (
    <span
      aria-hidden
      style={style}
      className={cn(
        "inline-flex size-6.5 shrink-0 items-center justify-center rounded-full font-semibold text-2xs uppercase tabular-nums",
        className,
      )}
    >
      {mark}
    </span>
  );
}

/** The first letter of a name, also of one outside the basic alphabet. */
export const initialOf = (name: string) => [...name.trim()][0] ?? "";
