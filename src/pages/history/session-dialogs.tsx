import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { ConfirmDialog, Dialog } from "@/components/ui/dialog";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { plural, rich, t } from "@/i18n";
import { titleOf } from "@/lib/format";
import { ipc, toAppError } from "@/lib/ipc";
import { showSuccess } from "@/lib/notify";
import { forgetSession } from "@/stores/backend";
import type { AppError, Session } from "@/types";
import { lineCount } from "./describe";

interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export interface RenameDialogProps extends DialogProps {
  session: Session;
  onRenamed: (session: Session) => void;
}

export function RenameDialog({ session, open, onOpenChange, onRenamed }: RenameDialogProps) {
  const form = useId();
  const [busy, setBusy] = useState(false);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !busy && onOpenChange(next)}
      title={t("Rename session")}
      size="sm"
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={() => onOpenChange(false)}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" type="submit" form={form} busy={busy}>
            {t("Rename")}
          </Button>
        </>
      }
    >
      {/* Only there while the dialog is open, so it always starts with the current title. */}
      <TitleForm
        id={form}
        session={session}
        onBusy={setBusy}
        onDone={(renamed) => {
          if (renamed) onRenamed(renamed);
          onOpenChange(false);
        }}
      />
    </Dialog>
  );
}

interface TitleFormProps {
  id: string;
  session: Session;
  onBusy: (busy: boolean) => void;
  /** `null` when the title has not changed. */
  onDone: (renamed: Session | null) => void;
}

function TitleForm({ id, session, onBusy, onDone }: TitleFormProps) {
  const current = titleOf(session);
  const [title, setTitle] = useState(current);
  const [missing, setMissing] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const save = async () => {
    const wanted = title.trim();
    if (wanted === "") return setMissing(true);
    if (wanted === current) return onDone(null);
    onBusy(true);
    setError(null);
    try {
      onDone(await ipc.renameSession(session.id, wanted));
    } catch (problem) {
      setError(toAppError(problem));
    } finally {
      onBusy(false);
    }
  };

  return (
    <form
      id={id}
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <Field label={t("Title")} error={missing && title.trim() === "" ? t("Enter a title.") : null}>
        <Input value={title} onChange={setTitle} onFocus={(event) => event.target.select()} dir="auto" maxLength={200} />
      </Field>
      {error && <ErrorNotice error={error} compact />}
    </form>
  );
}

export interface DeleteDialogProps extends DialogProps {
  session: Session;
  onDeleted: () => void;
}

export function DeleteDialog({ session, open, onOpenChange, onDeleted }: DeleteDialogProps) {
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t("Delete this session?")}
      description={rich(
        "{title} and its {lines} are deleted from this computer. This cannot be undone. Files that you have exported stay.",
        {
          title: <span className="wrap-anywhere font-medium text-ink">{titleOf(session)}</span>,
          lines: lineCount(session.segmentCount),
        },
      )}
      confirmLabel={t("Delete session")}
      danger
      onConfirm={async () => {
        await ipc.deleteSession(session.id);
        forgetSession(session.id);
        onDeleted();
      }}
    />
  );
}

export interface DeleteAllDialogProps extends DialogProps {
  total: number;
  onDeleted: () => void;
}

export function DeleteAllDialog({ total, open, onOpenChange, onDeleted }: DeleteAllDialogProps) {
  // Has texts of its own, because in some languages 21 has the same plural form as 1.
  const isOnly = total === 1;
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t("Delete the whole history?")}
      description={
        isOnly
          ? t(
              "The only session, with every line, correction and speaker name, will be deleted from this computer. This cannot be undone. Files that you have exported stay.",
            )
          : plural(
              total,
              "All {count} session, with every line, correction and speaker name, will be deleted from this computer. This cannot be undone. Files that you have exported stay.",
              "All {count} sessions, with every line, correction and speaker name, will be deleted from this computer. This cannot be undone. Files that you have exported stay.",
            )
      }
      confirmLabel={isOnly ? t("Delete session") : plural(total, "Delete {count} session", "Delete {count} sessions")}
      danger
      onConfirm={async () => {
        await ipc.deleteAllSessions();
        forgetSession(null);
        onDeleted();
        showSuccess(t("The history is empty"));
      }}
    />
  );
}
