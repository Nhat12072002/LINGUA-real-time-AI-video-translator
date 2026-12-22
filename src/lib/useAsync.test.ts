import { act, renderHook, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { appError } from "@/test/backend";
import { useAsync } from "./useAsync";

it("ignores the answer of an earlier request", async () => {
  const answers = new Map<string, (value: string) => void>();
  const load = (id: string) => new Promise<string>((resolve) => answers.set(id, resolve));
  const { result, rerender } = renderHook(({ id }) => useAsync(() => load(id), [id]), { initialProps: { id: "a" } });
  rerender({ id: "b" });
  await act(async () => {
    answers.get("b")?.("second");
    answers.get("a")?.("first");
  });
  expect(result.current).toMatchObject({ data: "second", loading: false });
});

it("never shows the data of another id, unless asked to keep it", async () => {
  const never = new Promise<string>(() => {});
  const load = (id: string) => (id === "a" ? Promise.resolve("first") : never);
  const strict = renderHook(({ id }) => useAsync(() => load(id), [id]), { initialProps: { id: "a" } });
  const kept = renderHook(({ id }) => useAsync(() => load(id), [id], { keepData: true }), {
    initialProps: { id: "a" },
  });
  await waitFor(() => expect([strict, kept].map((hook) => hook.result.current.data)).toEqual(["first", "first"]));
  strict.rerender({ id: "b" });
  kept.rerender({ id: "b" });
  expect(strict.result.current).toMatchObject({ data: undefined, loading: true });
  expect(kept.result.current).toMatchObject({ data: "first", loading: true });
});

it("reports an error and recovers with reload", async () => {
  let broken = true;
  const load = async () => {
    if (broken) throw appError("database", "The list could not be read.");
    return ["entry"];
  };
  const { result } = renderHook(() => useAsync(load, []));
  await waitFor(() => expect(result.current.error).toMatchObject({ code: "database" }));
  broken = false;
  act(() => result.current.reload());
  await waitFor(() => expect(result.current).toMatchObject({ data: ["entry"], error: null, loading: false }));
  act(() => result.current.setData((list) => list && [...list, "new"]));
  expect(result.current.data).toEqual(["entry", "new"]);
});
