import { useRef, useState } from "react";
import { ipc, toAppError } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { getBackend } from "@/stores/backend";
import type { AppError, Connection, ConnectionTest, ProviderDescriptor } from "@/types";
import {
  type Draft,
  type DraftErrors,
  type DraftField,
  draftOf,
  errorText,
  fieldOf,
  newDraft,
  type StoredKey,
  storedKey,
  toInput,
  validate,
} from "./connection-form";

export interface ConnectionForm {
  draft: Draft;
  /** What the backend knows, `null` for a new connection. */
  saved: Connection | null;
  /** Address, region or key differ from what is saved. */
  accessChanged: boolean;
  storedKey: StoredKey;
  errors: DraftErrors;
  /** An error that belongs to no field. */
  problem: AppError | null;
  test: ConnectionTest | null;
  busy: "testing" | "saving" | null;
  change: (change: Partial<Draft>) => void;
  runTest: () => Promise<void>;
  save: () => Promise<Connection | null>;
}

const TESTED: readonly (keyof Draft)[] = ["apiKey", "removesKey", "endpoint", "region", "timeoutMs", "maxRetries"];

/** Another field can solve the problem of a field: an own address needs no region, and the stored key fits one server. */
const SOLVED_BY: Partial<Record<string, keyof Draft>> = { region: "endpoint", endpoint: "region", apiKey: "endpoint" };

export function useConnectionForm(provider: ProviderDescriptor, connection: Connection | null): ConnectionForm {
  const [saved, setSaved] = useState(connection);
  const [draft, setDraft] = useState(() =>
    connection ? draftOf(connection) : newDraft(provider, getBackend().connections),
  );
  const [errors, setErrors] = useState<DraftErrors>({});
  const [problem, setProblem] = useState<AppError | null>(null);
  const [test, setTest] = useState<ConnectionTest | null>(null);
  const [busy, setBusy] = useState<ConnectionForm["busy"]>(null);
  /** The answer to a test counts only while the form is still the same. */
  const version = useRef(0);

  const keyState = storedKey(draft, saved, provider);
  const accessChanged =
    draft.apiKey.trim() !== "" ||
    draft.removesKey ||
    draft.endpoint.trim() !== (saved?.endpoint ?? "") ||
    draft.region.trim() !== (saved?.region ?? "");

  const change = (next: Partial<Draft>) => {
    setDraft((old) => ({ ...old, ...next }));
    setProblem(null);
    const outdated = (field: string) => field in next || (SOLVED_BY[field] ?? field) in next;
    setErrors((old) => Object.fromEntries(Object.entries(old).filter(([field]) => !outdated(field))));
    if (!TESTED.some((field) => field in next)) return;
    version.current += 1;
    setTest(null);
    setBusy((old) => (old === "testing" ? null : old));
  };

  const place = (error: AppError): DraftField | null => {
    const field = fieldOf(error, draft, provider);
    if (field) setErrors({ [field]: errorText(error) });
    return field;
  };

  const check = (): boolean => {
    const found = validate(draft, provider, keyState === "kept");
    setErrors(found);
    setProblem(null);
    return Object.keys(found).length === 0;
  };

  const runTest = async () => {
    if (!check()) return;
    version.current += 1;
    const run = version.current;
    setBusy("testing");
    setTest(null);
    const answer = await ipc
      .testConnection(toInput(draft))
      .catch((error: unknown): ConnectionTest => {
        const known = toAppError(error);
        return { ok: false, latencyMs: 0, message: known.message, error: known };
      });
    if (run !== version.current) return;
    setBusy(null);
    setTest(answer);
    if (answer.error) place(answer.error);
  };

  const save = async (): Promise<Connection | null> => {
    if (!check()) return null;
    version.current += 1;
    setBusy("saving");
    try {
      const next = await ipc.saveConnection(toInput(draft));
      // The key has done its duty and must not stay in the window.
      setDraft(draftOf(next));
      setSaved(next);
      // With an id the backend remembers the result, so every list shows the real state soon.
      void ipc.testConnection(toInput(draftOf(next))).catch(showError);
      return next;
    } catch (error) {
      const known = toAppError(error);
      if (!place(known)) setProblem(known);
      return null;
    } finally {
      setBusy(null);
    }
  };

  return { draft, saved, accessChanged, storedKey: keyState, errors, problem, test, busy, change, runTest, save };
}
