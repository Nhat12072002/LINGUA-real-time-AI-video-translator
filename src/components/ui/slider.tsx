import { Slider as Radix } from "radix-ui";
import { useState } from "react";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";

export interface SliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  /** Called when the thumb is released and after a key press. Save here. */
  onChange: (value: number) => void;
  /** Called while the thumb moves, for a live preview. */
  onSlide?: (value: number) => void;
  /** Turns the value into text with its unit, for example `(v) => `${v} px``. */
  format?: (value: number) => string;
  label?: string;
  disabled?: boolean;
  className?: string;
}

export function Slider({
  value,
  min,
  max,
  step = 1,
  onChange,
  onSlide,
  format = String,
  label,
  disabled,
  className,
}: SliderProps) {
  const { id, ...field } = useFieldProps({ label });
  // Set only while the thumb moves. The saved value counts the rest of the time.
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? value;
  // The text gets the width of the longest value, so the track does not move.
  const width = Math.max(...[min, max, value].map((v) => format(v).length));
  return (
    <div className={cn("flex w-full items-center gap-3", disabled && "opacity-45", className)}>
      <Radix.Root
        id={id}
        value={[shown]}
        min={min}
        max={max}
        step={step}
        disabled={disabled}
        onValueChange={([next = value]) => {
          setDraft(next);
          onSlide?.(next);
        }}
        onValueCommit={([next = value]) => {
          setDraft(null);
          if (next !== value) onChange(next);
        }}
        // A thumb that is back where it started is no commit for Radix.
        onLostPointerCapture={() => setDraft(null)}
        className="relative flex h-5 min-w-20 flex-1 touch-none select-none items-center"
      >
        <Radix.Track className="relative h-1 grow rounded-full bg-line-strong">
          <Radix.Range className="absolute h-full rounded-full bg-accent-solid" />
        </Radix.Track>
        <Radix.Thumb
          {...field}
          aria-valuetext={format(shown)}
          className="block size-4 rounded-full border border-line-strong bg-white shadow-raised transition-shadow duration-150 hover:ring-4 hover:ring-accent/20"
        />
      </Radix.Root>
      <output
        aria-hidden
        className="shrink-0 text-right text-ink-2 text-xs tabular-nums"
        style={{ minWidth: `${width}ch` }}
      >
        {format(shown)}
      </output>
    </div>
  );
}
