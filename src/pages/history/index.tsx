import { History, Play, ShieldCheck, Trash2 } from "lucide-react";
import { type KeyboardEvent, useCallback, useRef, useState } from "react";
import { Page } from "@/components/page";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Tooltip } from "@/components/ui/tooltip";
import { plural, sentenceGap, sentences, t } from "@/i18n";
import { cn } from "@/lib/cn";
import { navigate, type RouteParams } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { SessionBrowser } from "./session-browser";
import { DeleteAllDialog } from "./session-dialogs";
import type { SessionListHandle } from "./session-list";
import { type SessionDialog, SessionView } from "./session-view";
import { useRunningSession, useSessions, useUnsavedSession } from "./useSessions";

/** A choice in the list takes the place of the one before, so that "back" leaves the page. */
const open = (sessionId?: string) => navigate({ page: "history", sessionId }, { replace: true });

export default function HistoryPage({ sessionId }: RouteParams<"history">) {
  const sessions = useSessions();
  const { found, total } = sessions;
  const saving = useSettings((settings) => settings.privacy.saveHistory);
  const running = useRunningSession();
  const unsaved = useUnsavedSession(sessions.newest);
  const [dialog, setDialog] = useState<SessionDialog | null>(null);
  const list = useRef<SessionListHandle>(null);

  const listed = found?.sessions.find(({ id }) => id === sessionId);
  // Without a choice, or when a search has left it out: the first one.
  const keepsChoice = sessionId !== undefined && (listed !== undefined || !found?.text);
  const selected = keepsChoice ? sessionId : (found?.sessions[0]?.id ?? null);

  const onDeleted = useCallback(
    (id: string) => {
      const position = found?.sessions.findIndex((session) => session.id === id) ?? -1;
      const next = found?.sessions[position + 1] ?? found?.sessions[position - 1];
      sessions.remove(id);
      open(position < 0 ? undefined : next?.id);
    },
    [found, sessions.remove],
  );

  const onAllDeleted = () => {
    sessions.setQuery("");
    sessions.reload();
    open();
  };

  const onListKey = (event: KeyboardEvent) => {
    if (selected === null || (event.key !== "F2" && event.key !== "Delete")) return;
    event.preventDefault();
    if (event.key === "F2") setDialog("rename");
    else if (selected !== running) setDialog("delete");
  };

  const isEmpty = total === 0 && sessions.query === "" && sessionId === undefined;
  return (
    <Page
      layout="fill"
      title={t("Translation History")}
      description={<Summary total={total} />}
      className="flex flex-col gap-4"
      actions={total ? <DeleteAll total={total} onDeleted={onAllDeleted} /> : undefined}
    >
      {sessions.error && !found ? (
        <ErrorNotice error={sessions.error} onRetry={sessions.reload} />
      ) : isEmpty ? (
        <NothingStored saving={saving} unsaved={unsaved} />
      ) : (
        <>
          {!saving && total !== null && <NotSaving unsaved={unsaved} />}
          <div
            className={cn(
              "flex min-h-0 flex-1 overflow-hidden rounded-lg border border-line bg-surface shadow-panel",
              // Nobody should see an empty frame for a moment, least of all in front of "No sessions yet".
              !found && "fade-in-0 animate-in fill-mode-both delay-200 duration-150",
            )}
          >
            <SessionBrowser
              sessions={sessions}
              list={list}
              selected={selected}
              onOpen={open}
              opensOnMove
              onKeyDown={onListKey}
              className="w-72 shrink-0 border-line border-r min-[1120px]:w-80"
            />
            <section aria-label={t("Session")} className="min-w-0 flex-1">
              {selected !== null && (
                <SessionView
                  id={selected}
                  listed={found?.sessions.find(({ id }) => id === selected)}
                  searched={found?.text ?? ""}
                  dialog={dialog}
                  onDialog={setDialog}
                  onRenamed={sessions.replace}
                  onDeleted={onDeleted}
                />
              )}
            </section>
          </div>
        </>
      )}
    </Page>
  );
}

function Summary({ total }: { total: number | null }) {
  const days = useSettings((settings) => settings.privacy.historyDays);
  if (!total) return t("Read, search and export what you have translated.");
  const kept = plural(
    total,
    "{count} session on this computer. Only the text is kept, never the sound.",
    "{count} sessions on this computer. Only the text is kept, never the sound.",
  );
  if (days === null) return kept;
  return sentences(kept, plural(days, "Sessions are deleted after one day.", "Sessions are deleted after {count} days."));
}

function DeleteAll({ total, onDeleted }: { total: number; onDeleted: () => void }) {
  const [asking, setAsking] = useState(false);
  const { active } = useSession();
  return (
    <>
      <Tooltip label={active && t("Stop the translation first")} side="bottom">
        <Button
          variant="ghost"
          icon={Trash2}
          aria-disabled={active || undefined}
          className="aria-disabled:opacity-45"
          onClick={() => !active && setAsking(true)}
        >
          {t("Delete all")}
        </Button>
      </Tooltip>
      <DeleteAllDialog total={total} open={asking} onOpenChange={setAsking} onDeleted={onDeleted} />
    </>
  );
}

const openPrivacy = () => navigate({ page: "settings", section: "privacy" });

function NotSaving({ unsaved }: { unsaved: string | null }) {
  return (
    <div role="note" className="flex shrink-0 items-center gap-3 rounded-lg border border-line bg-surface py-2 pr-2 pl-4 shadow-panel">
      <ShieldCheck className="size-4 shrink-0 text-ink-2" aria-hidden />
      <p className="min-w-0 flex-1 text-pretty">
        {t("New sessions are not saved.")}
        {sentenceGap()}
        <span className="text-ink-2">
          {unsaved
            ? t("The last one stays in the studio until the next session starts or LINGUA is closed.")
            : t("The ones below stay until you delete them.")}
        </span>
      </p>
      {unsaved && (
        <Button size="sm" onClick={() => navigate({ page: "studio", sessionId: unsaved })}>
          {t("Open the last session")}
        </Button>
      )}
      <Button size="sm" onClick={openPrivacy}>
        {t("Privacy settings")}
      </Button>
    </div>
  );
}

function NothingStored({ saving, unsaved }: { saving: boolean; unsaved: string | null }) {
  if (saving) {
    return (
      <EmptyState
        icon={History}
        title={t("No sessions yet")}
        description={t("Everything you translate is kept here as text, so that you can read, search and export it later.")}
        action={
          <Button variant="primary" icon={Play} onClick={() => navigate({ page: "live" })}>
            {t("Go to Live Translator")}
          </Button>
        }
        className="flex-1"
      />
    );
  }
  return (
    <EmptyState
      icon={ShieldCheck}
      title={t("Your sessions are not saved")}
      description={
        unsaved
          ? t(
              "You have switched the history off. The last session stays in the studio until the next one starts or LINGUA is closed.",
            )
          : t(
              "You have switched the history off, so a session is gone when the next one starts or LINGUA is closed. You can change that in the privacy settings.",
            )
      }
      action={
        <div className="flex gap-2">
          {unsaved && (
            <Button onClick={() => navigate({ page: "studio", sessionId: unsaved })}>{t("Open the last session")}</Button>
          )}
          <Button onClick={openPrivacy}>{t("Privacy settings")}</Button>
        </div>
      }
      className="flex-1"
    />
  );
}
