import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

interface MainCardProps {
  /** For screen readers. */
  label: string;
  title: ReactNode;
  text: ReactNode;
  actions: ReactNode;
  /** The lower half, behind a line. */
  children?: ReactNode;
  /** While the title is not known yet, only its place is there. */
  hideTitle?: boolean;
}

/** The first thing on the dashboard: start a translation, or the one that runs. */
export const MainCard = ({ label, title, text, actions, children, hideTitle }: MainCardProps) => (
  <section aria-label={label} className="rounded-xl border border-line bg-surface p-6 shadow-panel">
    <div className="flex min-h-19.5 items-center justify-between gap-8">
      <div className="min-w-0">
        <h2
          className={cn("flex items-center gap-3 font-semibold text-2xl tracking-tight", hideTitle && "invisible")}
        >
          {title}
        </h2>
        <p className="mt-1 max-w-prose text-pretty text-ink-2 text-md">{text}</p>
      </div>
      <div className="flex shrink-0 items-center gap-2">{actions}</div>
    </div>
    {children && <div className="mt-5 border-line border-t pt-5">{children}</div>}
  </section>
);
