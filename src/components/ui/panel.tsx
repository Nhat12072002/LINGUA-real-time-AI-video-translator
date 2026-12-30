import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { FieldProvider, useFieldIds } from "./field";

export interface PanelProps {
  title?: string;
  description?: ReactNode;
  /** Buttons at the right of the title. */
  actions?: ReactNode;
  /** `false` lets rows and lists reach the edges. `SettingRow` needs that. */
  padded?: boolean;
  children?: ReactNode;
  className?: string;
  /** For the area below the title, for example to let it scroll. */
  contentClassName?: string;
}

/** A surface that groups things that belong together. Do not put a panel into a panel. */
export function Panel({
  title,
  description,
  actions,
  padded = true,
  children,
  className,
  contentClassName,
}: PanelProps) {
  const hasHeader = Boolean(title || actions);
  return (
    <section
      aria-label={title}
      className={cn("flex min-w-0 flex-col rounded-lg border border-line bg-surface shadow-panel", className)}
    >
      {hasHeader && (
        <header className={cn("flex min-h-8 items-center gap-4 px-5 pt-4", padded ? "pb-1" : "pb-3")}>
          <div className="min-w-0 flex-1">
            {title && <h2 className="font-semibold text-md">{title}</h2>}
            {description && <p className="mt-0.5 text-ink-2">{description}</p>}
          </div>
          {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
        </header>
      )}
      <div
        className={cn(
          "min-w-0 flex-1",
          padded ? (hasHeader ? "px-5 pt-3 pb-5" : "p-5") : hasHeader && "border-line border-t",
          contentClassName,
        )}
      >
        {children}
      </div>
    </section>
  );
}

export interface SettingRowProps {
  label: string;
  description?: ReactNode;
  error?: string | null;
  icon?: LucideIcon;
  /** One control. It finds its label by itself. */
  children: ReactNode;
  /** Puts the control below the text, for wide controls. */
  stacked?: boolean;
  className?: string;
}

/** One setting: what it does on the left, the control on the right. Put rows into `<Panel padded={false}>`. */
export function SettingRow({
  label,
  description,
  error,
  icon: Icon,
  children,
  stacked,
  className,
}: SettingRowProps) {
  const ids = useFieldIds(Boolean(description), Boolean(error));
  return (
    <div
      className={cn(
        "flex gap-x-6 gap-y-3 border-line border-t px-5 py-3.5 first:border-t-0",
        stacked ? "flex-col" : "items-center justify-between",
        className,
      )}
    >
      <div className="flex min-w-0 flex-1 gap-3">
        {Icon && <Icon className="mt-0.5 size-4 shrink-0 text-ink-2" aria-hidden />}
        <div className="min-w-0">
          <label id={ids.labelId} htmlFor={ids.id} className="font-medium">
            {label}
          </label>
          {description && (
            <div id={ids.helpId} className="max-w-prose text-pretty text-ink-2 text-xs">
              {description}
            </div>
          )}
          {error && (
            <p id={ids.errorId} role="alert" className="text-danger text-xs">
              {error}
            </p>
          )}
        </div>
      </div>
      <div className={cn("flex min-w-0 items-center", stacked
            ? "w-full"
            : "max-w-1/2 shrink-0 justify-end has-[[role=combobox],[role=slider],input,textarea]:w-64 has-[[role=radiogroup]]:max-w-2/3",
        )}>
        <FieldProvider ids={ids}>{children}</FieldProvider>
      </div>
    </div>
  );
}

export interface StatTileProps {
  label: string;
  /** Already formatted. */
  value: ReactNode;
  /** What the number means or compares to. */
  hint?: ReactNode;
  icon?: LucideIcon;
  className?: string;
}

/** One number with its name. */
export function StatTile({ label, value, hint, icon: Icon, className }: StatTileProps) {
  return (
    <div className={cn("min-w-0 rounded-lg border border-line bg-surface p-4 shadow-panel", className)}>
      <div className="flex items-center gap-2 text-ink-2 text-xs">
        {Icon && <Icon className="size-3.5 shrink-0 text-accent" aria-hidden />}
        <span className="truncate">{label}</span>
      </div>
      <div className="mt-1.5 truncate font-semibold text-xl tabular-nums tracking-tight">{value}</div>
      {hint && <div className="mt-0.5 truncate text-ink-3 text-xs">{hint}</div>}
    </div>
  );
}
