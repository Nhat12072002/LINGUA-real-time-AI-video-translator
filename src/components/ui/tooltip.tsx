import { Tooltip as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { Kbd } from "./kbd";

export const TooltipProvider = ({ children }: { children: ReactNode }) => (
  <Radix.Provider delayDuration={450} skipDelayDuration={200}>
    {children}
  </Radix.Provider>
);

export interface TooltipProps {
  /** Short text without a full stop. Without a label only the child is drawn. */
  label: ReactNode;
  /** For example "Ctrl+Shift+S". */
  shortcut?: string;
  side?: "top" | "right" | "bottom" | "left";
  /** One element that can take the keyboard focus. */
  children: ReactNode;
}

export function Tooltip({ label, shortcut, side = "top", children }: TooltipProps) {
  if (!label) return children;
  return (
    <Radix.Root>
      <Radix.Trigger asChild>{children}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          side={side}
          sideOffset={6}
          collisionPadding={8}
          className="fade-in-0 zoom-in-97 z-60 flex max-w-72 animate-in select-none items-center gap-2 rounded-md bg-popup px-2.5 py-1.5 text-ink text-xs shadow-popup duration-120"
        >
          {label}
          {shortcut && <Kbd keys={shortcut} />}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
