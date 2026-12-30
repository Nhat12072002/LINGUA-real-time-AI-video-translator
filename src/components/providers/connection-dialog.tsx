import { ArrowLeft, CircleCheck, CircleX } from "lucide-react";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { sentenceGap, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatLatency } from "@/lib/format";
import type { Connection, ProviderDescriptor, ServiceKind } from "@/types";
import { ConnectionFields } from "./connection-fields";
import { PrivacyNote } from "./provider-mark";
import { ProviderList } from "./provider-list";
import { isLocal, useProvider } from "./services";
import { type ConnectionForm, useConnectionForm } from "./use-connection-form";

export interface ConnectionDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Edits this connection. Without it, a new one is added. */
  connection?: Connection;
  /** Offers only providers that can do this job. */
  service?: ServiceKind;
  onSaved?: (connection: Connection) => void;
}

/** Radix returns the focus only to a trigger of its own, and here one dialog follows the other. */
function useReturnFocus(open: boolean) {
  // Before the dialog takes the focus.
  useLayoutEffect(() => {
    if (!open) return undefined;
    const opener = document.activeElement;
    return () => void setTimeout(() => opener instanceof HTMLElement && opener.focus());
  }, [open]);
}

/** Adds a provider or edits a connection. */
export function ConnectionDialog({ open, connection, ...props }: ConnectionDialogProps) {
  useReturnFocus(open);
  // Everything that was typed, the key above all, is gone as soon as the dialog closes.
  if (!open) return null;
  return connection ? <EditDialog connection={connection} {...props} /> : <AddDialog {...props} />;
}

type OpenDialogProps = Omit<ConnectionDialogProps, "open" | "connection">;

function EditDialog({ connection, ...props }: OpenDialogProps & { connection: Connection }) {
  const provider = useProvider(connection.kind);
  if (!provider) return null;
  const title = t("Edit {name}", { name: connection.name });
  return <FormDialog title={title} provider={provider} connection={connection} {...props} />;
}

function AddDialog({ service, onOpenChange, onSaved }: OpenDialogProps) {
  const [provider, setProvider] = useState<ProviderDescriptor | null>(null);
  if (provider) {
    return (
      <FormDialog
        key={provider.kind}
        title={t("Connect {name}", { name: fromBackend(provider.name) })}
        provider={provider}
        connection={null}
        onOpenChange={onOpenChange}
        onSaved={onSaved}
        onBack={() => setProvider(null)}
      />
    );
  }
  return (
    <Dialog
      open
      onOpenChange={onOpenChange}
      title={t("Add a provider")}
      description={t("You can connect several and pick one for each job.")}
      size="lg"
    >
      <ProviderList service={service} onChoose={setProvider} />
    </Dialog>
  );
}

/** The answer to a test, or why there is none yet. Always visible, also when the form scrolls. */
function TestResult({ form }: { form: ConnectionForm }) {
  const { test, problem, busy, errors } = form;
  const error = problem ?? test?.error ?? null;
  const strip = (tone: "success" | "danger", content: ReactNode) => (
    <div
      role={tone === "danger" ? "alert" : "status"}
      className={cn(
        "flex items-start gap-2.5 rounded-md border px-3 py-2.5 text-xs",
        tone === "success" ? "border-success/30 bg-success/8" : "border-danger/30 bg-danger/8",
      )}
    >
      {tone === "success" ? (
        <CircleCheck className="mt-0.5 size-3.5 shrink-0 text-success" aria-hidden />
      ) : (
        <CircleX className="mt-0.5 size-3.5 shrink-0 text-danger" aria-hidden />
      )}
      <div className="wrap-anywhere min-w-0 flex-1 select-text">{content}</div>
    </div>
  );
  if (test?.ok) {
    return strip(
      "success",
      <>
        {fromBackend(test.message)}
        {sentenceGap()}
        <span className="text-ink-2">{t("Answered in {time}.", { time: formatLatency(test.latencyMs) })}</span>
      </>,
    );
  }
  // An error that belongs to a field stands below that field.
  if (busy === null && (error || test) && Object.keys(errors).length === 0) {
    return strip(
      "danger",
      <>
        <p className="font-medium">{fromBackend(error?.message ?? test?.message)}</p>
        {error?.hint && <p className="text-ink-2">{fromBackend(error.hint)}</p>}
      </>,
    );
  }
  return null;
}

function hintFor({ draft, test, busy, errors, problem, saved, accessChanged }: ConnectionForm, isNew: boolean): string {
  if (busy === "testing") return t("Waiting for an answer");
  if (Object.keys(errors).length > 0) return t("Check the marked fields.");
  if (test || problem) return "";
  if (saved === null) return t("Not tested. You can save it anyway.");
  if (accessChanged) return t("The changes are not tested.");
  // Only after "Save and load models", where the dialog stays open.
  return isNew && draft.models === saved.models ? t("The server is saved.") : "";
}

interface FormDialogProps extends Omit<OpenDialogProps, "service"> {
  title: string;
  provider: ProviderDescriptor;
  connection: Connection | null;
  onBack?: () => void;
}

function FormDialog({ title, provider, connection, onOpenChange, onSaved, onBack }: FormDialogProps) {
  const form = useConnectionForm(provider, connection);
  const { draft, errors, busy } = form;
  const body = useRef<HTMLDivElement>(null);

  // To the first field after the provider was chosen, and to the first problem after a test.
  const isNew = connection === null;
  useEffect(() => {
    if (isNew) body.current?.querySelector<HTMLElement>("input")?.focus();
  }, [isNew]);
  useEffect(() => {
    if (Object.keys(errors).length > 0) body.current?.querySelector<HTMLElement>("[aria-invalid='true']")?.focus();
  }, [errors]);

  const save = async () => {
    const saved = await form.save();
    if (!saved) return;
    onOpenChange(false);
    onSaved?.(saved);
  };

  return (
    <Dialog
      open
      onOpenChange={onOpenChange}
      title={title}
      footer={
        <div className="flex min-w-0 flex-1 flex-col gap-3">
          <TestResult form={form} />
          <div className="flex items-center gap-2">
            {onBack && form.saved === null && (
              <Button variant="ghost" icon={ArrowLeft} className="-ml-3" onClick={onBack}>
                {t("Back")}
              </Button>
            )}
            <p className="min-w-0 flex-1 truncate text-ink-3 text-xs">{hintFor(form, isNew)}</p>
            <Button busy={busy === "testing"} disabled={busy === "saving"} onClick={() => void form.runTest()}>
              {t("Test connection")}
            </Button>
            <Button variant="primary" busy={busy === "saving"} onClick={() => void save()}>
              {t("Save")}
            </Button>
          </div>
        </div>
      }
    >
      <div ref={body} className="flex flex-col gap-5">
        <PrivacyNote
          local={isLocal({ kind: draft.kind, endpoint: draft.endpoint }, provider)}
          text={fromBackend(provider.privacyNote)}
          className="rounded-md bg-hover px-3 py-2.5"
        />
        <ConnectionFields form={form} provider={provider} />
      </div>
    </Dialog>
  );
}
