import type { LucideIcon } from "lucide-react";
import { RadioGroup as Radix } from "radix-ui";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";

export interface Segment<T extends string> {
  value: T;
  label: string;
  icon?: LucideIcon;
  disabled?: boolean;
}

export interface SegmentedControlProps<T extends string> {
  value: T;
  options: readonly Segment<T>[];
  onChange: (value: T) => void;
  label?: string;
  size?: "sm" | "md";
  /** Shares the full width between the segments, equally unless a word needs more. */
  stretch?: boolean;
  disabled?: boolean;
  className?: string;
}

/** Two to four choices that are all visible. To switch between views use `Tabs`. */
export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
  label,
  size = "md",
  stretch,
  disabled,
  className,
}: SegmentedControlProps<T>) {
  const field = useFieldProps({ label });
  return (
    <Radix.Root
      {...field}
      value={value}
      onValueChange={(next) => {
        const option = options.find((o) => o.value === next);
        if (option) onChange(option.value);
      }}
      disabled={disabled}
      orientation="horizontal"
      className={cn(
        "inline-flex max-w-full gap-0.5 rounded-md border border-line bg-frame p-0.5",
        stretch && "flex w-full",
        className,
      )}
    >
      {options.map(({ value: option, label: text, icon: Icon, disabled: off }) => (
        <Radix.Item
          key={option}
          value={option}
          disabled={off}
          className={cn(
            "inline-flex min-w-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-[6px] px-3 font-medium text-ink-2 transition-[background-color,color,box-shadow] duration-150 ease-out hover:text-ink disabled:opacity-45 data-[state=checked]:bg-raised data-[state=checked]:text-ink data-[state=checked]:shadow-raised [&_svg]:size-3.5 [&_svg]:shrink-0",
            size === "sm" ? "h-6 text-xs" : "h-7 text-sm",
            stretch && "min-w-max flex-1 px-2",
          )}
        >
          {Icon && <Icon aria-hidden />}
          <span className="truncate">{text}</span>
        </Radix.Item>
      ))}
    </Radix.Root>
  );
}
