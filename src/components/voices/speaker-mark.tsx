import { cn } from "@/lib/cn";

/**
 * The colours of the speakers in the transcript, for the light and the dark theme. The variables belong to
 * the transcript. The values after them count where it is not on screen.
 */
const COLORS = [
  "var(--speaker-1, light-dark(#1c639c, #86c4fe))",
  "var(--speaker-2, light-dark(#8c4d00, #efae75))",
  "var(--speaker-3, light-dark(#8d4068, #f1a2c7))",
  "var(--speaker-4, light-dark(#21703a, #8bd19a))",
  "var(--speaker-5, light-dark(#6a4e96, #c8aef8))",
  "var(--speaker-6, light-dark(#696100, #c8c26f))",
  "var(--speaker-7, light-dark(#00707e, #5ed1de))",
  "var(--speaker-8, light-dark(#954139, #faa498))",
];

/** The number of a speaker in the colour of the speaker, so that the colour never stands alone. */
export function SpeakerMark({ number, className }: { number: number; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex size-6.5 shrink-0 items-center justify-center rounded-full font-semibold text-2xs tabular-nums",
        className,
      )}
      style={{
        color: COLORS[(number - 1) % COLORS.length],
        backgroundColor: "color-mix(in srgb, currentColor 16%, transparent)",
      }}
    >
      {number}
    </span>
  );
}
