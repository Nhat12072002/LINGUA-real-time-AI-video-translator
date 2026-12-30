import { Captions, Download, Ellipsis, FileX2, History, Pencil, Play } from "lucide-react";
import { useMemo, useState } from "react";
import { ExportDialog } from "@/components/transcript/export-dialog";
import { useTranscriptSearch } from "@/components/transcript/search";
import { StoredTranscript, TranscriptSkeleton } from "@/components/transcript/stored-transcript";
import { TranscriptSearch } from "@/components/transcript/transcript-search";
import { type StoredSession, useStoredSession } from "@/components/transcript/useStoredSession";
import { Badge } from "@/components/ui/badge";
import { Button, IconButton } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Select } from "@/components/ui/select";
import { t } from "@/i18n";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { navigate } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import type { SessionDetail } from "@/types";
import { RenameDialog } from "../history/session-dialogs";
import { type Sessions, useSessions, useUnsavedSession } from "../history/useSessions";
import { belongsTo, filterOptions, type LineFilter } from "./line-filter";
import { LineStage } from "./line-stage";
import { SessionPicker } from "./session-picker";
import { Speakers } from "./speakers";
import { useStudio } from "./store";

/** Correct the subtitles of one session and export them. */
export function Editor() {
  const sessions = useSessions();
  const chosen = useStudio((state) => state.sessionId);
  // Without a history the last session can still be edited, until the next one starts or LINGUA is closed.
  const unsaved = useUnsavedSession(sessions.newest);
  const id = chosen ?? unsaved ?? sessions.newest ?? null;

  if (id !== null) return <SessionEditor id={id} sessions={sessions} unsaved={id === unsaved} />;
  if (sessions.error) return <ErrorNotice error={sessions.error} onRetry={sessions.reload} />;
  return sessions.total === 0 ? <NothingToEdit /> : null;
}

function NothingToEdit() {
  const saving = useSettings((settings) => settings.privacy.saveHistory);
  return (
    <EmptyState
      icon={Captions}
      title={t("Nothing to edit yet")}
      description={
        saving
          ? t("After your first translation you can correct its lines here, name the speakers and export the subtitles.")
          : t("Your sessions are not saved. The last one can be edited here until the next one starts or LINGUA is closed.")
      }
      action={
        <div className="flex gap-2">
          {!saving && (
            <Button onClick={() => navigate({ page: "settings", section: "privacy" })}>{t("Privacy settings")}</Button>
          )}
          <Button variant="primary" icon={Play} onClick={() => navigate({ page: "live" })}>
            {t("Go to Live Translator")}
          </Button>
        </div>
      }
      className="h-full"
    />
  );
}

interface SessionEditorProps {
  id: string;
  sessions: Sessions;
  /** Only in memory, so it cannot be renamed and has no place in the history. */
  unsaved: boolean;
}

function SessionEditor({ id, sessions, unsaved }: SessionEditorProps) {
  const stored = useStoredSession(id);
  const { error, reload, setData } = stored;
  // For a moment after another session was chosen, the data still belongs to the one before.
  const data = stored.data?.session.id === id ? stored.data : undefined;
  const [renaming, setRenaming] = useState(false);
  const listed = sessions.found?.sessions.find((session) => session.id === id);
  const session = listed ?? data?.session;

  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      <div className="flex min-h-10 shrink-0 items-center gap-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <SessionPicker
            sessions={sessions}
            selected={id}
            session={session}
            onChange={(sessionId) => navigate({ page: "studio", sessionId }, { replace: true })}
          />
          {unsaved && <Badge>{t("Not saved")}</Badge>}
        </div>
        {session && !unsaved && (
          <DropdownMenu
            trigger={<IconButton icon={Ellipsis} label={t("More actions for this session")} />}
            items={[
              { label: t("Rename…"), icon: Pencil, onSelect: () => setRenaming(true) },
              {
                label: t("Show in history"),
                icon: History,
                onSelect: () => navigate({ page: "history", sessionId: id }),
              },
            ]}
          />
        )}
        {data && (
          <ExportDialog
            sessionId={id}
            trigger={
              <Button variant="primary" icon={Download}>
                {t("Export")}
              </Button>
            }
          />
        )}
      </div>
      {data ? (
        <Lines key={id} detail={data} stored={stored} />
      ) : error?.code === "not_found" ? (
        <EmptyState
          icon={FileX2}
          title={t("This session no longer exists")}
          description={t("It was deleted. Choose another one above.")}
          className="flex-1"
        />
      ) : error ? (
        <ErrorNotice error={error} onRetry={reload} />
      ) : (
        <div className="min-h-0 flex-1 rounded-lg border border-line bg-surface">
          <TranscriptSkeleton />
        </div>
      )}
      {session && (
        <RenameDialog
          session={session}
          open={renaming}
          onOpenChange={setRenaming}
          onRenamed={(renamed) => {
            setData((now) => now && { ...now, session: renamed });
            sessions.replace(renamed);
          }}
        />
      )}
    </div>
  );
}

function Lines({ detail, stored: { onChange, onSpeaker } }: { detail: SessionDetail; stored: StoredSession }) {
  const { segments, speakers, session } = detail;
  const search = useTranscriptSearch();
  const [active, setActive] = useState<string | null>(null);
  const [filter, setFilter] = useState<LineFilter>("all");
  const wide = useMediaQuery("(min-width: 1120px)");
  const side = wide ? 320 : 272;

  // Taken when the filter is chosen. A line that was corrected must not disappear from under the hands of the user.
  const chosen = useMemo(
    () => (filter === "all" ? null : new Set(segments.filter((line) => belongsTo(filter, line)).map(({ id }) => id))),
    [filter],
  );
  const shown = useMemo(() => (chosen ? segments.filter(({ id }) => chosen.has(id)) : segments), [segments, chosen]);
  const options = useMemo(() => filterOptions(segments, speakers, filter), [segments, speakers, filter]);

  return (
    <div className="flex min-h-0 flex-1 gap-5">
      <section
        aria-label={t("Lines")}
        className="flex min-w-0 flex-1 flex-col rounded-lg border border-line bg-surface shadow-panel"
      >
        <div className="flex shrink-0 gap-2 border-line border-b p-3">
          <Select
            label={t("Lines to show")}
            value={filter}
            options={options}
            onChange={setFilter}
            className="w-48 shrink-0 min-[1120px]:w-56"
          />
          <TranscriptSearch search={search} className="flex-1" />
        </div>
        <div className="min-h-0 flex-1 px-1">
          <StoredTranscript
            segments={shown}
            speakers={speakers}
            search={search}
            onChange={onChange}
            onSpeaker={onSpeaker}
            onActiveChange={setActive}
          />
        </div>
      </section>
      <div className="flex min-h-0 shrink-0 flex-col gap-3 overflow-y-auto" style={{ width: side }}>
        <LineStage line={segments.find(({ id }) => id === active) ?? shown[0]} speakers={speakers} width={side} />
        <Speakers speakers={speakers} segments={segments} language={session.targetLanguage} onSpeaker={onSpeaker} />
      </div>
    </div>
  );
}
