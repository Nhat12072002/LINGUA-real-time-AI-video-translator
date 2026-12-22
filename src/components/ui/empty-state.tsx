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
      <span className="flex size-11 items-center justify-center rounded-lg border border-line bg-raised text-ink-2 shadow-raised">
        <Icon className="size-5" aria-hidden />
      </span>
      <h3 className="mt-4 font-semibold text-md">{title}</h3>
      {description && <p className="mt-1 max-w-sm text-balance text-ink-2">{description}</p>}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}
