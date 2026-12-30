import { AudioLines, Captions, Download, Ellipsis, FileX2, Pencil, Trash2 } from "lucide-react";
import { useEffect } from "react";
import { ExportDialog } from "@/components/transcript/export-dialog";
import { findLines, useTranscriptSearch } from "@/components/transcript/search";
import { StoredTranscript, TranscriptSkeleton } from "@/components/transcript/stored-transcript";
import { TranscriptSearch } from "@/components/transcript/transcript-search";
import { useStoredSession } from "@/components/transcript/useStoredSession";
import { StatusDot } from "@/components/ui/badge";
import { Button, IconButton } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatDuration } from "@/lib/format";
import { navigate } from "@/stores/router";
import type { Session } from "@/types";
import { fullStart, lineCount, titleOf, useLanguagesOf, wordCount } from "./describe";
import { DeleteDialog, RenameDialog } from "./session-dialogs";
import { useRunningSession } from "./useSessions";

export type SessionDialog = "rename" | "delete";

export interface SessionViewProps {
  id: string;
  /** The entry of the list, when it is there. Its title is shown while the lines are loading. */
  listed: Session | undefined;
  /** What was searched in the history. The first line that contains it is shown. */
  searched: string;
  dialog: SessionDialog | null;
  onDialog: (dialog: SessionDialog | null) => void;
  onRenamed: (session: Session) => void;
  onDeleted: (id: string) => void;
}

/** One session with its facts, its actions and the complete transcript. */
export function SessionView({ id, listed, searched, dialog, onDialog, onRenamed, onDeleted }: SessionViewProps) {
  const { data, error, reload, setData, onChange, onSpeaker } = useStoredSession(id);
  const search = useTranscriptSearch();
  // For a moment after another session was chosen, the data still belongs to the one before.
  const detail = data?.session.id === id ? data : undefined;
  const session = listed ?? detail?.session;
  const segments = detail?.segments;

  const loaded = detail !== undefined;
  useEffect(() => {
    if (!segments) return;
    // A session that was found by its title has nothing to mark in the dialogue.
    const query = findLines(segments, searched).length > 0 ? searched : "";
    search.setState({ query, current: null });
  }, [search, id, loaded, searched]);

  if (error?.code === "not_found" && !detail) {
    return (
      <EmptyState
        icon={FileX2}
        title={t("This session no longer exists")}
        description={t("It was deleted. Choose another one from the list.")}
        className="h-full"
      />
    );
  }
  return (
    <div className="flex h-full min-w-0 flex-col">
      {session && <SessionHeader session={session} onDialog={onDialog} />}
      <div className="flex min-h-0 flex-1 flex-col border-line border-t">
        {detail && detail.segments.length > 0 && <TranscriptSearch search={search} className="shrink-0 px-5 pt-3 pb-1" />}
        <div className="min-h-0 flex-1 px-1">
          {detail ? (
            <StoredTranscript
              segments={detail.segments}
              speakers={detail.speakers}
              search={search}
              onChange={onChange}
              onSpeaker={onSpeaker}
            />
          ) : error ? (
            <ErrorNotice error={error} onRetry={reload} className="m-4" />
          ) : (
            <TranscriptSkeleton />
          )}
        </div>
      </div>
      {session && (
        <>
          <RenameDialog
            session={session}
            open={dialog === "rename"}
            onOpenChange={(open) => onDialog(open ? "rename" : null)}
            onRenamed={(renamed) => {
              setData((now) => now && { ...now, session: renamed });
              onRenamed(renamed);
            }}
          />
          <DeleteDialog
            session={session}
            open={dialog === "delete"}
            onOpenChange={(open) => onDialog(open ? "delete" : null)}
            onDeleted={() => onDeleted(id)}
          />
        </>
      )}
    </div>
  );
}

interface SessionHeaderProps extends Pick<SessionViewProps, "onDialog"> {
  session: Session;
}

function SessionHeader({ session, onDialog }: SessionHeaderProps) {
  const { id, recognitionName, translationName, speechName, captureLabel } = session;
  const languagesOf = useLanguagesOf();
  const running = useRunningSession() === id;
  const title = titleOf(session);
  const facts = [
    [t("Languages"), languagesOf(session)],
    [t("Sound from"), fromBackend(captureLabel)],
    [t("Recognition"), fromBackend(recognitionName)],
    [t("Translation"), fromBackend(translationName)],
    [t("Voice"), fromBackend(speechName)],
  ].filter((fact): fact is [string, string] => Boolean(fact[1]));

  return (
    <header className="flex shrink-0 flex-col gap-1 px-5 pt-3.5 pb-3.5">
      <div className="flex items-start gap-4">
        <h2
          dir="auto"
          title={title}
          className="wrap-anywhere mt-1.25 line-clamp-2 min-w-0 flex-1 select-text text-left font-semibold text-lg tracking-tight"
        >
          {title}
        </h2>
        <div className="flex shrink-0 items-center gap-2">
          {running ? (
            <Button icon={AudioLines} onClick={() => navigate({ page: "live" })}>
              {t("Open live view")}
            </Button>
          ) : (
            <Button icon={Captions} onClick={() => navigate({ page: "studio", sessionId: id })}>
              {t("Edit in studio")}
            </Button>
          )}
          <ExportDialog sessionId={id} trigger={<Button icon={Download}>{t("Export")}</Button>} />
          <DropdownMenu
            trigger={<IconButton icon={Ellipsis} label={t("More actions for this session")} />}
            items={[
              { label: t("Rename…"), icon: Pencil, shortcut: "F2", onSelect: () => onDialog("rename") },
              "separator",
              {
                label: running ? t("Stop the translation to delete") : t("Delete session…"),
                icon: Trash2,
                shortcut: running ? undefined : "Delete",
                danger: true,
                disabled: running,
                onSelect: () => onDialog("delete"),
              },
            ]}
          />
        </div>
      </div>
      {running ? (
        <p className="flex items-center gap-2 text-teal text-xs">
          <StatusDot tone="teal" active />
          {t("Running now")}
        </p>
      ) : (
        <p className="text-ink-2 text-xs tabular-nums">
          {[
            fullStart(session.startedAt),
            formatDuration(session.durationMs),
            lineCount(session.segmentCount),
            wordCount(session.wordCount),
          ].join(" · ")}
        </p>
      )}
      <dl className="flex flex-wrap gap-x-5 gap-y-1 text-xs">
        {facts.map(([name, value], index) => (
          <div key={index} className="flex min-w-0 gap-1.5">
            <dt className="shrink-0 text-ink-3">{name}</dt>
            <dd className="truncate text-ink-2" title={value}>
              {value}
            </dd>
          </div>
        ))}
      </dl>
    </header>
  );
}
