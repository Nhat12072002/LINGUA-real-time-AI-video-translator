import { Check, type LucideIcon } from "lucide-react";
import { DropdownMenu as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { FieldBoundary } from "./field";
import { Kbd } from "./kbd";

export interface MenuAction {
  label: string;
  icon?: LucideIcon;
  onSelect: () => void;
  /** Red text, for actions that delete something. */
  danger?: boolean;
  disabled?: boolean;
  shortcut?: string;
  /** Shows a tick. Use it for choices and switches inside a menu. */
  checked?: boolean;
}

export interface DropdownMenuProps {
  /** One button, mostly `<IconButton icon={Ellipsis} label="More"/>`. */
  trigger: ReactNode;
  items: readonly (MenuAction | "separator")[];
  align?: "start" | "center" | "end";
  side?: "top" | "right" | "bottom" | "left";
}

const row =
  "flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 py-1 text-sm outline-none data-disabled:opacity-45 data-highlighted:bg-hover [&_svg]:size-4 [&_svg]:shrink-0";

function MenuRow({ item }: { item: MenuAction }) {
  const { label, icon: Icon, onSelect, danger, disabled, shortcut, checked } = item;
  const className = cn(row, danger ? "text-danger" : "text-ink [&_svg]:text-ink-2");
  const content = (
    <>
      {Icon && <Icon aria-hidden />}
      <span className="flex-1">{label}</span>
      {shortcut && <Kbd keys={shortcut} />}
    </>
  );
  if (checked === undefined) {
    return (
      <Radix.Item className={className} disabled={disabled} onSelect={onSelect}>
        {content}
      </Radix.Item>
    );
  }
  return (
    <Radix.CheckboxItem className={className} disabled={disabled} checked={checked} onSelect={onSelect}>
      {content}
      <Check className={cn("text-accent!", !checked && "invisible")} aria-hidden />
    </Radix.CheckboxItem>
  );
}

export function DropdownMenu({ trigger, items, align = "end", side = "bottom" }: DropdownMenuProps) {
  return (
    <Radix.Root>
      <Radix.Trigger asChild>{trigger}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          align={align}
          side={side}
          sideOffset={6}
          collisionPadding={8}
          className="fade-in-0 zoom-in-98 z-50 max-h-(--radix-dropdown-menu-content-available-height) min-w-48 animate-in overflow-y-auto rounded-lg bg-popup p-1 shadow-popup duration-120"
        >
          <FieldBoundary>
            {items.map((item, index) =>
              item === "separator" ? (
                <Radix.Separator key={`separator-${index}`} className="mx-1 my-1 h-px bg-line" />
              ) : (
                <MenuRow key={item.label} item={item} />
              ),
            )}
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
