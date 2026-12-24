import type { ReactNode } from "react";
import { Scene } from "@/components/subtitles/scene";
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
  /** Shows in the picture what a subtitle will look like. */
  sample?: boolean;
}

/** The first thing on the dashboard: start a translation, or the one that runs. */
export const MainCard = ({ label, title, text, actions, children, hideTitle, sample }: MainCardProps) => (
  <section aria-label={label} className="relative overflow-hidden rounded-xl border border-line bg-surface shadow-panel">
    <div className="relative isolate flex min-h-52 items-center p-7">
      <Scene sample={sample} className="-z-10 absolute! inset-y-0 right-0 w-3/5 mask-l-from-55% mask-l-to-100%" />
      <div className="w-1/2 min-w-0">
        <h2
          className={cn("flex items-center gap-3 font-semibold text-2xl tracking-tight", hideTitle && "invisible")}
        >
          {title}
        </h2>
        <p className="mt-1.5 text-pretty text-ink-2 text-md">{text}</p>
        <div className="mt-5 flex flex-wrap items-center gap-x-4 gap-y-2">{actions}</div>
      </div>
    </div>
    {children && <div className="border-line border-t px-7 py-5">{children}</div>}
  </section>
);
