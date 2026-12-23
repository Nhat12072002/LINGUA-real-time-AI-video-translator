/** Toasts. Every error that is not shown in place goes through `showError`. */
import { toast } from "sonner";
import { toAppError } from "@/lib/ipc";
import { navigate, type Route } from "@/stores/router";
import type { AppError, ErrorCode, Notice } from "@/types";

export interface NoticeAction {
  label: string;
  onClick: () => void;
}

const open = (label: string, route: Route): NoticeAction => ({ label, onClick: () => navigate(route) });

/** The place where the user can solve a problem, when there is one. */
export function solutionFor(code: ErrorCode | null): NoticeAction | undefined {
  switch (code) {
    case "missing_api_key":
    case "invalid_api_key":
    case "quota_exceeded":
      return open("Check providers", { page: "settings", section: "translation" });
    case "provider_not_configured":
    case "model_not_installed":
      return open("Open setup", { page: "setup" });
    case "no_audio_device":
    case "audio_device_lost":
    case "application_not_found":
    case "capture_blocked":
      return open("Audio settings", { page: "settings", section: "audio" });
    case "shortcut_unavailable":
      return open("Change shortcut", { page: "settings", section: "shortcuts" });
    default:
      return undefined;
  }
}

const READ_MS = { info: 5000, success: 4000, warning: 8000, error: 10_000 };

export function showNotice({ level, title, message, code }: Notice, action = solutionFor(code)) {
  // One toast per problem. The same failure for ten lines in a row must not fill the screen.
  const id = code ?? `${level}:${title}`;
  return toast[level](title, { id, description: message ?? undefined, duration: READ_MS[level], action });
}

/** Takes a toast away that is not true any more. `showNotice` returns its id. */
export const closeNotice = (id: ReturnType<typeof showNotice>) => void toast.dismiss(id);

export const showSuccess = (title: string, message: string | null = null) =>
  showNotice({ level: "success", title, message, code: null });

/** Shows an error with its hint. Without `action`, a button leads to the place that solves the problem, if any. */
export function showError(error: unknown, action?: NoticeAction): AppError {
  const known = toAppError(error);
  // The user cancelled it, so there is nothing to tell.
  if (known.code === "cancelled") return known;
  if (known.code === "internal") console.error(error);
  showNotice({ level: "error", title: known.message, message: known.hint, code: known.code }, action);
  return known;
}
