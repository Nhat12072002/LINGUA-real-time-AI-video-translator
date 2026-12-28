import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { SetupNeed } from "@/components/providers/setup-need";
import { TooltipProvider } from "@/components/ui/tooltip";
import { ModelDownload } from "@/components/voices/model-download";
import { testModel } from "@/components/voices/testVoice";
import { disconnect } from "@/stores/start";
import { readySetup, startApp } from "@/test/app";
import type { DownloadState } from "@/types";
import { DownloadPanel } from "./download-panel";
import { LocalModels } from "./local-models";
import { SpeedOffer } from "./speed-offer";

afterEach(disconnect);

const { translation } = readySetup();

// In all these places the button that cancels appears where the button for the download was, and the other way round.
it.each([
  ["in the setup", <DownloadPanel modelIds={["a"]} />],
  ["of a missing service", <SetupNeed state={{ ...translation, ready: false, missingModels: ["a"] }} />],
  ["of a language", <LocalModels />],
  ["that makes LINGUA faster", <SpeedOffer />],
  ["in a list of voices", <ModelDownload modelId="a" compact />],
])("takes a double click on a download %s for one click", async (_, ui) => {
  const backend = await startApp({
    commands: {
      list_local_models: () => [testModel("a", { kind: "quick_translation" })],
      list_voices: () => [],
      setup_status: () => ({ ...readySetup(), translation: { ...translation, optionalModels: ["a"] } }),
      download_models: () => null,
      cancel_download: () => null,
    },
  });
  render(ui, { wrapper: TooltipProvider });
  const report = (state: DownloadState) =>
    act(() =>
      backend.emit({
        type: "download",
        progress: { modelId: "a", state, downloadedBytes: 0, totalBytes: 64, bytesPerSecond: 0, error: null },
      }),
    );
  const press = async (name: RegExp, detail: number) => {
    const button = await screen.findByRole("button", { name });
    await act(async () => fireEvent.click(button, { detail }));
  };

  await press(/^Download/, 1);
  await report("queued");
  await press(/cancel/i, 2);
  expect(backend.argsOf("cancel_download")).toEqual([]);

  await press(/cancel/i, 1);
  expect(backend.argsOf("cancel_download")).toEqual([{ id: "a" }]);
  await report("cancelled");
  await press(/^Download/, 2);
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a"] }]);
});
