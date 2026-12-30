import { History } from "lucide-react";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Panel } from "@/components/ui/panel";
import { Skeleton } from "@/components/ui/progress";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatDuration, formatRelativeDate, titleOf } from "@/lib/format";
import { navigate } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import type { AppError, Session } from "@/types";
import { lineCount } from "../history/describe";
import { More } from "./more";
import { PairLabel } from "@/components/pair-label";

interface RecentSessionsProps {
  sessions: readonly Session[] | undefined;
  error: AppError | null;
  onRetry: () => void;
}

export function RecentSessions({ sessions, error, onRetry }: RecentSessionsProps) {
  const filled = sessions !== undefined && sessions.length > 0;
  return (
    <Panel
      title={t("Recent sessions")}
      padded={false}
      actions={filled && <More label={t("All sessions")} to={{ page: "history" }} />}
    >
      {error && <ErrorNotice error={error} onRetry={onRetry} className="m-5" />}
      {!sessions && !error && <Loading />}
      {sessions?.length === 0 && <Empty />}
      {filled && (
        <ul className="p-1.5">
          {sessions.map((session) => (
            <Row key={session.id} session={session} />
          ))}
        </ul>
      )}
    </Panel>
  );
}

function Row({ session }: { session: Session }) {
  const { id, sourceLanguage, targetLanguage, startedAt, durationMs, segmentCount, captureLabel } = session;
  return (
    <li>
      <button
        type="button"
        onClick={() => navigate({ page: "history", sessionId: id })}
        className="flex w-full items-center gap-5 rounded-md px-3.5 py-2.5 text-left transition-colors duration-150 ease-out hover:bg-hover"
      >
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{titleOf(session)}</span>
          <span className="block truncate text-ink-3 text-xs">
            {formatRelativeDate(startedAt)} · {fromBackend(captureLabel)}
          </span>
        </span>
        <span className="flex max-w-1/2 shrink-0 flex-col items-end text-xs">
          <PairLabel source={sourceLanguage} target={targetLanguage} className="max-w-full text-ink-2" />
          <span className="text-ink-3 tabular-nums">
            {formatDuration(durationMs)} · {lineCount(segmentCount)}
          </span>
        </span>
      </button>
    </li>
  );
}

function Empty() {
  const saveHistory = useSettings((settings) => settings.privacy.saveHistory);
  if (!saveHistory) {
    return (
      <EmptyState
        icon={History}
        title={t("Your history is switched off")}
        description={t("LINGUA does not keep the text of your sessions, so there is nothing to go back to.")}
        action={
          <Button onClick={() => navigate({ page: "settings", section: "privacy" })}>{t("Privacy settings")}</Button>
        }
      />
    );
  }
  return (
    <EmptyState
      icon={History}
      title={t("Your sessions will be here")}
      description={t(
        "The text of everything that LINGUA translates is kept on this computer. You can read it again, search it and save it as subtitles.",
      )}
    />
  );
}

/** Appears only when the answer takes longer than a moment. */
const Loading = () => (
  <div className="fade-in-0 fill-mode-backwards flex animate-in flex-col gap-5 p-5 delay-300">
    {[0, 1, 2].map((row) => (
      <Skeleton key={row} className="h-9" />
    ))}
  </div>
);
