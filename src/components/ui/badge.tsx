import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export type Tone = "neutral" | "accent" | "teal" | "success" | "warning" | "danger";

const badgeTones: Record<Tone, string> = {
  neutral: "bg-hover text-ink-2",
  accent: "bg-accent/14 text-accent",
  teal: "bg-teal/13 text-teal",
  success: "bg-success/13 text-success",
  warning: "bg-warning/14 text-warning",
  danger: "bg-danger/13 text-danger",
};

export interface BadgeProps {
  tone?: Tone;
  icon?: LucideIcon;
  children: ReactNode;
  className?: string;
}

/** One or two words about a thing: "Local", "Recommended", "Not installed". */
export function Badge({ tone = "neutral", icon: Icon, children, className }: BadgeProps) {
  return (
    <span
      className={cn(
        "inline-flex h-5 shrink-0 items-center gap-1 whitespace-nowrap rounded-sm px-1.5 font-medium text-2xs",
        badgeTones[tone],
        className,
      )}
    >
      {Icon && <Icon className="size-3" aria-hidden />}
      {children}
    </span>
  );
}

const dotTones: Record<Tone, string> = {
  neutral: "text-ink-3",
  accent: "text-accent",
  teal: "text-teal",
  success: "text-success",
  warning: "text-warning",
  danger: "text-danger",
};

export interface StatusDotProps {
  tone: Tone;
  /** A soft ring, for something that goes on right now. It does not move, because the browser would then draw the
   * whole window again for every picture of the screen. */
  active?: boolean;
  /** Needed when no text next to the dot says the same: colour alone is not enough. */
  label?: string;
  className?: string;
}

export function StatusDot({ tone, active, label, className }: StatusDotProps) {
  return (
    <span className={cn("relative inline-flex size-2 shrink-0", dotTones[tone], className)}>
      {active && <span className="absolute -inset-1 rounded-full bg-current opacity-25" />}
      <span className="relative size-full rounded-full bg-current" />
      {label && <span className="sr-only">{label}</span>}
    </span>
  );
}
