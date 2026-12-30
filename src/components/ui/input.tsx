import { Search, X } from "lucide-react";
import { type ComponentProps, type KeyboardEvent, type ReactNode, useRef } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";

export const controlLook =
  "border border-line-strong bg-raised text-ink transition-[border-color,background-color] duration-150 ease-out hover:border-track focus-visible:border-accent focus-visible:outline-1 focus-visible:outline-offset-0 disabled:opacity-45 aria-invalid:border-danger";

export interface InputProps extends Omit<ComponentProps<"input">, "value" | "onChange"> {
  value: string;
  onChange: (value: string) => void;
  /** Name for screen readers when there is no `Field` or `SettingRow` around it. */
  label?: string;
  /** Drawn inside, before and after the text: an icon, a unit, a small button. */
  start?: ReactNode;
  end?: ReactNode;
}

export function Input({ value, onChange, label, start, end, className, id, ref, ...props }: InputProps) {
  const field = useFieldProps({ id, label });
  return (
    <div className={cn("relative flex w-full items-center", className)}>
      {start && <span className="pointer-events-none absolute left-2.5 text-ink-3 [&_svg]:size-4">{start}</span>}
      <input
        ref={ref}
        type="text"
        autoComplete="off"
        spellCheck={false}
        className={cn(controlLook, "h-8.5 w-full rounded-md px-3 text-sm placeholder:text-ellipsis", start && "pl-8.5", end && "pr-9")}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        {...field}
        {...props}
      />
      {end && <span className="absolute right-1 flex items-center text-ink-3 text-xs">{end}</span>}
    </div>
  );
}

export interface TextareaProps extends Omit<ComponentProps<"textarea">, "value" | "onChange"> {
  value: string;
  onChange: (value: string) => void;
  label?: string;
}

/** Grows with its text. Limit it with `max-h-*`. */
export function Textarea({ value, onChange, label, className, id, ...props }: TextareaProps) {
  const field = useFieldProps({ id, label });
  return (
    <textarea
      className={cn(
        controlLook,
        "field-sizing-content min-h-18 w-full resize-none rounded-md px-3 py-2 text-sm",
        className,
      )}
      value={value}
      onChange={(event) => onChange(event.target.value)}
      {...field}
      {...props}
    />
  );
}

export interface SearchInputProps extends Omit<InputProps, "start" | "end" | "type" | "label" | "ref"> {
  /** What is searched, for example "Search voices". Also the placeholder. */
  label: string;
}

/** Escape clears the text. `Dialog` stays open for that. */
export function SearchInput({ label, value, onChange, onKeyDown, ...props }: SearchInputProps) {
  const input = useRef<HTMLInputElement>(null);
  const clear = () => {
    onChange("");
    input.current?.focus();
  };
  const handleKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape" && value) {
      event.preventDefault();
      clear();
    }
    onKeyDown?.(event);
  };
  return (
    <Input
      ref={input}
      role="searchbox"
      label={label}
      placeholder={label}
      value={value}
      onChange={onChange}
      onKeyDown={handleKey}
      start={<Search aria-hidden />}
      end={
        value && (
          <button
            type="button"
            aria-label={t("Clear search")}
            onClick={clear}
            className="flex size-7 items-center justify-center rounded-md text-ink-3 transition-colors duration-150 hover:text-ink"
          >
            <X className="size-3.5" aria-hidden />
          </button>
        )
      }
      {...props}
    />
  );
}
