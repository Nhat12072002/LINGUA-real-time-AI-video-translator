import { Progress as Radix } from "radix-ui";
import { cn } from "@/lib/cn";

export interface ProgressProps {
  /** 0 to 1. `null` means that the end is not known. */
  value: number | null;
  /** What is progressing, for screen readers. */
  label: string;
  tone?: "accent" | "success" | "danger";
  className?: string;
}

const tones = { accent: "bg-accent-solid", success: "bg-success", danger: "bg-danger" };

export function Progress({ value, label, tone = "accent", className }: ProgressProps) {
  const percent = value === null ? null : Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <Radix.Root
      value={percent}
      aria-label={label}
      className={cn("h-1.5 w-full overflow-hidden rounded-full bg-hover", className)}
    >
      <Radix.Indicator
        className={cn(
          "h-full rounded-full",
          tones[tone],
          percent === null ? "w-1/3 animate-indeterminate" : "transition-[width] duration-200 ease-out",
        )}
        style={percent === null ? undefined : { width: `${percent}%` }}
      />
    </Radix.Root>
  );
}

/** Takes the place of content that is loading. Give it the size of that content. */
export const Skeleton = ({ className }: { className?: string }) => (
  <div aria-hidden className={cn("animate-pulse rounded-md bg-hover", className)} />
);
