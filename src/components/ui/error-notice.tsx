import { CircleAlert, RotateCw } from "lucide-react";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { type NoticeAction, solutionFor } from "@/lib/notify";
import type { AppError } from "@/types";
import { Button } from "./button";

export interface ErrorNoticeProps {
  /** With the texts of the backend, which are translated here. */
  error: AppError;
  /** Adds "Try again". */
  onRetry?: () => void;
  /** Without it, a button leads to the place that solves the problem, if there is one. */
  action?: NoticeAction;
  /** Smaller, for forms and dialogs. */
  compact?: boolean;
  className?: string;
}

/**
 * An error in the place where it matters. For an error without a place use `showError`.
 * When it goes, the next notice may move under the mouse, so a double click counts as one click.
 */
export function ErrorNotice({
  error,
  onRetry,
  action = solutionFor(error.code, error.message),
  compact,
  className,
}: ErrorNoticeProps) {
  return (
    <div
      role="alert"
      className={cn(
        "flex gap-3 rounded-lg border border-danger/30 bg-danger/8 text-left",
        compact ? "p-3" : "p-4",
        className,
      )}
    >
      <CircleAlert className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden />
      <div className="min-w-0 flex-1">
        <p className="wrap-anywhere select-text font-medium">{fromBackend(error.message)}</p>
        {error.hint && <p className="wrap-anywhere mt-0.5 select-text text-ink-2">{fromBackend(error.hint)}</p>}
        {(onRetry || action) && (
          <div className="mt-3 flex flex-wrap gap-2">
            {onRetry && (
              <Button size="sm" icon={RotateCw} onClick={onFirstClick(onRetry)}>
                {t("Try again")}
              </Button>
            )}
            {action && (
              <Button size="sm" onClick={onFirstClick(action.onClick)}>
                {action.label}
              </Button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
