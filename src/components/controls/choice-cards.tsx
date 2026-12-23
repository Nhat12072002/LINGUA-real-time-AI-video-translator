import { Check } from "lucide-react";
import { RadioGroup as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export interface ChoiceCard<T extends string> {
  value: T;
  label: string;
  description?: string;
  /** Drawn above the texts: an icon or a small picture. */
  picture: ReactNode;
}

interface ChoiceCardsProps<T extends string> {
  value: T;
  options: readonly ChoiceCard<T>[];
  onChange: (value: T) => void;
  label: string;
  /** Lets the picture reach the edges of the card. */
  bleed?: boolean;
  /** The columns of the grid. */
  className?: string;
}

/** One choice of a few that deserve a picture. For plain words use `SegmentedControl`. */
export function ChoiceCards<T extends string>({ value, options, onChange, label, bleed, className }: ChoiceCardsProps<T>) {
  return (
    <Radix.Root
      aria-label={label}
      value={value}
      onValueChange={(next) => {
        const option = options.find((other) => other.value === next);
        if (option) onChange(option.value);
      }}
      className={cn("grid gap-3", className)}
    >
      {options.map((option) => (
        <Radix.Item
          key={option.value}
          value={option.value}
          aria-label={option.label}
          aria-description={option.description}
          className="group flex min-w-0 flex-col overflow-hidden rounded-lg border border-line-strong bg-raised text-left shadow-raised transition-[border-color,background-color] duration-150 ease-out hover:border-track data-[state=checked]:border-accent data-[state=checked]:bg-accent/8"
        >
          {bleed ? (
            option.picture
          ) : (
            <span className="px-3.5 pt-3.5 text-ink-2 group-data-[state=checked]:text-accent">{option.picture}</span>
          )}
          <span
            className={cn(
              "flex w-full items-center gap-2",
              bleed ? "h-8.5 px-3" : "px-3.5 pt-2",
              !bleed && !option.description && "pb-3.5",
            )}
          >
            <span className="min-w-0 flex-1 truncate font-medium">{option.label}</span>
            <span className="flex size-4 shrink-0 items-center justify-center rounded-full bg-accent-solid text-white opacity-0 transition-opacity duration-150 group-data-[state=checked]:opacity-100">
              <Check className="size-3" strokeWidth={3} aria-hidden />
            </span>
          </span>
          {option.description && (
            <span className="text-pretty px-3.5 pt-0.5 pb-3.5 text-ink-2 text-xs">{option.description}</span>
          )}
        </Radix.Item>
      ))}
    </Radix.Root>
  );
}
