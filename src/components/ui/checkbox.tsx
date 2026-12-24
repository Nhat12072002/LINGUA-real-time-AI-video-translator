import { Check } from "lucide-react";
import { Checkbox as Radix } from "radix-ui";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";

export interface CheckboxProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** For a `<label>` of its own. Inside `Field` or with `label` it is not needed. */
  id?: string;
  label?: string;
  disabled?: boolean;
  className?: string;
}

/** Says what a button will do later. For something with an immediate effect use `Switch`. */
export function Checkbox({ checked, onChange, id, label, disabled, className }: CheckboxProps) {
  const field = useFieldProps({ id, label });
  return (
    <Radix.Root
      {...field}
      checked={checked}
      onCheckedChange={(next) => onChange(next === true)}
      disabled={disabled}
      className={cn(
        "inline-flex size-4 shrink-0 items-center justify-center rounded-sm border border-line-strong bg-raised text-white transition-colors duration-150 ease-out disabled:opacity-45 data-[state=checked]:border-accent-solid data-[state=checked]:bg-accent-solid",
        className,
      )}
    >
      <Radix.Indicator>
        <Check className="size-3" strokeWidth={3} aria-hidden />
      </Radix.Indicator>
    </Radix.Root>
  );
}
