import { useVirtualizer } from "@tanstack/react-virtual";
import { useLayoutEffect, useRef, useState } from "react";
import { Skeleton } from "@/components/ui/progress";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { sameVoice, voiceKey } from "@/stores/voices";
import type { Voice, VoiceRef } from "@/types";
import { VoiceCard, type VoiceCardProps } from "./voice-card";

const GAP = 12;
/** Two cards fit beside a sidebar in the smallest window. */
const CARD_WIDTH = 262;
const CARD_HEIGHT = 208;

/** As many columns as fit, without a render for every pixel of a resized window. */
function useColumns() {
  const ref = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(1);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => setColumns(Math.max(1, Math.floor((element.clientWidth + GAP) / (CARD_WIDTH + GAP))));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, columns };
}

export interface VoiceGridProps {
  /** Already filtered and sorted. */
  voices: readonly Voice[];
  language: string;
  /** Lets the user collect voices for a comparison. Give it the same function every time, so that only changed cards render. */
  onCompare?: VoiceCardProps["onCompare"];
  /** The state of a card in the comparison. */
  comparison?: (voice: Voice) => Pick<VoiceCardProps, "compared" | "compareProblem">;
  /** The voice that LINGUA takes by itself. */
  automatic?: VoiceRef;
  className?: string;
}

/** Cards in columns. It scrolls by itself, so it needs a height, and only the visible rows exist. */
export function VoiceGrid({ voices, language, onCompare, comparison, automatic, className }: VoiceGridProps) {
  const { ref: inner, columns } = useColumns();
  const scroller = useRef<HTMLDivElement>(null);
  const rows = useVirtualizer({
    count: Math.ceil(voices.length / columns),
    getScrollElement: () => scroller.current,
    estimateSize: () => CARD_HEIGHT,
    gap: GAP,
    overscan: 2,
  });
  return (
    <div ref={scroller} className={cn("h-full min-h-0 overflow-y-auto", className)}>
      <div ref={inner} role="list" aria-label={t("Voices")} className="relative" style={{ height: rows.getTotalSize() }}>
        {rows.getVirtualItems().map((row) => (
          <div
            key={row.key}
            ref={rows.measureElement}
            data-index={row.index}
            role="presentation"
            className="absolute inset-x-0 top-0 grid"
            style={{ gap: GAP, gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`, transform: `translateY(${row.start}px)` }}
          >
            {voices.slice(row.index * columns, (row.index + 1) * columns).map((voice, column) => (
              <div
                key={voiceKey(voice)}
                role="listitem"
                aria-setsize={voices.length}
                aria-posinset={row.index * columns + column + 1}
                className="flex min-w-0"
              >
                <VoiceCard
                  voice={voice}
                  language={language}
                  onCompare={onCompare}
                  {...comparison?.(voice)}
                  automatic={sameVoice(automatic, voice)}
                  className="w-full"
                />
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Stands in for the cards. It appears only when the list takes longer than a moment. */
export function VoiceGridSkeleton() {
  return (
    <div role="status" className="fade-in fill-mode-backwards grid animate-in grid-cols-[repeat(auto-fill,minmax(262px,1fr))] gap-3 overflow-hidden delay-300">
      <span className="sr-only">{t("Loading the voices")}</span>
      {Array.from({ length: 6 }, (_, index) => (
        <div key={index} className="flex h-52 flex-col rounded-lg border border-line bg-surface p-4">
          <div className="flex items-center gap-3">
            <Skeleton className="size-8.5 rounded-full" />
            <div className="flex-1 space-y-2">
              <Skeleton className="h-3.5 w-1/2" />
              <Skeleton className="h-3 w-1/3" />
            </div>
          </div>
          <div className="mt-5 space-y-2">
            <Skeleton className="h-3" />
            <Skeleton className="h-3 w-4/5" />
          </div>
          <Skeleton className="mt-auto h-7 w-28" />
        </div>
      ))}
    </div>
  );
}
