import { Command } from "cmdk";
import { Check, ChevronDown, Search } from "lucide-react";
import { Popover as Radix } from "radix-ui";
import { type KeyboardEvent, type ReactNode, useMemo, useState } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { fold, matches } from "@/lib/text";
import { FieldBoundary, useFieldProps } from "./field";
import { controlLook } from "./input";

export interface ComboboxOption {
  /** Unique in the list. */
  value: string;
  label: string;
  /** Calm text after the label. */
  detail?: string;
  icon?: ReactNode;
  /** Neighbours with the same group get one heading. Hidden while searching. */
  group?: string;
  /** More words that find this option. Label and detail always do. */
  keywords?: readonly string[];
  disabled?: boolean;
}

export interface ComboboxProps {
  value: string | null;
  options: readonly ComboboxOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  searchLabel?: string;
  emptyText?: string;
  label?: string;
  disabled?: boolean;
  className?: string;
  /** Drawn at the end of a row, for example a star. */
  renderEnd?: (option: ComboboxOption) => ReactNode;
  /** Keys pressed while the list is open, with the value of the highlighted row. */
  onListKeyDown?: (event: KeyboardEvent, highlighted: string) => void;
  footer?: ReactNode;
}

/** Options whose label starts with the text come first, the rest keeps its order. */
function search(options: readonly ComboboxOption[], query: string): readonly ComboboxOption[] {
  if (!fold(query)) return options;
  const found = options.filter((o) => matches(query, o.label, o.detail, o.value, ...(o.keywords ?? [])));
  const starts = (option: ComboboxOption) => fold(option.label).startsWith(fold(query));
  return [...found.filter(starts), ...found.filter((option) => !starts(option))];
}

function grouped(options: readonly ComboboxOption[]) {
  const groups: { name: string | undefined; options: ComboboxOption[] }[] = [];
  for (const option of options) {
    const last = groups.at(-1);
    if (last && last.name === option.group) last.options.push(option);
    else groups.push({ name: option.group, options: [option] });
  }
  return groups;
}

/** A searchable list. The search ignores case and accents. */
export function Combobox({
  value,
  options,
  onChange,
  placeholder = t("Choose…"),
  searchLabel = t("Search"),
  emptyText = t("Nothing found"),
  label,
  disabled,
  className,
  renderEnd,
  onListKeyDown,
  footer,
}: ComboboxProps) {
  const field = useFieldProps({ label, showsValue: true });
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [highlighted, setHighlighted] = useState("");
  const selected = options.find((option) => option.value === value);
  const searching = query.trim() !== "";
  const groups = useMemo(() => {
    const found = search(options, query);
    return searching ? [{ name: undefined, options: found }] : grouped(found);
  }, [options, query, searching]);

  const change = (next: boolean) => {
    setOpen(next);
    if (next) {
      setQuery("");
      setHighlighted(value ?? options[0]?.value ?? "");
    }
  };

  return (
    // Modal, because the wheel does not scroll a list inside a dialog otherwise.
    <Radix.Root open={open} onOpenChange={change} modal>
      <Radix.Trigger
        {...field}
        role="combobox"
        aria-expanded={open}
        disabled={disabled}
        className={cn(
          controlLook,
          "flex h-8.5 w-full min-w-0 items-center gap-2 rounded-md pr-2.5 pl-3 text-left text-sm",
          className,
        )}
      >
        {selected?.icon && <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{selected.icon}</span>}
        <span className={cn("min-w-0 flex-1 truncate", !selected && "text-ink-3")}>
          {selected?.label ?? placeholder}
        </span>
        <ChevronDown className="size-3.5 shrink-0 text-ink-3" aria-hidden />
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          aria-label={searchLabel}
          align="start"
          sideOffset={6}
          collisionPadding={8}
          className="fade-in-0 zoom-in-98 z-50 w-(--radix-popover-trigger-width) min-w-72 animate-in overflow-hidden rounded-lg bg-popup shadow-popup duration-120"
        >
          <FieldBoundary>
            <Command
              label={searchLabel}
              shouldFilter={false}
              loop
              value={highlighted}
              onValueChange={setHighlighted}
              onKeyDown={(event) => onListKeyDown?.(event, highlighted)}
            >
              <div className="flex items-center gap-2.5 border-line border-b px-3">
                <Search className="size-4 shrink-0 text-ink-3" aria-hidden />
                <Command.Input
                  value={query}
                  onValueChange={setQuery}
                  placeholder={searchLabel}
                  className="h-10 w-full bg-transparent text-sm focus-visible:outline-none"
                />
              </div>
              <Command.List
                label={t("Suggestions")}
                className="max-h-[min(320px,calc(var(--radix-popover-content-available-height)-84px))] scroll-py-1 overflow-y-auto p-1"
              >
                <Command.Empty className="px-3 py-6 text-center text-ink-2">{emptyText}</Command.Empty>
                {groups.map((group) => (
                  <Command.Group
                    key={group.name ?? ""}
                    heading={group.name}
                    className="**:[[cmdk-group-heading]]:px-2.5 **:[[cmdk-group-heading]]:pt-2.5 **:[[cmdk-group-heading]]:pb-1 **:[[cmdk-group-heading]]:text-2xs **:[[cmdk-group-heading]]:text-ink-3"
                  >
                    {group.options.map((option) => (
                      <Command.Item
                        key={option.value}
                        value={option.value}
                        disabled={option.disabled}
                        onSelect={() => {
                          onChange(option.value);
                          setOpen(false);
                        }}
                        className="group flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 py-1 text-sm data-[disabled=true]:opacity-45 data-[selected=true]:bg-hover"
                      >
                        {option.icon && <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{option.icon}</span>}
                        <span className="min-w-0 truncate">{option.label}</span>
                        {option.detail && <span className="min-w-0 truncate text-ink-3 text-xs">{option.detail}</span>}
                        <span className="ml-auto flex shrink-0 items-center gap-1">
                          {option.value === value && <Check className="size-4 text-accent" aria-label={t("Selected")} />}
                          {renderEnd?.(option)}
                        </span>
                      </Command.Item>
                    ))}
                  </Command.Group>
                ))}
              </Command.List>
              {footer && <div className="border-line border-t px-3 py-2 text-ink-3 text-xs">{footer}</div>}
            </Command>
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
