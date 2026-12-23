import { useEffect, useId, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { ConfirmDialog, Dialog } from "@/components/ui/dialog";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { ipc, toAppError } from "@/lib/ipc";
import { showSuccess } from "@/lib/notify";
import type { AppError, Session } from "@/types";
import { lineCount, sessionCount } from "./describe";

/**
 * A dialog that was opened from a menu cannot give the focus back, because the entry of the menu is gone.
 * The button of the menu gets it then: `ref={menuButton}`.
 */
export function useFocusAfter(dialogOpen: boolean) {
  const menuButton = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  useEffect(() => {
    if (wasOpen.current && !dialogOpen) {
      window.setTimeout(() => {
        if (document.activeElement === document.body) menuButton.current?.focus();
      });
    }
    wasOpen.current = dialogOpen;
  }, [dialogOpen]);
  return menuButton;
}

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
      title="Rename session"
      size="sm"
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form={form} busy={busy}>
            Rename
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
  const [title, setTitle] = useState(session.title);
  const [missing, setMissing] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const save = async () => {
    const wanted = title.trim();
    if (wanted === "") return setMissing(true);
    if (wanted === session.title) return onDone(null);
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
      <Field label="Title" error={missing && title.trim() === "" ? "Enter a title." : null}>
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
      title="Delete this session?"
      description={
        <>
          <span className="wrap-anywhere font-medium text-ink">{session.title}</span> and its {lineCount(session.segmentCount)}{" "}
          are deleted from this computer. This cannot be undone. Files that you have exported stay.
        </>
      }
      confirmLabel="Delete session"
      danger
      onConfirm={async () => {
        await ipc.deleteSession(session.id);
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
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title="Delete the whole history?"
      description={`${total === 1 ? "The only session" : `All ${sessionCount(total)}`}, with every line, correction and speaker name, will be deleted from this computer. This cannot be undone. Files that you have exported stay.`}
      confirmLabel={total === 1 ? "Delete session" : `Delete ${sessionCount(total)}`}
      danger
      onConfirm={async () => {
        await ipc.deleteAllSessions();
        onDeleted();
        showSuccess("The history is empty");
      }}
    />
  );
}
