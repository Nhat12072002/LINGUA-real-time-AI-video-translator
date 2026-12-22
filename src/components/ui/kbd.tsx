import { Fragment } from "react";
import { cn } from "@/lib/cn";

const SYMBOLS: Record<string, string> = {
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
};

/** A keyboard shortcut as LINGUA stores it: `<Kbd keys="Ctrl+Shift+S"/>`. */
export function Kbd({ keys, className }: { keys: string; className?: string }) {
  // The last plus of "Ctrl++" is a key and not a separator.
  const parts = keys.split(/\+(?=.)/);
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-0.5", className)}>
      {parts.map((key, index) => (
        <Fragment key={`${key}-${index}`}>
          {index > 0 && <span className="sr-only">+</span>}
          <kbd className="inline-flex h-5 min-w-5 items-center justify-center rounded-sm border border-line-strong bg-raised px-1 font-medium font-sans text-2xs text-ink-2">
            {SYMBOLS[key] ?? key}
          </kbd>
        </Fragment>
      ))}
    </span>
  );
}
