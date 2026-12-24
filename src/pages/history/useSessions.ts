import { useCallback, useEffect, useRef, useState } from "react";
import { ipc, toAppError } from "@/lib/ipc";
import { useAsync } from "@/lib/useAsync";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import type { AppError, Session, SessionPage } from "@/types";

const PAGE = 100;
/** A search reads every line of the history, so it waits until the user stops typing. */
const TYPING_MS = 200;

/** The session that is being recorded right now. */
export const useRunningSession = (): string | null =>
  useBackend(({ status }) => (status.state === "listening" || status.state === "stopping" ? status.sessionId : null));

interface Found extends SessionPage {
  /** The search that this is the answer to. */
  text: string;
}

export interface Sessions {
  /** What is typed in the search field. */
  query: string;
  setQuery: (query: string) => void;
  /** The newest sessions that match, and `undefined` before the first answer. An older answer stays during a search. */
  found: Found | undefined;
  /** An answer to another text than the one in the search field is on screen. */
  searching: boolean;
  error: AppError | null;
  reload: () => void;
  /** All sessions, whatever is searched. `null` until it is known. */
  total: number | null;
  /** The newest stored session, whatever is searched. `undefined` until it is known, `null` without one. */
  newest: string | null | undefined;
  /** Loads the next page, if there is one. */
  loadMore: () => void;
  /** Why the next page is missing. `loadMore` waits until `retryMore`. */
  moreError: AppError | null;
  retryMore: () => void;
  /** Take over what the backend has already done. */
  replace: (session: Session) => void;
  remove: (id: string) => void;
}

/**
 * The last session when it is only in memory, because no history is kept. The backend forgets it when the next session
 * starts or LINGUA is closed. It would be the newest one of the history, so `newest` tells whether it was stored.
 */
export function useUnsavedSession(newest: string | null | undefined): string | null {
  const saving = useSettings((settings) => settings.privacy.saveHistory);
  const last = useBackend((backend) => (backend.lineIds.length > 0 ? backend.lineSession : null));
  return saving || newest === undefined || newest === last ? null : last;
}

/** The stored sessions, newest first, page by page. */
export function useSessions(): Sessions {
  const [query, setQuery] = useState("");
  const text = useSettled(query.trim());
  // Start and stop change the newest entry: whether it exists, its title and its length.
  const running = useRunningSession();
  const { data, error, reload, setData } = useAsync<Found>(
    async () => ({ text, ...(await ipc.listSessions({ text, limit: PAGE })) }),
    [text, running],
    { keepData: true },
  );

  const [total, setTotal] = useState<number | null>(null);
  const [newest, setNewest] = useState<string | null>();
  useEffect(() => {
    if (data?.text !== "") return;
    setTotal(data.total);
    setNewest(data.sessions[0]?.id ?? null);
  }, [data]);

  const loading = useRef(false);
  const [moreError, setMoreError] = useState<AppError | null>(null);
  const loadNext = useCallback(async () => {
    if (!data || loading.current || data.sessions.length >= data.total) return;
    const offset = data.sessions.length;
    loading.current = true;
    try {
      const page = await ipc.listSessions({ text: data.text, limit: PAGE, offset });
      setData((now) => {
        // Meanwhile the list may be another one, or a session was deleted. The list then asks again.
        if (now?.text !== data.text || now.sessions.length !== offset) return now;
        const known = new Set(now.sessions.map(({ id }) => id));
        return { ...now, total: page.total, sessions: [...now.sessions, ...page.sessions.filter(({ id }) => !known.has(id))] };
      });
      setMoreError(null);
    } catch (problem) {
      setMoreError(toAppError(problem));
    } finally {
      loading.current = false;
    }
  }, [data, setData]);

  const replace = useCallback(
    (session: Session) =>
      setData((now) => now && { ...now, sessions: now.sessions.map((known) => (known.id === session.id ? session : known)) }),
    [setData],
  );
  const remove = useCallback(
    (id: string) => {
      setTotal((count) => count && count - 1);
      setData((now) => {
        const sessions = now?.sessions.filter((session) => session.id !== id);
        return now && sessions && { ...now, sessions, total: now.total - (now.sessions.length - sessions.length) };
      });
    },
    [setData],
  );

  return {
    query,
    setQuery,
    found: data,
    searching: data !== undefined && data.text !== query.trim(),
    error,
    reload,
    total,
    newest,
    loadMore: useCallback(() => {
      if (!moreError) void loadNext();
    }, [moreError, loadNext]),
    moreError,
    retryMore: () => void loadNext(),
    replace,
    remove,
  };
}

/** The value after it has stood still for a moment. An empty search counts at once. */
function useSettled(value: string): string {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    if (value === "") return setSettled("");
    const timer = window.setTimeout(() => setSettled(value), TYPING_MS);
    return () => window.clearTimeout(timer);
  }, [value]);
  return settled;
}
