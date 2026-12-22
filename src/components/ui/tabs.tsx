import type { LucideIcon } from "lucide-react";
import { Tabs as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export interface TabItem<T extends string> {
  value: T;
  label: string;
  icon?: LucideIcon;
  /** Small number after the label. */
  count?: number;
}

export interface TabsProps<T extends string> {
  value: T;
  items: readonly TabItem<T>[];
  onChange: (value: T) => void;
  /** Name for screen readers. */
  label: string;
  /** One `TabPanel` for each item. */
  children: ReactNode;
  className?: string;
}

/** Switches between views of the same subject. */
export function Tabs<T extends string>({ value, items, onChange, label, children, className }: TabsProps<T>) {
  return (
    <Radix.Root
      value={value}
      onValueChange={(next) => {
        const item = items.find((i) => i.value === next);
        if (item) onChange(item.value);
      }}
      className={cn("flex min-h-0 flex-col", className)}
    >
      <Radix.List aria-label={label} className="flex shrink-0 gap-5 border-line border-b">
        {items.map(({ value: item, label: text, icon: Icon, count }) => (
          <Radix.Trigger
            key={item}
            value={item}
            className="-mb-px inline-flex h-9 items-center gap-2 border-transparent border-b-2 font-medium text-ink-2 transition-colors duration-150 hover:text-ink focus-visible:outline-offset-0 data-[state=active]:border-accent data-[state=active]:text-ink [&_svg]:size-4"
          >
            {Icon && <Icon aria-hidden />}
            {text}
            {count !== undefined && (
              <span className="rounded-full bg-hover px-1.5 text-2xs text-ink-2 tabular-nums">{count}</span>
            )}
          </Radix.Trigger>
        ))}
      </Radix.List>
      {children}
    </Radix.Root>
  );
}

export function TabPanel({ value, children, className }: { value: string; children: ReactNode; className?: string }) {
  return (
    <Radix.Content value={value} className={cn("min-h-0 flex-1 pt-5", className)}>
      {children}
    </Radix.Content>
  );
}
