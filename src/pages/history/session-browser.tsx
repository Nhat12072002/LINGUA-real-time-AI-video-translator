import { SearchX } from "lucide-react";
import { type KeyboardEvent, type RefObject, useRef } from "react";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { SearchInput } from "@/components/ui/input";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { SessionList, type SessionListHandle, type SessionListProps, SessionListSkeleton } from "./session-list";
import type { Sessions } from "./useSessions";

export interface SessionBrowserProps extends Pick<SessionListProps, "selected" | "onOpen" | "opensOnMove" | "onKeyDown"> {
  sessions: Sessions;
  /** To move the focus into the list. */
  list?: RefObject<SessionListHandle | null>;
  autoFocus?: boolean;
  className?: string;
}

/** Search field and list. The arrow down key goes from the field into the list. Needs a height. */
export function SessionBrowser({ sessions, list, autoFocus, className, ...listProps }: SessionBrowserProps) {
  const { query, setQuery, found, searching, error, reload, loadMore, moreError, retryMore } = sessions;
  const ownList = useRef<SessionListHandle>(null);
  const handle = list ?? ownList;

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "ArrowDown" && event.key !== "Enter") return;
    event.preventDefault();
    handle.current?.focus();
  };

  return (
    <div className={cn("flex min-h-0 flex-col", className)}>
      <div className="p-3">
        <SearchInput
          label={t("Search titles and dialogue")}
          value={query}
          onChange={setQuery}
          onKeyDown={onKeyDown}
          autoFocus={autoFocus}
        />
      </div>
      <div className={cn("min-h-0 flex-1 transition-opacity duration-150", searching && "opacity-55 delay-300")}>
        {error ? (
          <ErrorNotice error={error} onRetry={reload} compact className="mx-3" />
        ) : !found ? (
          <SessionListSkeleton />
        ) : found.sessions.length === 0 ? (
          <EmptyState
            icon={SearchX}
            title={t("Nothing found")}
            description={
              found.text
                ? t("No title and no line contains “{text}”.", { text: found.text })
                : t("There are no sessions.")
            }
            action={
              found.text && (
                <Button size="sm" onClick={() => setQuery("")}>
                  {t("Show all sessions")}
                </Button>
              )
            }
            className="px-4 py-10"
          />
        ) : (
          <SessionList ref={handle} sessions={found.sessions} total={found.total} onEnd={loadMore} {...listProps} />
        )}
      </div>
      {moreError && !error && <ErrorNotice error={moreError} onRetry={retryMore} compact className="m-3" />}
    </div>
  );
}
