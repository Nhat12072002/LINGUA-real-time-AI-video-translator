import { Component, type ReactNode } from "react";
import { ErrorNotice } from "@/components/ui/error-notice";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { toAppError } from "@/lib/ipc";
import type { AppError } from "@/types";

interface Props {
  /** A new value gives the page another chance, for example after a click in the sidebar. */
  resetKey: string;
  children: ReactNode;
}

interface State {
  error: AppError | null;
  resetKey: string;
}

/** Keeps the shell alive when a page fails. The session goes on, because it runs in the backend. */
export class PageBoundary extends Component<Props, State> {
  override state: State = { error: null, resetKey: this.props.resetKey };

  static getDerivedStateFromError(error: unknown): Partial<State> {
    const known = toAppError(error);
    return { error: { ...known, hint: known.hint ?? t("Reload the page. A running session is not affected.") } };
  }

  static getDerivedStateFromProps({ resetKey }: Props, state: State): Partial<State> | null {
    return resetKey === state.resetKey ? null : { error: null, resetKey };
  }

  override render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="flex h-full items-center justify-center p-8">
        <ErrorNotice
          error={{ ...error, message: t("This page has a problem. {problem}", { problem: fromBackend(error.message) }) }}
          action={{ label: t("Reload page"), onClick: () => window.location.reload() }}
          className="max-w-md"
        />
      </div>
    );
  }
}
