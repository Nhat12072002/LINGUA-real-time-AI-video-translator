import { X } from "lucide-react";
import { AlertDialog, Dialog as Radix } from "radix-ui";
import { type KeyboardEvent as ReactKeyboardEvent, type ReactNode, useRef, useState } from "react";
import { t } from "@/i18n";
import { isSecondClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { toAppError } from "@/lib/ipc";
import type { AppError } from "@/types";
import { Button, IconButton } from "./button";
import { ErrorNotice } from "./error-notice";
import { FieldBoundary } from "./field";

const backdrop = "fade-in-0 fixed inset-0 z-40 animate-in bg-backdrop duration-150";
const sheet =
  "fade-in-0 zoom-in-98 -translate-x-1/2 -translate-y-1/2 fixed top-[calc(50%+20px)] left-1/2 z-40 flex max-h-[calc(100vh-88px)] w-[calc(100vw-48px)] animate-in flex-col rounded-xl bg-popup shadow-popup duration-150 focus-visible:outline-none";

/** The title bar and toasts stay usable while a dialog is open. A click there must not close it. */
function keepOpen(event: CustomEvent<{ originalEvent: Event }>) {
  const { target } = event.detail.originalEvent;
  if (target instanceof Element && target.closest("[data-stays-usable], [data-sonner-toaster]")) event.preventDefault();
}

/** Radix sees Escape before the field does. The first press clears a search, the second one closes the dialog. */
function clearSearchFirst(event: KeyboardEvent) {
  const { activeElement } = document;
  const inSearch = activeElement instanceof HTMLInputElement && activeElement.getAttribute("role") === "searchbox";
  if (inSearch && activeElement.value) event.preventDefault();
}

/** The key that has opened the dialog may still be held down. It must not send off the form in it. */
function pressOnce(event: ReactKeyboardEvent) {
  if (event.key === "Enter" && event.repeat && event.target instanceof HTMLInputElement) event.preventDefault();
}

/** The first field gets the focus, not the close button, which would also show its tooltip. */
function focusContent(event: Event) {
  const { currentTarget } = event;
  if (!(currentTarget instanceof HTMLElement)) return;
  event.preventDefault();
  const body = currentTarget.querySelector("[data-dialog-body]");
  const first = body?.querySelector<HTMLElement>("input:enabled, textarea:enabled, button:enabled, [tabindex='0']");
  (first ?? currentTarget).focus();
}

/** The last element of the page with the focus. An entry of a menu or a list is gone before its dialog closes. */
let lastOnPage: HTMLElement | null = null;
document.addEventListener("focusin", ({ target }) => {
  if (target instanceof HTMLElement && !target.closest("[role='dialog'], [role='alertdialog'], [data-radix-popper-content-wrapper]")) {
    lastOnPage = target;
  }
});

/** Radix returns the focus only to its own trigger. A dialog that is opened with `open` has none. */
function useReturnFocus() {
  const opener = useRef<Element | null>(null);
  return {
    remember: () => {
      opener.current = document.activeElement;
    },
    onCloseAutoFocus: (event: Event) => {
      // Another dialog has already taken over, and the opener is behind it.
      if (document.activeElement?.closest("[role='dialog'], [role='alertdialog']")) {
        event.preventDefault();
        return;
      }
      const place = [opener.current, lastOnPage].find(
        (element) => element instanceof HTMLElement && element.isConnected && element !== document.body,
      );
      if (!(place instanceof HTMLElement)) return;
      event.preventDefault();
      place.focus();
    },
  };
}

export interface DialogProps {
  /** A button that opens the dialog. Leave it out and use `open` to open it from somewhere else. */
  trigger?: ReactNode;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  children: ReactNode;
  /** Buttons at the bottom right, the main action last. */
  footer?: ReactNode;
  size?: "sm" | "md" | "lg";
}

export function Dialog({
  trigger,
  open,
  onOpenChange,
  title,
  description,
  children,
  footer,
  size = "md",
}: DialogProps) {
  const { remember, onCloseAutoFocus } = useReturnFocus();
  return (
    <Radix.Root open={open} onOpenChange={onOpenChange}>
      {trigger && <Radix.Trigger asChild>{trigger}</Radix.Trigger>}
      <Radix.Portal>
        <Radix.Overlay className={backdrop} />
        <Radix.Content
          onInteractOutside={(event) => {
            // The first one has opened the dialog, or closed a list or a message above it.
            if (isSecondClick()) event.preventDefault();
            else keepOpen(event);
          }}
          onKeyDown={pressOnce}
          onOpenAutoFocus={(event) => {
            remember();
            focusContent(event);
          }}
          onCloseAutoFocus={onCloseAutoFocus}
          onEscapeKeyDown={clearSearchFirst}
          {...(description ? {} : { "aria-describedby": undefined })}
          className={cn(sheet, { sm: "max-w-105", md: "max-w-140", lg: "max-w-190" }[size])}
        >
          <FieldBoundary>
            <header className="flex items-start gap-4 px-6 pt-5 pb-4">
              <div className="min-w-0 flex-1">
                <Radix.Title className="font-semibold text-lg">{title}</Radix.Title>
                {description && <Radix.Description className="mt-1 text-ink-2">{description}</Radix.Description>}
              </div>
              <Radix.Close asChild>
                <IconButton icon={X} label={t("Close")} size="sm" className="-mr-2" />
              </Radix.Close>
            </header>
            <div data-dialog-body className="min-h-0 flex-1 overflow-y-auto px-6 pt-1 pb-6">{children}</div>
            {footer && (
              <footer className="flex shrink-0 items-center justify-end gap-2 border-line border-t px-6 py-4">
                {footer}
              </footer>
            )}
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export interface ConfirmDialogProps {
  trigger?: ReactNode;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** A question: "Delete this session?" */
  title: string;
  /** What will happen, and whether it can be undone. */
  description: ReactNode;
  /** The action itself, not "OK": "Delete session". */
  confirmLabel: string;
  /** Red button, for actions that cannot be undone. */
  danger?: boolean;
  /** The dialog stays open until this has finished. An error is shown inside it. */
  onConfirm: () => unknown;
}

/** Asks before an action that cannot be undone. The focus starts on "Cancel". */
export function ConfirmDialog({
  trigger,
  open: openFromOutside,
  onOpenChange,
  title,
  description,
  confirmLabel,
  danger = false,
  onConfirm,
}: ConfirmDialogProps) {
  const [openHere, setOpenHere] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const open = openFromOutside ?? openHere;
  const { remember, onCloseAutoFocus } = useReturnFocus();

  const setOpen = (next: boolean) => {
    if (busy) return;
    setError(null);
    setOpenHere(next);
    onOpenChange?.(next);
  };

  const confirm = async () => {
    setBusy(true);
    setError(null);
    try {
      await onConfirm();
      setOpenHere(false);
      onOpenChange?.(false);
    } catch (problem) {
      setError(toAppError(problem));
    } finally {
      setBusy(false);
    }
  };

  return (
    <AlertDialog.Root open={open} onOpenChange={setOpen}>
      {trigger && <AlertDialog.Trigger asChild>{trigger}</AlertDialog.Trigger>}
      <AlertDialog.Portal>
        <AlertDialog.Overlay className={backdrop} />
        <AlertDialog.Content
          onOpenAutoFocus={remember}
          onCloseAutoFocus={onCloseAutoFocus}
          className={cn(sheet, "max-w-105 p-6")}
        >
          <AlertDialog.Title className="font-semibold text-lg">{title}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-ink-2">{description}</AlertDialog.Description>
          {error && <ErrorNotice error={error} compact className="mt-4" />}
          <div className="mt-6 flex justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button disabled={busy}>{t("Cancel")}</Button>
            </AlertDialog.Cancel>
            <Button variant={danger ? "danger" : "primary"} busy={busy} onClick={() => void confirm()}>
              {confirmLabel}
            </Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
