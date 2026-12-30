import { useVirtualizer } from "@tanstack/react-virtual";
import { type KeyboardEvent, memo, type Ref, useEffect, useId, useImperativeHandle, useMemo, useRef, useState } from "react";
import { PairLabel } from "@/components/pair-label";
import { StatusDot } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/progress";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatDuration, titleOf } from "@/lib/format";
import type { Session } from "@/types";
import { lineCount, periodOf, startOf } from "./describe";
import { useRunningSession } from "./useSessions";

const HEADING = 32;
const ROW = 72;
/** So many rows before the end the next page is asked for. */
const AHEAD = 20;

type Item = { type: "heading"; period: string } | { type: "session"; session: Session; position: number } | { type: "more" };

export interface SessionListHandle {
  focus: () => void;
}

export interface SessionListProps {
  sessions: readonly Session[];
  /** With the sessions that are not loaded yet. */
  total: number;
  selected: string | null;
  onOpen: (id: string) => void;
  /** The arrow keys open the session they reach, a key that is held down the last one. Otherwise Enter does. */
  opensOnMove?: boolean;
  /** The end of the loaded sessions is near. */
  onEnd: () => void;
  onKeyDown?: (event: KeyboardEvent) => void;
  ref?: Ref<SessionListHandle>;
}

/** Sessions under headings such as "Yesterday". Only the visible rows exist, so thousands are no problem. */
export function SessionList({ sessions, total, selected, onOpen, opensOnMove, onEnd, onKeyDown, ref }: SessionListProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const listId = useId();
  const [moved, setMoved] = useState<string | null>(null);
  const hasMore = sessions.length < total;

  const { items, places, now } = useMemo(() => {
    const time = Date.now();
    const list: Item[] = [];
    const byId = new Map<string, number>();
    let last = "";
    for (const [position, session] of sessions.entries()) {
      const period = periodOf(session.startedAt, time);
      if (period !== last) list.push({ type: "heading", period });
      last = period;
      byId.set(session.id, list.length);
      list.push({ type: "session", session, position });
    }
    if (hasMore) list.push({ type: "more" });
    return { items: list, places: byId, now: time };
  }, [sessions, hasMore]);

  const known = (id: string | null) => (id !== null && places.has(id) ? id : null);
  const active = known(moved) ?? known(selected) ?? sessions[0]?.id ?? null;
  // The place of the keys counts until another session is opened.
  useEffect(() => setMoved(null), [selected]);

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scroller.current,
    estimateSize: (index) => (items[index]?.type === "heading" ? HEADING : ROW),
    overscan: 6,
    paddingEnd: 8,
    scrollPaddingStart: HEADING,
    scrollPaddingEnd: 8,
  });
  // The sizes belong to the items, and the headings move when a session is deleted or added.
  useEffect(() => virtualizer.measure(), [virtualizer, items]);

  const rows = virtualizer.getVirtualItems();
  const lastRow = rows.at(-1)?.index ?? 0;
  useEffect(() => {
    if (hasMore && lastRow >= items.length - AHEAD) onEnd();
  }, [hasMore, lastRow, items.length, onEnd]);

  const place = active === null ? undefined : places.get(active);
  useEffect(() => {
    if (place !== undefined) virtualizer.scrollToIndex(place);
    // Not when the list changes for another reason, because the user may be reading somewhere else.
  }, [virtualizer, active]);

  useImperativeHandle(ref, () => ({ focus: () => scroller.current?.focus({ preventScroll: true }) }), []);

  const handleKey = (event: KeyboardEvent) => {
    onKeyDown?.(event);
    if (event.defaultPrevented || event.ctrlKey || event.altKey || event.shiftKey) return;
    if ((event.key === "Enter" || event.key === " ") && active !== null) {
      event.preventDefault();
      onOpen(active);
      return;
    }
    const position = sessions.findIndex(({ id }) => id === active);
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 0) / ROW) - 1);
    const target = {
      ArrowDown: position + 1,
      ArrowUp: position - 1,
      PageDown: position + page,
      PageUp: position - page,
      Home: 0,
      End: sessions.length - 1,
    }[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const next = sessions[Math.min(Math.max(target, 0), sessions.length - 1)];
    if (!next || next.id === active) return;
    if (opensOnMove && !event.repeat) onOpen(next.id);
    else setMoved(next.id);
  };
  const openReached = () => {
    if (opensOnMove && moved !== null && known(moved)) onOpen(moved);
  };

  return (
    <div
      ref={scroller}
      role="listbox"
      aria-label={t("Sessions")}
      tabIndex={0}
      aria-activedescendant={active === null ? undefined : `${listId}-${active}`}
      onKeyDown={handleKey}
      onKeyUp={openReached}
      onBlur={openReached}
      className="group/list h-full overflow-y-auto focus-visible:outline-none"
    >
      <div role="presentation" className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
        {rows.map(({ index, start, size }) => {
          const item = items[index];
          if (!item) return null;
          const style = { height: size, transform: `translateY(${start}px)` };
          if (item.type === "heading") {
            return (
              <div
                key={item.period}
                role="presentation"
                style={style}
                className="absolute inset-x-0 top-0 flex items-end px-4.5 pb-1.5 font-medium text-2xs text-ink-3"
              >
                {item.period}
              </div>
            );
          }
          if (item.type === "more") {
            return (
              <div key="more" role="presentation" style={style} className="absolute inset-x-0 top-0 flex flex-col gap-2 px-4.5 pt-3.5">
                <Skeleton className="h-3 w-4/5" />
                <Skeleton className="h-2.5 w-1/2" />
              </div>
            );
          }
          const { session, position } = item;
          return (
            <div key={session.id} role="presentation" style={style} className="absolute inset-x-0 top-0 px-2 pb-0.5">
              <SessionRow
                id={`${listId}-${session.id}`}
                session={session}
                now={now}
                selected={session.id === selected}
                active={session.id === active}
                position={position + 1}
                total={total}
                onOpen={onOpen}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}

interface SessionRowProps {
  id: string;
  session: Session;
  now: number;
  selected: boolean;
  /** The arrow keys are here. */
  active: boolean;
  position: number;
  total: number;
  onOpen: (id: string) => void;
}

const SessionRow = memo(function SessionRow({ id, session, now, selected, active, position, total, onOpen }: SessionRowProps) {
  const running = useRunningSession() === session.id;
  const title = titleOf(session);
  return (
    <div
      id={id}
      role="option"
      aria-selected={selected}
      aria-posinset={position}
      aria-setsize={total}
      onClick={() => onOpen(session.id)}
      className={cn(
        "flex h-full flex-col justify-center rounded-md px-2.5 transition-colors duration-150 ease-out",
        selected ? "bg-accent/14" : "hover:bg-hover/60",
        active && "group-focus-visible/list:outline-2 group-focus-visible/list:-outline-offset-2 group-focus-visible/list:outline-accent",
      )}
    >
      <p dir="auto" title={title} className="truncate text-left font-medium">
        {title}
      </p>
      <PairLabel source={session.sourceLanguage} target={session.targetLanguage} className="max-w-full text-ink-2 text-xs" />
      {running ? (
        <p className="flex items-center gap-2 text-teal text-xs">
          <StatusDot tone="teal" active />
          {t("Running now")}
        </p>
      ) : (
        <p className="truncate text-ink-3 text-xs tabular-nums">
          {startOf(session.startedAt, now)} · {formatDuration(session.durationMs)} · {lineCount(session.segmentCount)}
        </p>
      )}
    </div>
  );
});

/** Takes the place of the list until the first answer. Appears only when that takes a moment. */
export function SessionListSkeleton() {
  return (
    <div
      role="status"
      aria-label={t("Loading the sessions")}
      className="fade-in-0 flex animate-in flex-col gap-6 fill-mode-both px-4 pt-4 delay-200 duration-200"
    >
      {["w-4/5", "w-3/5", "w-11/12", "w-2/3", "w-3/4"].map((width) => (
        <div key={width} className="flex flex-col gap-2">
          <Skeleton className={`h-3 ${width}`} />
          <Skeleton className="h-2.5 w-1/2" />
        </div>
      ))}
    </div>
  );
}
