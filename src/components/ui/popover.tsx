import { Popover as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { FieldBoundary } from "./field";

export interface PopoverProps {
  /** One button. It opens and closes the popover. */
  trigger: ReactNode;
  children: ReactNode;
  /** Name for screen readers. */
  label: string;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
}

/** A small panel next to a button, for a few controls or details. */
export function Popover({
  trigger,
  children,
  label,
  side = "bottom",
  align = "start",
  open,
  onOpenChange,
  className,
}: PopoverProps) {
  return (
    // Modal, because the wheel does not scroll a popover inside a dialog otherwise.
    <Radix.Root open={open} onOpenChange={onOpenChange} modal>
      <Radix.Trigger asChild>{trigger}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          aria-label={label}
          // The panel itself gets the focus, because a focused first button would show its tooltip.
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
          }}
          side={side}
          align={align}
          sideOffset={6}
          collisionPadding={8}
          className={cn(
            "fade-in-0 zoom-in-98 z-50 max-h-(--radix-popover-content-available-height) w-72 animate-in overflow-y-auto rounded-lg bg-popup p-4 shadow-popup duration-120 focus-visible:outline-none",
            className,
          )}
        >
          <FieldBoundary>{children}</FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
