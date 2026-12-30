import { Command } from "cmdk";
import { Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { controlLook } from "@/components/ui/input";
import { Kbd } from "@/components/ui/kbd";
import { english, type Message, t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { fold, matches } from "@/lib/text";
import { ENTRIES } from "./entries";
import { jumpTo } from "./jump";
import { SECTION_WORDS } from "./sections";

const inEnglish = (text: Message) => english(text.english);

/**
 * A label that starts with the text comes first, then one that contains it, then the other words. The English texts
 * count in every language, but a label in the language of LINGUA comes before one that only matches in English.
 */
function find(query: string) {
  const rank = (label: string) => {
    const at = fold(label).indexOf(fold(query));
    return at === 0 ? 0 : at > 0 ? 1 : 2;
  };
  return ENTRIES.filter(({ section, label, words }) => {
    const texts = [label, words, SECTION_WORDS[section].title];
    return matches(query, ...texts.map((text) => tr(text)), ...texts.map(inEnglish));
  }).toSorted((a, b) => rank(tr(a.label)) - rank(tr(b.label)) || rank(inEnglish(a.label)) - rank(inEnglish(b.label)));
}

/** Finds a setting by its name or by what else people call it. */
export function SettingsSearch() {
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const showList = open && query.trim() !== "";
  const found = showList ? find(query) : [];

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.shiftKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      input.current?.focus();
      input.current?.select();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <Command
      label={t("Search settings")}
      shouldFilter={false}
      loop
      className="relative w-72"
      onBlur={(event) => !event.currentTarget.contains(event.relatedTarget) && setOpen(false)}
    >
      <Search className="pointer-events-none absolute top-2.25 left-2.5 size-4 text-ink-3" aria-hidden />
      <Command.Input
        ref={input}
        value={query}
        onValueChange={(next) => {
          setQuery(next);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={(event) => event.key === "Escape" && setQuery("")}
        placeholder={t("Search settings")}
        aria-expanded={showList}
        className={cn(controlLook, "h-8.5 w-full rounded-md pr-16 pl-8.5 text-sm placeholder:text-ellipsis")}
      />
      {!query && <Kbd keys="Ctrl+F" className="pointer-events-none absolute top-1.75 right-2" />}
      <Command.List
        label={t("Suggestions")}
        hidden={!showList}
        // The list would take the focus from the field before the click arrives.
        onMouseDown={(event) => event.preventDefault()}
        className="fade-in-0 absolute top-full right-0 z-30 mt-1.5 max-h-90 w-88 animate-in scroll-py-1 overflow-y-auto rounded-lg bg-popup p-1 shadow-popup duration-120"
      >
        <Command.Empty className="px-3 py-6 text-center text-ink-2">{t("No setting matches")}</Command.Empty>
        {found.map((entry) => {
          const { icon: Icon, title } = SECTION_WORDS[entry.section];
          const id = `${entry.section} ${entry.label.english}`;
          return (
            <Command.Item
              key={id}
              value={id}
              onSelect={() => {
                setQuery("");
                setOpen(false);
                jumpTo(entry);
              }}
              className="flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 py-1 text-sm data-[selected=true]:bg-hover"
            >
              <Icon className="size-4 shrink-0 text-ink-2" aria-hidden />
              <span className="min-w-0 flex-1 truncate">{tr(entry.label)}</span>
              <span className="shrink-0 text-ink-3 text-xs">{tr(title)}</span>
            </Command.Item>
          );
        })}
      </Command.List>
    </Command>
  );
}
