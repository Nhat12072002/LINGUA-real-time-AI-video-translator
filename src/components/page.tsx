import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export interface PageHeaderProps {
  title: string;
  /** One sentence about what the page is for. */
  description?: ReactNode;
  /** Buttons at the right, the main action last. */
  actions?: ReactNode;
  className?: string;
}

export function PageHeader({ title, description, actions, className }: PageHeaderProps) {
  return (
    <header className={cn("flex min-h-12 shrink-0 items-start justify-between gap-6", className)}>
      <div className="min-w-0">
        <h1 className="truncate font-semibold text-2xl tracking-tight">{title}</h1>
        {description && <p className="mt-0.5 text-pretty text-ink-2 text-md">{description}</p>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}

export interface PageProps extends PageHeaderProps {
  children?: ReactNode;
  /**
   * `scroll` (default): the page scrolls as a whole and its content has a comfortable maximum width.
   * `fill`: the content gets exactly the height of the window and scrolls its own parts. For long lists.
   */
  layout?: "scroll" | "fill";
}

/** The frame of every page: margins, header, scrolling. */
export function Page({ layout = "scroll", children, className, ...header }: PageProps) {
  if (layout === "fill") {
    return (
      <div className="flex h-full min-h-0 flex-col gap-5 px-8 pt-6 pb-6">
        <PageHeader {...header} />
        <div className={cn("min-h-0 flex-1", className)}>{children}</div>
      </div>
    );
  }
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex max-w-300 flex-col gap-6 px-8 pt-6 pb-10">
        <PageHeader {...header} />
        <div className={cn("flex min-w-0 flex-col gap-5", className)}>{children}</div>
      </div>
    </div>
  );
}
