import { cva, type VariantProps } from "class-variance-authority";
import type { LucideIcon } from "lucide-react";
import type { ComponentProps, KeyboardEvent, MouseEvent } from "react";
import { cn } from "@/lib/cn";
import { Spinner } from "./spinner";
import { Tooltip, type TooltipProps } from "./tooltip";

const button = cva(
  "relative inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap font-medium transition-[background-color,border-color,color,box-shadow,transform,filter] duration-150 ease-out active:scale-[0.98] disabled:pointer-events-none disabled:opacity-45 aria-disabled:cursor-not-allowed aria-disabled:active:scale-100",
  {
    variants: {
      variant: {
        /** The one main action of a view. */
        primary: "bg-accent-gradient text-white shadow-accent hover:brightness-110",
        secondary: "border border-line-strong bg-raised text-ink shadow-raised hover:bg-hover",
        ghost: "text-ink-2 hover:bg-hover hover:text-ink data-[state=open]:bg-hover data-[state=open]:text-ink",
        /** Deletes or stops something. */
        danger: "bg-danger-solid text-white shadow-raised hover:bg-danger-solid-hover",
      },
      size: {
        sm: "h-7 gap-1.5 rounded-md px-2.5 text-xs [&_svg]:size-3.5",
        md: "h-8.5 gap-2 rounded-md px-3.5 text-sm [&_svg]:size-4",
        lg: "h-11 gap-2.5 rounded-lg px-5 font-semibold text-md [&_svg]:size-4.5",
      },
    },
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

type Look = VariantProps<typeof button>;

export interface ButtonProps extends ComponentProps<"button">, Look {
  icon?: LucideIcon;
  /** Shows a spinner in place of the icon and ignores clicks. The button keeps the keyboard focus. */
  busy?: boolean;
}

/** A disabled button loses the focus and shows no tooltip. This one only ignores the click. */
const ignoreClick = (event: MouseEvent) => {
  event.preventDefault();
  event.stopPropagation();
};

/** A key that is held down presses a button once, because the button may have become its opposite meanwhile. */
const pressOnce = (event: KeyboardEvent) => {
  if (event.key === "Enter" && event.repeat) event.preventDefault();
};

/**
 * For a button that turns into its opposite, such as "Play" into "Stop". The second click of a double click means the
 * same as the first one, so it does nothing.
 */
export const onFirstClick = (action: () => void) => (event: MouseEvent) => {
  // A key counts as zero clicks.
  if (event.detail < 2) action();
};

export function Button({
  variant,
  size,
  icon: Icon,
  busy = false,
  className,
  children,
  onClick,
  type = "button",
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={cn(button({ variant, size }), className)}
      onClick={busy ? ignoreClick : onClick}
      onKeyDown={pressOnce}
      aria-busy={busy || undefined}
      aria-disabled={busy || undefined}
      {...props}
    >
      {busy ? <Spinner /> : Icon && <Icon aria-hidden />}
      {children}
    </button>
  );
}

export interface IconButtonProps
  extends Omit<ComponentProps<"button">, "children" | "aria-label">,
    Pick<TooltipProps, "side" | "shortcut"> {
  icon: LucideIcon;
  /** Name for screen readers and text of the tooltip. */
  label: string;
  variant?: Look["variant"];
  size?: "sm" | "md";
  busy?: boolean;
  /** For a button that stays pressed, such as a favourite star. */
  pressed?: boolean;
}

/** A button without text. While `disabled` it still shows its tooltip, so `label` can say why. */
export function IconButton({
  icon: Icon,
  label,
  variant = "ghost",
  size = "md",
  busy = false,
  pressed,
  disabled = false,
  side,
  shortcut,
  className,
  onClick,
  type = "button",
  ...props
}: IconButtonProps) {
  const off = busy || disabled;
  return (
    <Tooltip label={label} side={side} shortcut={shortcut}>
      <button
        type={type}
        aria-label={label}
        aria-pressed={pressed}
        aria-busy={busy || undefined}
        aria-disabled={off || undefined}
        onClick={off ? ignoreClick : onClick}
        onKeyDown={pressOnce}
        className={cn(
          button({ variant, size }),
          size === "sm" ? "w-7 px-0" : "w-8.5 px-0",
          disabled && "opacity-45 hover:bg-transparent hover:text-ink-2",
          className,
        )}
        {...props}
      >
        {busy ? <Spinner /> : <Icon aria-hidden />}
      </button>
    </Tooltip>
  );
}
