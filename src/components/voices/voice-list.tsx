import { useVirtualizer } from "@tanstack/react-virtual";
import { Check, Search, WandSparkles } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { connectionName } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Kbd } from "@/components/ui/kbd";
import { Skeleton } from "@/components/ui/progress";
import { t } from "@/i18n";
import { inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { fold } from "@/lib/text";
import { useBackend } from "@/stores/backend";
import { useLanguage, useProviderName } from "@/stores/hooks";
import { navigate } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import {
  downloadModel,
  playSample,
  refOf,
  refreshVoices,
  sameVoice,
  setFavoriteVoice,
  stopSample,
  useAutomaticVoice,
  useSampleState,
  useVoices,
  voiceKey,
} from "@/stores/voices";
import type { Connection, Voice, VoiceRef } from "@/types";
import { typedVoice, useServersWithVoiceIds } from "./describe";
import { filterVoices } from "./filter";
import { VoiceRow } from "./voice-row";

type Item =
  | { type: "heading"; key: string; label: string }
  | { type: "automatic"; key: string }
  | { type: "voice"; key: string; voice: Voice }
  /** A voice of a server that does not list it, named by what the user typed. */
  | { type: "typed"; key: string; voice: Voice };

const HEADING = 30;
const ROW = 46;
const PAGE = 6;

export interface VoiceListProps {
  /** Only voices that speak this language. */
  language: string;
  value: VoiceRef | null;
  /** `null` is the choice "Automatic". */
  onChoose: (voice: VoiceRef | null) => void;
  /** Adds "Automatic" as the first choice. A text says what it means, when that is not the usual voice of the language. */
  automatic?: boolean | string;
  /** Only voices of this connection. */
  connectionId?: string;
  /** Voices that make no sense here, for example because they are chosen already. */
  exclude?: readonly VoiceRef[];
}

/** Voices in groups: favourites first, then each provider. */
function toItems(voices: readonly Voice[], connections: readonly Connection[], favorites: ReadonlySet<string>): Item[] {
  const group = (label: string, members: Voice[]): Item[] =>
    members.length === 0
      ? []
      : [
          { type: "heading", key: `heading/${label}`, label },
          ...members.map((voice): Item => ({ type: "voice", key: voiceKey(voice), voice })),
        ];
  const isFavorite = (voice: Voice) => favorites.has(voiceKey(voice));
  const others = voices.filter((voice) => !isFavorite(voice));
  return [
    ...group(t("Favourites"), voices.filter(isFavorite)),
    ...connections.flatMap((connection) =>
      group(connectionName(connection), others.filter((voice) => voice.connectionId === connection.id)),
    ),
  ];
}

/** Names that start with the text come first. */
function startsFirst(voices: Voice[], query: string): Voice[] {
  const wanted = fold(query);
  const starts = (voice: Voice) => fold(voice.name).startsWith(wanted);
  return [...voices.filter(starts), ...voices.filter((voice) => !starts(voice))];
}

/**
 * A searchable list of voices to choose one from. The search field keeps the focus, the keys move through
 * the list. Only the visible rows exist, so hundreds of cloud voices are no problem.
 */
export function VoiceList({ language, value, onChoose, automatic, connectionId, exclude }: VoiceListProps) {
  const { voices, error, loading } = useVoices();
  const connections = useBackend((backend) => backend.connections);
  const servers = useServersWithVoiceIds();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(value ? voiceKey(value) : "");
  const listId = useId();
  const scroller = useRef<HTMLDivElement>(null);
  const known = voices !== null;

  // Taken once, so that no row jumps away under the mouse when its star is clicked.
  const favorites = useMemo(
    () => new Set(voicesWithStar(voices).map(voiceKey)),
    [known],
  );

  const items = useMemo((): Item[] => {
    const suitable = filterVoices(voices ?? [], { language, connectionId: connectionId ?? null, query }, connections);
    const offered = suitable.filter((voice) => !exclude?.some((other) => sameVoice(other, voice)));
    const typed = query.trim();
    if (typed === "") {
      return [
        ...(automatic ? [{ type: "automatic", key: "" } as const] : []),
        ...toItems(offered, connections, favorites),
      ];
    }
    const fromServers = servers
      .filter(({ id }) => connectionId === undefined || id === connectionId)
      .map((server) => typedVoice({ connectionId: server.id, voiceId: typed }))
      .filter((voice) => !voices?.some((other) => sameVoice(other, voice)));
    return [
      ...startsFirst(offered, typed).map((voice): Item => ({ type: "voice", key: voiceKey(voice), voice })),
      ...fromServers.map((voice): Item => ({ type: "typed", key: `typed/${voice.connectionId}`, voice })),
    ];
  }, [voices, connections, servers, language, connectionId, exclude, automatic, favorites, query]);

  const choices = useMemo(() => items.filter((item) => item.type !== "heading"), [items]);
  const current = choices.find((item) => item.key === active) ?? choices[0];
  const position = current ? items.indexOf(current) : -1;

  const rows = useVirtualizer({
    count: items.length,
    getScrollElement: () => scroller.current,
    estimateSize: (index) => (items[index]?.type === "heading" ? HEADING : ROW),
    getItemKey: (index) => items[index]?.key ?? index,
    paddingStart: 4,
    paddingEnd: 4,
    scrollPaddingStart: 4,
    scrollPaddingEnd: 4,
    overscan: 4,
  });

  // Opens at the chosen voice. One frame later, because the popover has no height before it is placed.
  const start = useRef(position);
  start.current = position;
  useEffect(() => {
    if (!known || start.current <= 0) return;
    const frame = requestAnimationFrame(() => rows.scrollToIndex(start.current, { align: "center" }));
    return () => cancelAnimationFrame(frame);
  }, [known, rows]);

  const highlight = (item: Item | undefined) => {
    if (!item) return;
    setActive(item.key);
    // The first voice of a group brings its heading along.
    const index = items.indexOf(item);
    rows.scrollToIndex(index === 1 ? 0 : index);
  };

  const choose = (item: Item | undefined) => {
    if (item?.type === "automatic") onChoose(null);
    else if ((item?.type === "voice" || item?.type === "typed") && item.voice.installed) onChoose(refOf(item.voice));
  };

  const voice = current?.type === "voice" || current?.type === "typed" ? current.voice : undefined;
  const sample = useSampleState(voice ?? { connectionId: "", voiceId: "" });
  const listen = () => {
    if (!voice) return;
    if (!voice.installed && voice.modelId) downloadModel(voice.modelId);
    else if (sample === "idle") void playSample(voice, language);
    else void stopSample();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const index = current ? choices.indexOf(current) : -1;
    const move = (to: number) => highlight(choices[Math.min(choices.length - 1, Math.max(0, to))]);
    const actions: Record<string, () => void> = {
      ArrowDown: () => move(index === choices.length - 1 ? 0 : index + 1),
      ArrowUp: () => move(index <= 0 ? choices.length - 1 : index - 1),
      PageDown: () => move(index + PAGE),
      PageUp: () => move(index - PAGE),
      Enter: () => (event.ctrlKey ? listen() : choose(current)),
    };
    const star = event.ctrlKey && event.key.toLowerCase() === "d";
    const action = star ? () => current?.type === "voice" && void setFavoriteVoice(current.voice, !current.voice.favorite) : actions[event.key];
    if (!action || event.nativeEvent.isComposing) return;
    event.preventDefault();
    action();
  };

  const optionId = (item: Item | undefined) => (item ? `${listId}-${items.indexOf(item)}` : undefined);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2.5 border-line border-b px-3">
        <Search className="size-4 shrink-0 text-ink-3" aria-hidden />
        <input
          role="combobox"
          aria-label={t("Search voices")}
          aria-expanded
          aria-controls={listId}
          aria-activedescendant={optionId(current)}
          aria-autocomplete="list"
          autoComplete="off"
          spellCheck={false}
          placeholder={t("Search voices")}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive("");
            rows.scrollToOffset(0);
          }}
          onKeyDown={onKeyDown}
          className="h-10 w-full bg-transparent text-sm focus-visible:outline-none"
        />
      </div>

      {!known && error && <ErrorNotice error={error} compact onRetry={() => void refreshVoices()} className="m-3" />}
      {!known && !error && <LoadingRows />}
      {known && items.length === 0 && (
        <NoVoices language={language} connectionId={connectionId} query={query.trim()} loading={loading} />
      )}
      <div
        ref={scroller}
        id={listId}
        role="listbox"
        aria-label={t("Voices")}
        aria-busy={loading}
        className={cn("min-h-0 flex-1 overflow-y-auto px-1", items.length === 0 && "hidden")}
      >
        <div className="relative" style={{ height: rows.getTotalSize() }}>
          {rows.getVirtualItems().map((row) => {
            const item = items[row.index];
            if (!item) return null;
            const place = { transform: `translateY(${row.start}px)`, height: row.size };
            if (item.type === "heading") {
              return (
                <div key={row.key} role="presentation" className="absolute inset-x-0 top-0 flex items-end truncate px-2.5 pb-1 text-2xs text-ink-3" style={place}>
                  {item.label}
                </div>
              );
            }
            const selected = item.type === "automatic" ? value === null : sameVoice(item.voice, value);
            return (
              <div
                key={row.key}
                id={optionId(item)}
                role="option"
                tabIndex={-1}
                aria-selected={selected}
                aria-disabled={(item.type === "voice" && !item.voice.installed) || undefined}
                aria-setsize={choices.length}
                aria-posinset={choices.indexOf(item) + 1}
                data-active={item === current}
                onMouseMove={() => item !== current && setActive(item.key)}
                onClick={(event) => {
                  // The buttons of the row have their own meaning.
                  if (event.target instanceof Element && event.target.closest("button")) return;
                  choose(item);
                }}
                className="group absolute inset-x-0 top-0 rounded-md px-2 data-[active=true]:bg-hover"
                style={place}
              >
                {item.type === "automatic" ? (
                  <AutomaticRow language={language} selected={selected} meaning={typeof automatic === "string" ? automatic : undefined} />
                ) : (
                  <VoiceRow
                    voice={item.voice}
                    language={language}
                    mouseOnly
                    typed={item.type === "typed"}
                    end={<SelectedMark visible={selected} />}
                  />
                )}
              </div>
            );
          })}
        </div>
      </div>

      <footer className="flex min-h-9 shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-line border-t px-3 py-1.5 text-2xs text-ink-3">
        {voice ? (
          <>
            <span className="flex items-center gap-1.5">
              <Kbd keys="Ctrl+Enter" /> {voice.installed ? (sample === "idle" ? t("Listen") : t("Stop")) : t("Download")}
            </span>
            {current?.type === "voice" && (
              <span className="flex items-center gap-1.5">
                <Kbd keys="Ctrl+D" /> {t("Favourite")}
              </span>
            )}
          </>
        ) : (
          <TypedHint servers={servers} connectionId={connectionId} />
        )}
      </footer>
    </div>
  );
}

const voicesWithStar = (voices: readonly Voice[] | null) => voices?.filter((voice) => voice.favorite) ?? [];

const SelectedMark = ({ visible }: { visible: boolean }) => (
  <Check className={cn("size-4 shrink-0 text-accent", !visible && "invisible")} aria-hidden />
);

function AutomaticRow({ language, selected, meaning }: { language: string; selected: boolean; meaning?: string }) {
  const service = useSettings((settings) => settings.dubbing.service.connectionId);
  const provider = useProviderName(service);
  const voice = useAutomaticVoice(service, language);
  return (
    <div className="flex h-11.5 items-center gap-2.5">
      <span className="flex size-7 shrink-0 items-center justify-center text-ink-2">
        <WandSparkles className="size-4" aria-hidden />
      </span>
      <div className="min-w-0 flex-1">
        <p className="text-sm">{t("Automatic")}</p>
        <p className="truncate text-2xs text-ink-3">
          {meaning ??
            (voice
              ? t("LINGUA chooses, now {name}", { name: voice.name })
              : t("LINGUA chooses a voice of {provider}", { provider }))}
        </p>
      </div>
      <SelectedMark visible={selected} />
    </div>
  );
}

/** Says that an id can be typed. Nobody would try that without being told. */
function TypedHint({ servers, connectionId }: { servers: readonly Connection[]; connectionId?: string }) {
  const [server, another] = servers.filter(({ id }) => connectionId === undefined || id === connectionId);
  if (!server) return t("Choose a voice, or let LINGUA choose");
  return another
    ? t("For your servers you can also type the id of a voice")
    : t("For {server} you can also type the id of a voice", { server: server.name });
}

function LoadingRows() {
  return (
    <div role="status" className="fade-in fill-mode-backwards animate-in space-y-3 p-3 delay-300">
      <span className="sr-only">{t("Loading the voices")}</span>
      {[40, 55, 35, 50].map((width) => (
        <div key={width} className="flex items-center gap-2.5">
          <Skeleton className="size-7 rounded-full" />
          <div className="flex-1 space-y-1.5" style={{ maxWidth: `${width}%` }}>
            <Skeleton className="h-3" />
            <Skeleton className="h-2.5 w-3/4" />
          </div>
        </div>
      ))}
    </div>
  );
}

function NoVoices({ language, connectionId, query, loading }: { language: string; connectionId?: string; query: string; loading: boolean }) {
  const name = inSentence(useLanguage(language)?.name ?? language);
  const provider = useProviderName(connectionId ?? "");
  if (query) return <p className="px-6 py-8 text-center text-ink-2">{t("No voice matches “{query}”", { query })}</p>;
  if (loading) return <LoadingRows />;
  return (
    <div className="flex flex-col items-center gap-3 px-6 py-7 text-center text-ink-2">
      <p className="text-balance">
        {connectionId === undefined
          ? t("No provider has a voice for {language} yet.", { language: name })
          : t("{provider} has no voice for {language}.", { provider, language: name })}
      </p>
      <Button size="sm" onClick={() => navigate({ page: "settings", section: "speech" })}>
        {t("Open voice providers")}
      </Button>
    </div>
  );
}
