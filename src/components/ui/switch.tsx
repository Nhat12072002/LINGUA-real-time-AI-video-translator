import { Switch as Radix } from "radix-ui";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  disabled?: boolean;
  /** `-1` inside a table that moves the focus itself. */
  tabIndex?: number;
  className?: string;
}

/** On or off, with immediate effect. */
export function Switch({ checked, onChange, label, disabled, tabIndex, className }: SwitchProps) {
  const field = useFieldProps({ label });
  return (
    <Radix.Root
      {...field}
      checked={checked}
      onCheckedChange={onChange}
      disabled={disabled}
      tabIndex={tabIndex}
      className={cn(
        "inline-flex h-5 w-9 shrink-0 items-center rounded-full bg-track transition-colors duration-150 ease-out disabled:opacity-45 data-[state=checked]:bg-accent-solid",
        className,
      )}
    >
      <Radix.Thumb className="size-4 translate-x-0.5 rounded-full bg-white shadow-raised transition-transform duration-150 ease-out data-[state=checked]:translate-x-4.5" />
    </Radix.Root>
  );
}
