import { Check, ChevronDown } from "lucide-react";
import { Select as Radix } from "radix-ui";
import type { ReactNode } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { FieldBoundary, useFieldProps } from "./field";
import { controlLook } from "./input";

export interface SelectOption<T> {
  value: T;
  label: string;
  /** Second line in the list, not shown in the closed control. */
  description?: string;
  icon?: ReactNode;
  disabled?: boolean;
}

export interface SelectProps<T> {
  value: T;
  options: readonly SelectOption<T>[];
  onChange: (value: T) => void;
  /** Shown when no option has the value. */
  placeholder?: string;
  label?: string;
  disabled?: boolean;
  className?: string;
}

/**
 * A short list of choices. With more than about twelve use `Combobox`.
 * A value can be `null`, for example for "Follow Windows".
 */
export function Select<T extends string | number | null>({
  value,
  options,
  onChange,
  placeholder = t("Choose…"),
  label,
  disabled,
  className,
}: SelectProps<T>) {
  const field = useFieldProps({ label, showsValue: true });
  // Radix wants strings that are not empty, so it gets the position in the list.
  const index = options.findIndex((option) => option.value === value);
  const selected = options[index];
  return (
    <Radix.Root
      value={index < 0 ? "" : String(index)}
      onValueChange={(next) => {
        const option = options[Number(next)];
        if (option && next !== "") onChange(option.value);
      }}
      disabled={disabled}
    >
      <Radix.Trigger
        {...field}
        className={cn(
          controlLook,
          "flex h-8.5 w-full min-w-0 items-center gap-2 rounded-md pr-2.5 pl-3 text-left text-sm data-placeholder:text-ink-3",
          className,
        )}
      >
        {selected?.icon && <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{selected.icon}</span>}
        <span className="min-w-0 flex-1 truncate">
          <Radix.Value placeholder={placeholder}>{selected?.label}</Radix.Value>
        </span>
        <ChevronDown className="size-3.5 shrink-0 text-ink-3" aria-hidden />
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          position="popper"
          sideOffset={6}
          collisionPadding={8}
          className="fade-in-0 zoom-in-98 z-50 max-h-[min(360px,var(--radix-select-content-available-height))] min-w-(--radix-select-trigger-width) max-w-96 animate-in overflow-hidden rounded-lg bg-popup shadow-popup duration-120"
        >
          <FieldBoundary>
            <Radix.Viewport className="p-1">
              {options.map((option, position) => (
                <Radix.Item
                  key={String(option.value)}
                  value={String(position)}
                  disabled={option.disabled}
                  className="flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm outline-none data-disabled:opacity-45 data-highlighted:bg-hover"
                >
                  {option.icon && <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{option.icon}</span>}
                  <span className="min-w-0 flex-1">
                    <Radix.ItemText>{option.label}</Radix.ItemText>
                    {option.description && <span className="block text-ink-3 text-xs">{option.description}</span>}
                  </span>
                  <Radix.ItemIndicator className="shrink-0 text-accent">
                    <Check className="size-4" aria-hidden />
                  </Radix.ItemIndicator>
                </Radix.Item>
              ))}
            </Radix.Viewport>
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
