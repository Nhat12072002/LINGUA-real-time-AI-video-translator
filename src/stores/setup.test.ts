import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { readySetup, startApp } from "@/test/app";
import { appError } from "@/test/backend";
import { updateSection } from "./settings";
import { useSetup } from "./setup";
import { disconnect } from "./start";

afterEach(disconnect);

function withoutVoice() {
  const setup = readySetup();
  setup.speech = {
    ...setup.speech,
    ready: false,
    problem: appError("model_not_installed", "The voices are not installed."),
    missingModels: ["supertonic-3"],
  };
  return setup;
}

it("asks only for what the current mode needs", async () => {
  await startApp({ commands: { setup_status: withoutVoice } });
  const { result } = renderHook(useSetup);
  await vi.waitFor(() => expect(result.current.status).not.toBeNull());
  expect(result.current).toMatchObject({ ready: true, missing: [] });
  await act(() => updateSection("features", { voice: true }));
  expect(result.current).toMatchObject({ ready: false, missingModels: ["supertonic-3"] });
  expect(result.current.missing.map((service) => service.service)).toEqual(["speech"]);
});

it("checks again when a download has finished and when a provider changes", async () => {
  const backend = await startApp();
  const checks = () => backend.argsOf("setup_status").length;
  await vi.waitFor(() => expect(checks()).toBe(1));
  const progress = { modelId: "m", downloadedBytes: 2, totalBytes: 2, bytesPerSecond: 0, error: null };
  await backend.emit({ type: "download", progress: { ...progress, state: "verifying" } });
  await backend.emit({ type: "download", progress: { ...progress, state: "installed" } });
  await vi.waitFor(() => expect(checks()).toBe(2));
  await updateSection("recognition", { service: { connectionId: "windows", model: null } });
  await vi.waitFor(() => expect(checks()).toBe(3));
});

it("keeps the reason when the check itself fails", async () => {
  await startApp({
    commands: {
      setup_status: () => {
        throw appError("database", "The database is locked.");
      },
    },
  });
  const { result } = renderHook(useSetup);
  await vi.waitFor(() => expect(result.current.error).toMatchObject({ code: "database" }));
  expect(result.current.ready).toBe(false);
});
