import type { ReactNode } from "react";
import { useStore } from "zustand";
import { cn } from "@/lib/cn";
import { useControls } from "./controls";
import { findRanges } from "./search";

/** Text with the matches of the search marked. */
export function Highlight({ text, lineId }: { text: string; lineId: string }) {
  const { search } = useControls();
  const query = useStore(search, (state) => state.query);
  const isCurrent = useStore(search, (state) => state.current === lineId);
  const parts: ReactNode[] = [];
  let at = 0;
  for (const [start, end] of findRanges(text, query)) {
    parts.push(
      text.slice(at, start),
      <mark
        key={start}
        className={cn("rounded-[3px] text-inherit", isCurrent ? "bg-accent-solid text-white" : "bg-accent/25")}
      >
        {text.slice(start, end)}
      </mark>,
    );
    at = end;
  }
  if (at === 0) return text;
  return [...parts, text.slice(at)];
}
