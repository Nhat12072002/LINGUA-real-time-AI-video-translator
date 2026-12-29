import { Plus, SearchX } from "lucide-react";
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { GlossaryDialog } from "@/components/glossary/glossary-dialog";
import { Page } from "@/components/page";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { SearchInput } from "@/components/ui/input";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { type Message, msg, plural, t, tr } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { closeNotice, showNotice } from "@/lib/notify";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import type { GlossaryEntry, GlossaryInput, GlossaryKind } from "@/types";
import { Introduction } from "./introduction";
import { findEntries, sortEntries, type Sorting } from "./order";
import { deleteEntry, enableEntry, loadGlossary, putEntry, restoreEntry, useGlossary } from "./store";
import { GlossaryTable, GlossaryTableSkeleton, type RowActions } from "./table";
import { TranslatorBar } from "./translator-bar";

const KINDS: { value: GlossaryKind | "all"; label: Message }[] = [
  { value: "all", label: msg("All") },
  { value: "term", label: msg("Terms") },
  { value: "character_name", label: msg("Names") },
  { value: "keep_original", label: msg("Keep original") },
];
const MARK_MS = 2000;

type Editing = { entry?: GlossaryEntry; draft?: Partial<GlossaryInput> };

export default function GlossaryPage() {
  const { entries, error } = useGlossary();
  const { supported } = useTranslatorCapability("glossary");
  const targetLanguage = useSettings((settings) => settings.translation.targetLanguage);
  const [editing, setEditing] = useState<Editing>({});
  const [open, setOpen] = useState(false);
  const [marked, setMarked] = useState<string | null>(null);

  const edit = useCallback((next: Editing) => {
    setEditing(next);
    setOpen(true);
  }, []);
  useEffect(() => {
    if (marked === null) return;
    const timer = window.setTimeout(() => setMarked(null), MARK_MS);
    return () => window.clearTimeout(timer);
  }, [marked]);

  const remove = useDeletion(setMarked);
  const actions = useMemo<RowActions>(
    () => ({
      onEdit: (entry) => edit({ entry }),
      onDelete: (entry) => void remove(entry),
      onEnable: (entry, enabled) => void enableEntry(entry, enabled),
    }),
    [edit, remove],
  );
  // A translation belongs to one language. In another one it would be a foreign word.
  const add = (draft?: Partial<GlossaryInput>) => edit({ draft: { targetLanguage, ...draft } });

  return (
    <Page
      title={t("Glossary")}
      description={t("Decide how names and terms are translated, so that they are the same in every line.")}
      actions={
        // An empty glossary has the same button where the user looks first.
        entries && entries.length > 0 && (
          <Button variant="primary" icon={Plus} onClick={() => add()}>
            {t("Add entry")}
          </Button>
        )
      }
      layout="fill"
      className="flex flex-col gap-4"
    >
      {error && <ErrorNotice error={error} onRetry={() => void loadGlossary()} />}
      {!entries && !error && <GlossaryTableSkeleton />}
      {entries && (entries.length > 0 || !supported) && <TranslatorBar />}
      {entries?.length === 0 && <Introduction onAdd={() => add()} />}
      {entries && entries.length > 0 && <Entries entries={entries} marked={marked} actions={actions} onAdd={add} />}
      <GlossaryDialog
        open={open}
        onOpenChange={setOpen}
        entry={editing.entry}
        draft={editing.draft}
        onSaved={(entry) => {
          putEntry(entry);
          setMarked(entry.id);
        }}
      />
    </Page>
  );
}

interface Deleted {
  entry: GlossaryEntry;
  notice: ReturnType<typeof showNotice>;
}

/** Deletes at once. The toast and Ctrl+Z bring an entry back, the last one first. */
function useDeletion(onRestored: (id: string) => void) {
  const deleted = useRef<Deleted[]>([]);

  const restore = useCallback(
    async (entry: GlossaryEntry) => {
      const wanted = deleted.current.find((other) => other.entry === entry);
      if (!wanted) return;
      deleted.current = deleted.current.filter((other) => other !== wanted);
      closeNotice(wanted.notice);
      const saved = await restoreEntry(entry);
      if (saved) onRestored(saved.id);
      else deleted.current.push(wanted);
    },
    [onRestored],
  );

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.shiftKey || event.altKey || event.key.toLowerCase() !== "z") return;
      // A field has its own "undo", and a dialog hides the table.
      if (event.target instanceof Element && event.target.closest("input, textarea, [role=dialog]")) return;
      const last = deleted.current.at(-1);
      if (!last) return;
      event.preventDefault();
      void restore(last.entry);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [restore]);

  return useCallback(
    async (entry: GlossaryEntry) => {
      if (!(await deleteEntry(entry))) return;
      const notice = showNotice(
        {
          level: "info",
          title: t("“{term}” was deleted", { term: entry.sourceTerm }),
          message: t("Ctrl+Z brings it back as well."),
          code: null,
        },
        { label: t("Undo"), onClick: () => void restore(entry) },
      );
      deleted.current.push({ entry, notice });
    },
    [restore],
  );
}

/** "12 entries", "3 of 12 entries", or "12 entries, 2 off". */
function describeCount(count: number, found: number, unused: number): string {
  if (found < count) {
    return plural(count, "{found} of {count} entry", "{found} of {count} entries", { found: formatNumber(found) });
  }
  if (unused === 0) return plural(count, "{count} entry", "{count} entries");
  const off = plural(unused, "{count} off", "{count} off");
  return plural(count, "{count} entry, {off}", "{count} entries, {off}", { off });
}

interface EntriesProps {
  entries: readonly GlossaryEntry[];
  marked: string | null;
  actions: RowActions;
  onAdd: (draft: Partial<GlossaryInput>) => void;
}

function Entries({ entries, marked, actions, onAdd }: EntriesProps) {
  const languages = useBackend((backend) => backend.languages);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<GlossaryKind | "all">("all");
  const [sorting, setSorting] = useState<Sorting>({ key: "term", descending: false });
  // Typing stays quick, also with thousands of entries.
  const wanted = useDeferredValue(query);

  const nameOf = useMemo(() => {
    const names = new Map(languages.map(({ code, name }) => [code, name]));
    return (code: string) => names.get(code) ?? code;
  }, [languages]);
  const sorted = useMemo(() => sortEntries(entries, sorting, nameOf), [entries, sorting, nameOf]);
  const found = useMemo(() => findEntries(sorted, wanted, kind === "all" ? null : kind, nameOf), [sorted, wanted, kind, nameOf]);
  const showAll = () => {
    setQuery("");
    setKind("all");
  };

  // What was just saved must not be invisible because of an old search.
  useEffect(() => {
    if (marked !== null && !found.some(({ id }) => id === marked)) showAll();
  }, [marked]);

  const unused = entries.filter(({ enabled }) => !enabled).length;
  return (
    <>
      <div role="search" aria-label={t("Glossary")} className="flex shrink-0 items-center gap-3">
        <SearchInput label={t("Search the glossary")} value={query} onChange={setQuery} className="min-w-40 flex-1" />
        <SegmentedControl
          label={t("Kind")}
          value={kind}
          options={KINDS.map(({ value, label }) => ({ value, label: tr(label) }))}
          onChange={setKind}
        />
        <p role="status" className="min-w-24 shrink-0 text-right text-ink-2 text-xs tabular-nums">
          {describeCount(entries.length, found.length, unused)}
        </p>
      </div>
      {found.length > 0 ? (
        <GlossaryTable entries={found} sorting={sorting} onSort={setSorting} marked={marked} actions={actions} />
      ) : (
        <EmptyState
          icon={SearchX}
          title={
            query.trim() ? t("Nothing found for “{query}”", { query: query.trim() }) : t("No entry of this kind")
          }
          description={t("The search looks at the words, their translation, the note and the languages.")}
          action={
            <div className="flex gap-2">
              <Button onClick={showAll}>{t("Show all entries")}</Button>
              {query.trim() && (
                <Button icon={Plus} onClick={() => onAdd({ sourceTerm: query.trim(), ...(kind !== "all" && { kind }) })}>
                  {t("Add it")}
                </Button>
              )}
            </div>
          }
          className="flex-1"
        />
      )}
    </>
  );
}
