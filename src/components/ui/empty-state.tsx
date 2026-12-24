import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export interface EmptyStateProps {
  icon: LucideIcon;
  title: string;
  /** Why it is empty and what fills it. */
  description?: ReactNode;
  /** One button that leads out of here. */
  action?: ReactNode;
  className?: string;
}

/** Stands where a list would be. */
export function EmptyState({ icon: Icon, title, description, action, className }: EmptyStateProps) {
  return (
    <div className={cn("flex flex-col items-center justify-center px-6 py-12 text-center", className)}>
      <span
        aria-hidden
        className="relative isolate flex size-14 items-center justify-center rounded-xl border border-accent/25 bg-raised text-accent shadow-raised before:absolute before:-inset-2.5 before:-z-10 before:rounded-[28px] before:border before:border-accent/12 after:absolute after:-inset-8 after:-z-20 after:rounded-full after:bg-radial after:from-accent/16 after:to-transparent after:to-70%"
      >
        <Icon className="size-6" strokeWidth={1.7} />
      </span>
      <h3 className="mt-6 font-semibold text-md">{title}</h3>
      {description && <p className="mt-1 max-w-sm text-balance text-ink-2">{description}</p>}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}
