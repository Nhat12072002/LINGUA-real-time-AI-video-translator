import { useState } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { useFieldProps } from "./field";
import { controlLook } from "./input";

export interface ColorFieldProps {
  /** As `#RRGGBB`. */
  value: string;
  onChange: (value: string) => void;
  /** Colours to pick with one click. */
  presets?: readonly string[];
  label?: string;
  disabled?: boolean;
  className?: string;
}

/** Accepts "#fff", "fff" and "#FFFFFF". Returns `null` for anything else. */
export function parseHex(text: string): string | null {
  const digits = /^#?([\da-f]{3}|[\da-f]{6})$/i.exec(text.trim())?.[1];
  if (!digits) return null;
  const full = digits.length === 3 ? [...digits].map((digit) => digit + digit).join("") : digits;
  return `#${full.toUpperCase()}`;
}

/** A colour with a picker and a text field. Unfinished text is kept until it is a colour, and dropped on leaving. */
export function ColorField({ value, onChange, presets = [], label, disabled, className }: ColorFieldProps) {
  const field = useFieldProps({ label });
  const [draft, setDraft] = useState<string | null>(null);
  const invalid = draft !== null && parseHex(draft) === null;
  const same = (color: string) => color.toUpperCase() === value.toUpperCase();
  const pick = (color: string) => {
    setDraft(null);
    if (!same(color)) onChange(color.toUpperCase());
  };
  return (
    <div className={cn("flex items-center gap-2", disabled && "opacity-45", className)}>
      {presets.map((color) => (
        <button
          key={color}
          type="button"
          aria-label={t("Use {color}", { color })}
          aria-pressed={same(color)}
          disabled={disabled}
          onClick={() => pick(color)}
          className="size-5 rounded-full border border-line-strong transition-shadow duration-150 aria-pressed:ring-2 aria-pressed:ring-accent aria-pressed:ring-offset-2 aria-pressed:ring-offset-surface"
          style={{ backgroundColor: color }}
        />
      ))}
      <div className={cn(controlLook, "flex h-8.5 items-center gap-2 rounded-md pr-2 pl-1.5", invalid && "border-danger")}>
        <input
          type="color"
          aria-label={t("Open the colour picker")}
          value={value.toLowerCase()}
          disabled={disabled}
          onChange={(event) => pick(event.target.value)}
          className="size-5.5 shrink-0 appearance-none rounded-sm border border-line-strong bg-transparent [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:rounded-[4px] [&::-webkit-color-swatch]:border-0"
        />
        <input
          {...field}
          type="text"
          spellCheck={false}
          maxLength={7}
          disabled={disabled}
          value={draft ?? value.toUpperCase()}
          aria-invalid={invalid || field["aria-invalid"]}
          onChange={(event) => {
            const text = event.target.value;
            const color = parseHex(text);
            setDraft(text);
            // Three digits may be the start of six, so they count only on leaving or with Enter.
            if (color && text.replace("#", "").length === 6 && !same(color)) onChange(color);
          }}
          onBlur={() => {
            const color = draft === null ? null : parseHex(draft);
            if (color) pick(color);
            else setDraft(null);
          }}
          onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
          className="w-18 bg-transparent font-mono text-xs focus-visible:outline-none"
        />
      </div>
    </div>
  );
}
