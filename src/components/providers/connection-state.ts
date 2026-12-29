import type { Tone } from "@/components/ui/badge";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import type { Connection, ConnectionTest } from "@/types";
import { errorText } from "./connection-form";

export interface StateWords {
  tone: Tone;
  label: string;
  /** The reason, or what the last test has found. */
  detail: string | null;
}

/** The state of a connection in words. `result` is the answer to a test that has just finished. */
export function describeState({ status, statusMessage }: Connection, result: ConnectionTest | null = null): StateWords {
  if (result) {
    if (result.ok) return { tone: "success", label: t("Ready"), detail: fromBackend(result.message) };
    const problem = result.error ?? { message: result.message, hint: null };
    return { tone: "danger", label: t("Failed"), detail: errorText(problem) };
  }
  const detail = fromBackend(statusMessage);
  switch (status) {
    case "ready":
      return { tone: "success", label: t("Ready"), detail };
    case "needs_setup":
      return {
        tone: "warning",
        label: t("Needs setup"),
        detail: detail ?? t("Something is missing. Open it to see what."),
      };
    case "failed":
      return { tone: "danger", label: t("Failed"), detail };
    case "unknown":
      return { tone: "neutral", label: t("Not tested"), detail };
  }
}
