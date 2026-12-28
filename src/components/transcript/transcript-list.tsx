import { defaultRangeExtractor, type Range, useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown } from "lucide-react";
import {
  type KeyboardEvent,
  type ReactNode,
  type Ref,
  type RefObject,
  useCallback,
  useDeferredValue,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useStore } from "zustand";
import { Button } from "@/components/ui/button";
import { useStrayPress } from "@/lib/click";
import { formatNumber } from "@/lib/format";
import type { SpeakerProfile, TranscriptSegment } from "@/types";
import { ControlsContext, type Density, type ListControls } from "./controls";
import { LineDialogs } from "./line-dialogs";
import { findLines } from "./search";

/** So close to the end counts as the end. */
const NEAR_END = 24;
/** First guess of the height of a row, until it is measured. */
const ROW_HEIGHT: Record<Density, number> = { comfortable: 94, compact: 62 };
/** The button "Jump to latest" lies this close to the lower edge. A line that the user goes to stays above it. */
const EDGE = 48;

/** For another part of the page that shows the same lines. */
export interface TranscriptHandle {
  /** Brings a line on screen and gives its row the focus. */
  goTo: (id: string) => void;
}

export interface TranscriptListProps {
  ref?: Ref<TranscriptHandle>;
  controls: ListControls;
  ids: readonly string[];
  /** The lines to search in. Empty while nothing is searched. */
  searched: readonly TranscriptSegment[];
  speakers: readonly SpeakerProfile[];
  density: Density;
  /** The dialogue grows at the end, and the list follows it. */
  live: boolean;
  empty: ReactNode;
  onActiveChange?: (id: string) => void;
  renderLine: (id: string, index: number, tabbable: boolean) => ReactNode;
}

export function TranscriptList(props: TranscriptListProps) {
  const { controls, ids, empty, speakers } = props;
  const focusLine = useRef<(id: string) => void>(() => {});
  // Behind a button like "Jump to latest" is text. The press would mark a word, and marked text stops the list.
  const onMouseDown = useStrayPress((event) => event.preventDefault());
  return (
    <ControlsContext value={controls}>
      <div className="@container relative h-full min-h-0" onMouseDown={onMouseDown}>
        {ids.length === 0 ? (
          <div className="flex h-full items-center justify-center overflow-y-auto">{empty}</div>
        ) : (
          <Rows {...props} focusLine={focusLine} />
        )}
      </div>
      <LineDialogs speakers={speakers} onClosed={(id) => focusLine.current(id)} />
    </ControlsContext>
  );
}

/** Only the rows on screen exist. Each one is measured, because their heights differ. */
function Rows({
  ref,
  controls,
  ids,
  searched,
  density,
  live,
  onActiveChange,
  renderLine,
  focusLine,
}: TranscriptListProps & { focusLine: RefObject<(id: string) => void> }) {
  const scroller = useRef<HTMLDivElement>(null);
  const indexes = useMemo(() => new Map(ids.map((id, index) => [id, index])), [ids]);
  const { state } = controls;

  const active = useStore(state, (s) => s.active);
  const editing = useStore(state, (s) => s.editing);
  const menuOpen = useStore(state, (s) => s.menuOpen);
  const selecting = useSelectionInside(scroller);
  const writing = active !== null && editing.includes(active);
  // Nothing moves on its own while the user works with a row or selects text.
  const follows = live && !menuOpen && !selecting && !writing;

  const lastId = ids.at(-1) ?? "";
  const entry = active !== null && indexes.has(active) ? active : ((live ? lastId : ids[0]) ?? "");
  // A row that is taken away would lose the focus and the text in its editor.
  const kept = [entry, ...editing].flatMap((id) => indexes.get(id) ?? []);
  const keptKey = kept.join();

  const virtualizer = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scroller.current,
    getItemKey: useCallback((index: number) => ids[index] ?? index, [ids]),
    estimateSize: () => ROW_HEIGHT[density],
    overscan: 6,
    paddingStart: 8,
    paddingEnd: 16,
    scrollPaddingEnd: EDGE,
    anchorTo: follows ? "end" : "start",
    followOnAppend: follows,
    scrollEndThreshold: NEAR_END,
    rangeExtractor: useCallback(
      (range: Range) => [...new Set([...defaultRangeExtractor(range), ...kept])].sort((a, b) => a - b),
      // The same rows as before give the same list.
      [keptKey],
    ),
  });

  const { atEnd, unseen, checkEnd } = useEnd(scroller, ids, indexes);

  const goToEnd = useCallback(() => virtualizer.scrollToEnd(), [virtualizer]);
  useLayoutEffect(() => {
    if (live) goToEnd();
  }, [live, goToEnd]);

  const staysAtEnd = useRef(true);
  useLayoutEffect(() => {
    staysAtEnd.current = follows && atEnd;
  });
  // A smaller window or a notice above takes height away at the end, which is where the newest line is.
  useEffect(() => {
    if (!live || !scroller.current) return;
    const observer = new ResizeObserver(() => {
      if (staysAtEnd.current) goToEnd();
      else checkEnd();
    });
    observer.observe(scroller.current);
    return () => observer.disconnect();
  }, [live, goToEnd, checkEnd]);

  const wanted = useRef<string | null>(null);
  const focusRow = (id: string) => {
    const rows = scroller.current?.querySelectorAll<HTMLElement>("[data-line]") ?? [];
    const row = [...rows].find((candidate) => candidate.dataset["line"] === id);
    row?.focus({ preventScroll: true });
    return row !== undefined;
  };
  const focusWanted = () => {
    if (wanted.current !== null && focusRow(wanted.current)) wanted.current = null;
  };
  // The row may only exist after the next render.
  useLayoutEffect(focusWanted);

  /** Puts a row in the middle, unless all of it can be read where it is. */
  const show = (index: number) => {
    const row = virtualizer.measurementsCache[index];
    const top = virtualizer.scrollOffset ?? 0;
    const bottom = top + (scroller.current?.clientHeight ?? 0) - EDGE;
    if (!row || row.start < top || row.end > bottom) virtualizer.scrollToIndex(index, { align: "center" });
  };

  const goTo = (id: string, bring: (index: number) => void) => {
    const index = indexes.get(id);
    if (index === undefined) return;
    wanted.current = id;
    state.setState({ active: id });
    bring(index);
    focusWanted();
  };
  useImperativeHandle(ref, () => ({ goTo: (id) => goTo(id, show) }));
  useLayoutEffect(() => {
    focusLine.current = focusRow;
  });

  useEffect(() => {
    if (active !== null) onActiveChange?.(active);
  }, [active, onActiveChange]);

  useSearchJumps({
    controls,
    searched,
    firstVisible: () => virtualizer.range?.startIndex ?? 0,
    indexes,
    show,
  });

  const onKeyDown = (event: KeyboardEvent) => {
    const index = event.target instanceof HTMLElement ? indexes.get(event.target.dataset["line"] ?? "") : undefined;
    if (index === undefined || event.ctrlKey || event.altKey) return;
    const next = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: ids.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const id = ids[next];
    // Row by row the list moves only as far as it has to.
    if (id !== undefined) goTo(id, (row) => virtualizer.scrollToIndex(row));
  };

  return (
    <>
      <div
        ref={scroller}
        role="feed"
        aria-label="Transcript"
        onScroll={checkEnd}
        onKeyDown={onKeyDown}
        onFocus={(event) => {
          const row = event.target.closest<HTMLElement>("[data-line]");
          if (row?.dataset["line"]) state.setState({ active: row.dataset["line"] });
        }}
        className="h-full overflow-y-auto overflow-x-hidden"
      >
        <div className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
          {virtualizer.getVirtualItems().map(({ key, index, start }) => {
            const id = ids[index];
            return (
              id !== undefined && (
                <div
                  key={key}
                  ref={virtualizer.measureElement}
                  data-index={index}
                  className="absolute top-0 left-0 w-full px-1"
                  style={{ transform: `translateY(${start}px)` }}
                >
                  {renderLine(id, index, id === entry)}
                </div>
              )
            );
          })}
        </div>
      </div>
      {live && !atEnd && (
        <div className="pointer-events-none absolute inset-x-0 bottom-4 flex justify-center">
          <Button
            icon={ArrowDown}
            size="sm"
            className="fade-in-0 slide-in-from-bottom-1 pointer-events-auto animate-in rounded-full bg-popup px-3.5 shadow-popup duration-150"
            onClick={() => {
              // Marked text would keep the list from following again.
              document.getSelection()?.removeAllRanges();
              // This button is about to disappear, and the focus with it.
              wanted.current = lastId;
              state.setState({ active: lastId });
              goToEnd();
              focusWanted();
            }}
          >
            Jump to latest{" "}
            {unseen > 0 && (
              <span className="text-accent tabular-nums">
                {formatNumber(unseen)} new {unseen === 1 ? "line" : "lines"}
              </span>
            )}
          </Button>
        </div>
      )}
    </>
  );
}

/** Whether the end of the list is on screen, and how many lines have arrived below it since it was. */
function useEnd(scroller: RefObject<HTMLElement | null>, ids: readonly string[], indexes: ReadonlyMap<string, number>) {
  const lastId = ids.at(-1);
  const [end, setEnd] = useState({ atEnd: true, lastSeen: lastId });

  const checkEnd = useCallback(() => {
    const element = scroller.current;
    if (!element) return;
    const atEnd = element.scrollHeight - element.scrollTop - element.clientHeight <= NEAR_END;
    setEnd((old) => {
      const lastSeen = atEnd ? lastId : old.lastSeen;
      return old.atEnd === atEnd && old.lastSeen === lastSeen ? old : { atEnd, lastSeen };
    });
  }, [scroller, lastId]);
  // New lines do not cause a scroll event when the list stands still.
  useLayoutEffect(checkEnd, [checkEnd]);

  const seen = end.lastSeen === undefined ? undefined : indexes.get(end.lastSeen);
  return { atEnd: end.atEnd, checkEnd, unseen: end.atEnd || seen === undefined ? 0 : ids.length - 1 - seen };
}

/** True while the user marks text in the list, and as long as it stays marked. */
function useSelectionInside(box: RefObject<HTMLElement | null>): boolean {
  const [inside, setInside] = useState(false);
  useEffect(() => {
    const check = () => {
      const selection = document.getSelection();
      setInside(selection !== null && !selection.isCollapsed && (box.current?.contains(selection.anchorNode) ?? false));
    };
    document.addEventListener("selectionchange", check);
    return () => document.removeEventListener("selectionchange", check);
  }, [box]);
  return inside;
}

interface SearchJumps {
  controls: ListControls;
  searched: readonly TranscriptSegment[];
  indexes: ReadonlyMap<string, number>;
  firstVisible: () => number;
  show: (index: number) => void;
}

/** Tells the search field what was found, and brings the current match on screen. */
function useSearchJumps({ controls: { search }, searched, indexes, firstVisible, show }: SearchJumps) {
  const query = useDeferredValue(useStore(search, (s) => s.query));
  const matches = useMemo(() => findLines(searched, query), [searched, query]);
  const shownQuery = useRef("");

  useEffect(() => {
    const { current, jumps } = search.getState();
    // Starts at the place where the user is reading, and stays at a line that still matches.
    const nearest = () => matches.find((id) => (indexes.get(id) ?? 0) >= firstVisible()) ?? matches[0] ?? null;
    const next = current !== null && matches.includes(current) ? current : nearest();
    const typed = shownQuery.current !== query;
    shownQuery.current = query;
    search.setState({ matches, current: next, jumps: typed && next !== null ? jumps + 1 : jumps });
  }, [search, matches, query]);

  const jumps = useStore(search, (s) => s.jumps);
  const shown = useRef(jumps);
  useEffect(() => {
    const { current } = search.getState();
    const index = current === null ? undefined : indexes.get(current);
    if (jumps !== shown.current && index !== undefined) show(index);
    shown.current = jumps;
  }, [jumps]);
}
