import { ChevronsUpDown } from "lucide-react";
import { useState } from "react";
import { controlLook } from "@/components/ui/input";
import { Popover } from "@/components/ui/popover";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatDuration, formatRelativeDate, titleOf } from "@/lib/format";
import type { Session } from "@/types";
import { lineCount, useLanguagesOf } from "../history/describe";
import { SessionBrowser } from "../history/session-browser";
import { type Sessions, useRunningSession } from "../history/useSessions";

export interface SessionPickerProps {
  sessions: Sessions;
  selected: string | null;
  /** The chosen session, as soon as it is known. */
  session: Session | undefined;
  onChange: (id: string) => void;
}

/** Shows the session that is being edited. A click offers the others, with the search of the history. */
export function SessionPicker({ sessions, selected, session, onChange }: SessionPickerProps) {
  const [open, setOpen] = useState(false);
  const languagesOf = useLanguagesOf();
  const running = useRunningSession();
  const title = session && titleOf(session);
  return (
    <Popover
      label={t("Choose a session")}
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        // The next visit starts with all sessions again.
        if (!next) sessions.setQuery("");
      }}
      className="flex h-105 w-90 flex-col overflow-hidden p-0"
      trigger={
        <button
          type="button"
          aria-label={title ? t("Session: {title}", { title }) : t("Choose a session")}
          className={cn(controlLook, "flex w-full min-w-0 max-w-115 items-center gap-3 rounded-md py-1 pr-2.5 pl-3 text-left")}
        >
          <span className="min-w-0 flex-1">
            <span dir="auto" className="block truncate text-left font-medium">
              {title ?? t("Choose a session")}
            </span>
            <span className="block truncate text-ink-2 text-xs tabular-nums">
              {session
                ? [
                    ...(session.id === running
                      ? [t("Running now")]
                      : [
                          formatRelativeDate(session.startedAt),
                          formatDuration(session.durationMs),
                          lineCount(session.segmentCount),
                        ]),
                    languagesOf(session),
                  ].join(" · ")
                : t("Every stored session can be corrected and exported.")}
            </span>
          </span>
          <ChevronsUpDown className="size-4 shrink-0 text-ink-3" aria-hidden />
        </button>
      }
    >
      <SessionBrowser
        autoFocus
        sessions={sessions}
        selected={selected}
        onOpen={(id) => {
          setOpen(false);
          sessions.setQuery("");
          onChange(id);
        }}
        className="h-full"
      />
    </Popover>
  );
}
