import type { Tone } from "@/components/ui/badge";
import type { Connection, ConnectionTest } from "@/types";

export interface StateWords {
  tone: Tone;
  label: string;
  /** The reason, or what the last test has found. */
  detail: string | null;
}

/** The state of a connection in words. `result` is the answer to a test that has just finished. */
export function describeState({ status, statusMessage }: Connection, result: ConnectionTest | null = null): StateWords {
  if (result) {
    if (result.ok) return { tone: "success", label: "Ready", detail: result.message };
    const { message, hint } = result.error ?? { message: result.message, hint: null };
    return { tone: "danger", label: "Failed", detail: hint ? `${message} ${hint}` : message };
  }
  switch (status) {
    case "ready":
      return { tone: "success", label: "Ready", detail: statusMessage };
    case "needs_setup":
      return { tone: "warning", label: "Needs setup", detail: statusMessage ?? "Something is missing. Open it to see what." };
    case "failed":
      return { tone: "danger", label: "Failed", detail: statusMessage };
    case "unknown":
      return { tone: "neutral", label: "Not tested", detail: statusMessage };
  }
}
