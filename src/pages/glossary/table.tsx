import { defaultRangeExtractor, type Range, useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowRight, ArrowUp, Lock, Pencil, Trash2 } from "lucide-react";
import { type KeyboardEvent, memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { kindLabel } from "@/components/glossary/glossary-dialog";
import { Flag } from "@/components/flag";
import { capitalize } from "@/components/providers/services";
import { Badge } from "@/components/ui/badge";
import { IconButton } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/progress";
import { Switch } from "@/components/ui/switch";
import { interfaceLanguage, type Message, msg, t, tr } from "@/i18n";
import { languagePair } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { formatRelativeDate } from "@/lib/format";
import { useLanguage } from "@/stores/hooks";
import type { GlossaryEntry } from "@/types";
import type { SortKey, Sorting } from "./order";

const ROW_HEIGHT = 54;
const HEAD_HEIGHT = 38;
/** The date is the first thing to go in a narrow window. */
const COLUMNS =
  "grid grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)_104px_220px_36px_60px] items-center gap-4 px-5 min-[1120px]:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)_104px_220px_96px_36px_60px]";
const ONLY_WIDE = "hidden min-[1120px]:block";

const HEADS: { key: SortKey; label: Message; className?: string }[] = [
  { key: "term", label: msg("Original") },
  { key: "translation", label: msg("Translation##the translated text") },
  { key: "kind", label: msg("Kind") },
  { key: "languages", label: msg("Languages") },
  { key: "added", label: msg("Added"), className: ONLY_WIDE },
];

export interface RowActions {
  onEdit: (entry: GlossaryEntry) => void;
  onDelete: (entry: GlossaryEntry) => void;
  onEnable: (entry: GlossaryEntry, enabled: boolean) => void;
}

export interface GlossaryTableProps {
  /** Already filtered and sorted. */
  entries: readonly GlossaryEntry[];
  sorting: Sorting;
  onSort: (sorting: Sorting) => void;
  /** An entry that has just been saved. It is brought on screen. */
  marked: string | null;
  /** Give it the same object every time, so that only changed rows render. */
  actions: RowActions;
}

/**
 * Only the rows on screen exist. The table is one stop for the Tab key: the arrows move between the rows,
 * Enter edits, the space bar switches an entry on or off, and Delete deletes it.
 */
export function GlossaryTable({ entries, sorting, onSort, marked, actions }: GlossaryTableProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(0);
  const current = Math.min(active, entries.length - 1);
  const rows = useVirtualizer({
    count: entries.length,
    getScrollElement: () => scroller.current,
    getItemKey: useCallback((index: number) => entries[index]?.id ?? index, [entries]),
    estimateSize: () => ROW_HEIGHT,
    overscan: 4,
    // The head lies over the rows and takes this much of the visible height.
    scrollPaddingEnd: HEAD_HEIGHT,
    // A row that is scrolled away must not take the focus with it.
    rangeExtractor: useCallback(
      (range: Range) => [...new Set([...defaultRangeExtractor(range), current])].sort((a, b) => a - b),
      [current],
    ),
  });

  /** The row may only exist after the next render. */
  const wanted = useRef<number | null>(null);
  const focusWanted = () => {
    if (wanted.current === null) return;
    const row = scroller.current?.querySelector<HTMLElement>(`[data-index="${wanted.current}"]`);
    if (!row) return;
    wanted.current = null;
    row.focus({ preventScroll: true });
  };
  useLayoutEffect(focusWanted);
  const goTo = (index: number) => {
    wanted.current = index;
    setActive(index);
    rows.scrollToIndex(index);
  };

  useEffect(() => {
    const index = entries.findIndex(({ id }) => id === marked);
    if (index < 0) return;
    // Who works in the table goes on at this row. A button outside keeps the focus.
    if (scroller.current?.contains(document.activeElement)) {
      goTo(index);
      // It can take the place of the row that was active, and then nothing renders again.
      focusWanted();
    } else {
      setActive(index);
      rows.scrollToIndex(index);
    }
  }, [marked]);

  const remove = (entry: GlossaryEntry) => {
    const index = entries.indexOf(entry);
    // The next row moves up to this place. After the last one the focus goes to the row above.
    if (entries.length > 1) goTo(Math.min(index, entries.length - 2));
    actions.onDelete(entry);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const row = event.target instanceof HTMLElement ? event.target.closest<HTMLElement>("[data-index]") : null;
    const index = Number(row?.dataset["index"]);
    const entry = entries[index];
    if (!entry || event.ctrlKey || event.altKey || event.metaKey) return;
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 0) / ROW_HEIGHT) - 1);
    const steps: Record<string, number> = {
      ArrowDown: index + 1,
      ArrowUp: index - 1,
      PageDown: index + page,
      PageUp: index - page,
      Home: 0,
      End: entries.length - 1,
    };
    const acts: Record<string, () => void> = {
      Enter: () => actions.onEdit(entry),
      Delete: () => remove(entry),
      " ": () => actions.onEnable(entry, !entry.enabled),
    };
    const [next, act] = [steps[event.key], acts[event.key]];
    if (next !== undefined) goTo(Math.max(0, Math.min(next, entries.length - 1)));
    // The buttons of a row have their own use for these keys.
    else if (!act || event.target !== row) return;
    // A key that is held down acts once. Otherwise one row after the other would disappear.
    else if (!event.repeat) act();
    event.preventDefault();
  };

  const latestRemove = useRef(remove);
  useLayoutEffect(() => {
    latestRemove.current = remove;
  });
  const onDelete = useCallback((entry: GlossaryEntry) => latestRemove.current(entry), []);

  return (
    <div
      role="grid"
      aria-label={t("Glossary")}
      aria-rowcount={entries.length + 1}
      ref={scroller}
      onKeyDown={onKeyDown}
      className="min-h-0 overflow-y-auto rounded-lg border border-line bg-surface shadow-panel"
    >
      {/* Inside the scrolled area, so that the scrollbar takes the same space from the head and from the rows. */}
      <div role="rowgroup" className="sticky top-0 z-10 bg-surface">
        <div role="row" aria-rowindex={1} className={cn(COLUMNS, "border-line border-b")} style={{ height: HEAD_HEIGHT }}>
          {HEADS.map(({ key, label, className }) => (
            <Head
              key={key}
              sortKey={key}
              label={tr(label)}
              sorting={sorting}
              onSort={onSort}
              className={className}
            />
          ))}
          {/* The actions beside it have no visible name, so a longer word may reach into their column. */}
          <span role="columnheader" className="whitespace-nowrap text-ink-2 text-xs">
            {t("In use")}
          </span>
          <span role="columnheader">
            <span className="sr-only">{t("Actions")}</span>
          </span>
        </div>
      </div>
      <div role="rowgroup" className="relative" style={{ height: rows.getTotalSize() }}>
        {rows.getVirtualItems().map(({ key, index, start }) => {
          const entry = entries[index];
          return (
            entry && (
              <Row
                key={key}
                entry={entry}
                index={index}
                start={start}
                tabbable={index === current}
                marked={entry.id === marked}
                onFocus={setActive}
                onEdit={actions.onEdit}
                onEnable={actions.onEnable}
                onDelete={onDelete}
              />
            )
          );
        })}
      </div>
    </div>
  );
}

interface HeadProps {
  sortKey: SortKey;
  label: string;
  sorting: Sorting;
  onSort: (sorting: Sorting) => void;
  className?: string;
}

function Head({ sortKey, label, sorting, onSort, className }: HeadProps) {
  const sorted = sorting.key === sortKey;
  const Arrow = sorting.descending ? ArrowDown : ArrowUp;
  // A new date is more interesting than an old one.
  const descending = sorted ? !sorting.descending : sortKey === "added";
  return (
    <div role="columnheader" aria-sort={sorted ? (sorting.descending ? "descending" : "ascending") : "none"} className={className}>
      <button
        type="button"
        onClick={() => onSort({ key: sortKey, descending })}
        className={cn(
          "group -mx-1.5 inline-flex h-7 items-center gap-1 rounded-md px-1.5 text-xs transition-colors duration-150 hover:text-ink",
          sorted ? "font-medium text-ink" : "text-ink-2",
        )}
      >
        {label}
        <Arrow className={cn("size-3.5", !sorted && "opacity-0 group-hover:opacity-50")} aria-hidden />
      </button>
    </div>
  );
}

const HOUR = 60 * 60 * 1000;
const startOfDay = (time: number) => new Date(time).setHours(0, 0, 0, 0);

/** Like `formatRelativeDate`, but the time of the day says nothing about a word. */
function formatRelativeDay(at: number): string {
  const now = Date.now();
  // Rounded, because a day with a clock change has 23 or 25 hours.
  const days = Math.round((startOfDay(now) - startOfDay(at)) / (24 * HOUR));
  // "12 min ago" and "Dec 3" have no time of the day.
  if ((now >= at && now - at < HOUR) || days < 0 || days >= 7) return formatRelativeDate(at, now);
  if (days === 0) return t("Today");
  if (days === 1) return t("Yesterday");
  return capitalize(new Date(at).toLocaleDateString(interfaceLanguage(), { weekday: "long" }));
}

interface RowProps extends RowActions {
  entry: GlossaryEntry;
  index: number;
  start: number;
  /** The only row that the Tab key reaches. */
  tabbable: boolean;
  marked: boolean;
  onFocus: (index: number) => void;
}

const Row = memo(function Row({ entry, index, start, tabbable, marked, onFocus, onEdit, onEnable, onDelete }: RowProps) {
  const { sourceTerm, targetTerm, sourceLanguage, targetLanguage, kind, note, caseSensitive, enabled, createdAt } = entry;
  const tabIndex = tabbable ? 0 : -1;
  const text = enabled ? "text-ink" : "text-ink-3";
  // Buttons with tooltips are the most expensive part of a row, so only the row that is used has them.
  const [hovered, setHovered] = useState(false);
  return (
    <div
      role="row"
      aria-rowindex={index + 2}
      data-index={index}
      tabIndex={tabIndex}
      onFocus={() => onFocus(index)}
      onClick={() => onEdit(entry)}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      className={cn(
        COLUMNS,
        "group absolute inset-x-0 top-0 border-line border-b last:border-b-0 transition-colors duration-150 hover:bg-hover/50 focus-visible:outline-offset-[-2px]",
        marked && "bg-accent/12 hover:bg-accent/12",
      )}
      style={{ height: ROW_HEIGHT, transform: `translateY(${start}px)` }}
    >
      <div role="gridcell" className="min-w-0">
        <p className="flex min-w-0 items-center gap-2">
          <span lang={sourceLanguage ?? undefined} dir="auto" title={sourceTerm} className={cn("truncate font-medium", text)}>
            {sourceTerm}
          </span>
          {caseSensitive && (
            <span title={t("Only with these capital letters")}>
              <Badge>Aa</Badge>
              <span className="sr-only">{t("Matches case")}</span>
            </span>
          )}
        </p>
        {note && (
          <p dir="auto" title={note} className="truncate text-ink-3 text-xs">
            {note}
          </p>
        )}
      </div>
      <div role="gridcell" className="min-w-0">
        {kind === "keep_original" ? (
          <span className="flex items-center gap-1.5 text-ink-2">
            <Lock className="size-3.5 shrink-0 text-ink-3" aria-hidden />
            {t("Stays as it is")}
          </span>
        ) : (
          <span lang={targetLanguage ?? undefined} dir="auto" title={targetTerm} className={cn("block truncate", text)}>
            {targetTerm}
          </span>
        )}
      </div>
      <div role="gridcell" className="line-clamp-2 text-pretty text-ink-2 text-xs">
        {kindLabel(kind)}
      </div>
      <div role="gridcell" className="flex min-w-0 items-center gap-1.5 text-ink-2 text-xs">
        {sourceLanguage || targetLanguage ? (
          <LanguagesOfEntry source={sourceLanguage} target={targetLanguage} />
        ) : (
          t("All languages")
        )}
      </div>
      <div role="gridcell" className={cn("truncate text-ink-3 text-xs tabular-nums", ONLY_WIDE)} title={formatRelativeDate(createdAt)}>
        {formatRelativeDay(createdAt)}
      </div>
      {/* The controls do their own work. A click on them must not open the entry. */}
      <div role="gridcell" className="flex" onClick={(event) => event.stopPropagation()}>
        <Switch
          label={t("Use {name}", { name: sourceTerm })}
          checked={enabled}
          tabIndex={tabIndex}
          onChange={(next) => onEnable(entry, next)}
        />
      </div>
      <div
        role="gridcell"
        onClick={(event) => event.stopPropagation()}
        className="flex justify-end opacity-0 transition-opacity duration-150 group-focus-within:opacity-100 group-hover:opacity-100 group-focus-visible:opacity-100"
      >
        {(hovered || tabbable) && (
          <>
            <IconButton
              icon={Pencil}
              label={t("Edit {name}", { name: sourceTerm })}
              size="sm"
              tabIndex={tabIndex}
              onClick={() => onEdit(entry)}
            />
            <IconButton
              icon={Trash2}
              label={t("Delete {name}", { name: sourceTerm })}
              size="sm"
              tabIndex={tabIndex}
              onClick={() => onDelete(entry)}
            />
          </>
        )}
      </div>
    </div>
  );
});

/** One of the two can be `null`, which stands for any language. */
function LanguagesOfEntry({ source, target }: { source: string | null; target: string | null }) {
  const from = useLanguage(source)?.name ?? source;
  const to = useLanguage(target)?.name ?? target;
  return (
    <>
      {/* One sentence for screen readers: they would run the pieces below together. */}
      <span className="sr-only">
        {to === null ? t("{source} to any language", { source: from ?? "" }) : languagePair(from, to)}
      </span>
      <span aria-hidden className="flex min-w-0 items-center gap-1.5">
        <LanguageName code={source} />
        <ArrowRight className="size-3 shrink-0 text-ink-3" />
        <LanguageName code={target} />
      </span>
    </>
  );
}

function LanguageName({ code }: { code: string | null }) {
  const language = useLanguage(code);
  if (code === null) return <span className="shrink-0">{t("Any")}</span>;
  const name = language?.name ?? code;
  return (
    <span className="flex min-w-0 items-center gap-1.5" title={name}>
      <Flag country={language?.flag} className="h-3 w-4.5" />
      <span className="truncate">{name}</span>
    </span>
  );
}

/** Stands in for the table. It appears only when the list takes longer than a moment. */
export function GlossaryTableSkeleton() {
  return (
    <div role="status" className="fade-in fill-mode-backwards animate-in overflow-hidden rounded-lg border border-line bg-surface delay-300">
      <span className="sr-only">{t("Loading the glossary")}</span>
      {Array.from({ length: 8 }, (_, index) => (
        <div key={index} className="flex h-13.5 items-center gap-8 border-line border-b px-5 last:border-b-0">
          <Skeleton className="h-3.5 w-1/4" />
          <Skeleton className="h-3.5 w-1/4" />
          <Skeleton className="h-3 w-20" />
          <Skeleton className="h-3 w-32" />
        </div>
      ))}
    </div>
  );
}
