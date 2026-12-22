import { type DependencyList, useCallback, useEffect, useRef, useState } from "react";
import { toAppError } from "@/lib/ipc";
import type { AppError } from "@/types";

export interface AsyncData<T> {
  /** The last result. It stays during `reload`, and it is `undefined` before the first one. */
  data: T | undefined;
  error: AppError | null;
  loading: boolean;
  reload: () => void;
  /** Takes over a change that is already saved, without asking the backend again. */
  setData: (change: T | ((data: T | undefined) => T | undefined)) => void;
}

interface State<T> {
  data: T | undefined;
  error: AppError | null;
  loading: boolean;
}

/**
 * Loads data when the component appears and whenever `deps` change:
 * `const { data, error, loading, reload } = useAsync(() => ipc.getSession(id), [id])`.
 * New `deps` start without data, so the result of another id is never shown. With `keepData` the
 * old result stays until the new one is there, which is better for a search field.
 * An answer that arrives after a newer request, or after the component is gone, is ignored.
 */
export function useAsync<T>(load: () => Promise<T>, deps: DependencyList, { keepData = false } = {}): AsyncData<T> {
  const [state, setState] = useState<State<T>>({ data: undefined, error: null, loading: true });
  const request = useRef(0);
  const latest = useRef(load);
  latest.current = load;

  const run = useCallback(() => {
    request.current += 1;
    const id = request.current;
    setState((old) => ({ ...old, loading: true }));
    latest.current().then(
      (data) => id === request.current && setState({ data, error: null, loading: false }),
      (error: unknown) =>
        id === request.current && setState((old) => ({ ...old, error: toAppError(error), loading: false })),
    );
  }, []);

  useEffect(() => {
    if (!keepData) setState({ data: undefined, error: null, loading: true });
    run();
    return () => {
      request.current += 1;
    };
  }, [run, keepData, ...deps]);

  const setData = useCallback<AsyncData<T>["setData"]>((change) => {
    setState((old) => ({ ...old, data: change instanceof Function ? change(old.data) : change }));
  }, []);

  return { ...state, reload: run, setData };
}
