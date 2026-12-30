import { ChevronDown, ChevronUp } from "lucide-react";
import { type KeyboardEvent, useEffect, useRef } from "react";
import { useStore } from "zustand";
import { IconButton } from "@/components/ui/button";
import { SearchInput } from "@/components/ui/input";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatNumber } from "@/lib/format";
import { stepMatch, type TranscriptSearchState } from "./search";

export interface TranscriptSearchProps {
  search: TranscriptSearchState;
  className?: string;
}

/** Search field for a transcript, with the number of matching lines and a way from one to the next. */
export function TranscriptSearch({ search, className }: TranscriptSearchProps) {
  const { query, matches, current } = useStore(search);
  const box = useRef<HTMLDivElement>(null);
  const searching = query.trim() !== "";
  const position = current === null ? 0 : matches.indexOf(current) + 1;

  useEffect(() => {
    // The search of the browser engine would only find the lines that are on screen.
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (!event.ctrlKey || event.shiftKey || event.altKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      const field = box.current?.querySelector("input");
      field?.focus();
      field?.select();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
    event.preventDefault();
    stepMatch(search, event.shiftKey ? -1 : 1);
  };

  return (
    <div ref={box} role="search" className={cn("flex min-w-0 items-center gap-1", className)}>
      <SearchInput
        label={t("Search the transcript")}
        value={query}
        onChange={(text) => search.setState({ query: text })}
        onKeyDown={onKeyDown}
        className="min-w-0 flex-1"
      />
      {searching && (
        <>
          <span role="status" className="shrink-0 whitespace-nowrap px-1.5 text-ink-2 text-xs tabular-nums">
            {matches.length === 0
              ? t("No matches")
              : t("{position} of {total}", { position: formatNumber(position), total: formatNumber(matches.length) })}
          </span>
          <IconButton
            icon={ChevronUp}
            size="sm"
            label={t("Previous match")}
            shortcut="Shift+Enter"
            disabled={matches.length === 0}
            onClick={() => stepMatch(search, -1)}
          />
          <IconButton
            icon={ChevronDown}
            size="sm"
            label={t("Next match")}
            shortcut="Enter"
            disabled={matches.length === 0}
            onClick={() => stepMatch(search, 1)}
          />
        </>
      )}
    </div>
  );
}
