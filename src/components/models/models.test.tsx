import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { appError } from "@/test/backend";
import type { DownloadProgress, LocalModel } from "@/types";
import { describeDownload } from "./describe";
import { DownloadPanel } from "./download-panel";
import { LocalModels } from "./local-models";

afterEach(disconnect);

const model = (id: string, kind: LocalModel["kind"], change: Partial<LocalModel> = {}): LocalModel => ({
  id,
  kind,
  name: `Model ${id}`,
  description: "",
  languages: ["en", "vi"],
  downloadBytes: 500_000_000,
  license: "MIT",
  licenseUrl: null,
  sourceUrl: "https://example.com/model",
  speed: 4,
  quality: 3,
  recommended: false,
  installed: false,
  ...change,
});

const progress = (modelId: string, state: DownloadProgress["state"], part = 0): DownloadProgress => ({
  modelId,
  state,
  downloadedBytes: 500_000_000 * part,
  totalBytes: 500_000_000,
  bytesPerSecond: state === "downloading" ? 5_000_000 : 0,
  error: state === "failed" ? appError("checksum_mismatch", "The file is damaged.", "Download it again.") : null,
});

/** The list changes like in the real backend: a finished download is installed, a deleted model is not. */
async function open(ui: React.ReactNode, first: LocalModel[]) {
  let models = first;
  const install = (id: string, installed: boolean) =>
    (models = models.map((entry) => (entry.id === id ? { ...entry, installed } : entry)));
  const backend = await startApp({
    commands: {
      list_local_models: () => models,
      download_models: () => null,
      cancel_download: () => null,
      delete_model: ({ id }) => install(String(id), false),
    },
  });
  const view = render(ui, { wrapper: TooltipProvider });
  await waitFor(() => expect(screen.getAllByText(/^Model /).length).toBeGreaterThan(0));
  const report = (download: DownloadProgress) =>
    act(async () => {
      if (download.state === "installed") install(download.modelId, true);
      await backend.emit({ type: "download", progress: download });
    });
  return { ...view, backend, report };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });

it("downloads a model, shows how far it is and then calls it installed", async () => {
  const { backend, report } = await open(<LocalModels />, [model("a", "recognition")]);
  expect(screen.getByText("No model is installed yet")).toBeInTheDocument();
  await userEvent.click(button("Download Model a"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a"] }]);

  await report(progress("a", "downloading", 0.4));
  expect(screen.getByText("200 MB of 500 MB · 5.0 MB/s · About 1 min left")).toBeInTheDocument();
  await userEvent.click(button(/^Cancel the download of Model a/));
  expect(backend.argsOf("cancel_download")).toEqual([{ id: "a" }]);

  await report(progress("a", "installed", 1));
  expect(screen.getByText("Installed")).toBeInTheDocument();
  expect(screen.getByText("1 of 1 models installed, 500 MB on your disk")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Download Model a" })).not.toBeInTheDocument();
});

it("says why a download failed and tries it again", async () => {
  const { backend, report } = await open(<LocalModels />, [model("a", "voice")]);
  await report(progress("a", "failed", 0.7));
  expect(screen.getByRole("alert")).toHaveTextContent("The file is damaged.Download it again.");
  await userEvent.click(button("Try again"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a"] }]);
});

it("names what stops before a model is deleted, and checks the setup again afterwards", async () => {
  const installed = { installed: true };
  const { backend } = await open(<LocalModels />, [
    model("a", "recognition", installed),
    model("b", "recognition", installed),
    model("t", "translation", installed),
  ]);
  await userEvent.click(button("Delete Model a"));
  expect(screen.getByRole("alertdialog")).toHaveTextContent("LINGUA then recognises speech with Model b");
  await userEvent.click(button("Cancel"));

  await userEvent.click(button("Delete Model t"));
  const dialog = screen.getByRole("alertdialog", { name: "Delete Model t?" });
  expect(dialog).toHaveTextContent("Translation stops until you download a model again or choose another provider.");
  expect(dialog).toHaveTextContent("This frees 500 MB.");
  const checks = backend.argsOf("setup_status").length;
  await userEvent.click(within(dialog).getByRole("button", { name: "Delete model" }));
  expect(await screen.findByRole("button", { name: "Download Model t" })).toBeInTheDocument();
  expect(backend.argsOf("delete_model")).toEqual([{ id: "t" }]);
  await waitFor(() => expect(backend.argsOf("setup_status").length).toBeGreaterThan(checks));
});

it("downloads all missing models with one click and remembers the finished ones", async () => {
  const models = [model("a", "recognition"), model("t", "translation"), model("v", "voice")];
  const { backend, report, rerender } = await open(<DownloadPanel modelIds={["a", "t"]} />, models);
  expect(screen.getByRole("heading")).toHaveTextContent("LINGUA needs 2 models, 1.0 GB");
  await userEvent.click(button("Download"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a", "t"] }]);

  await report(progress("a", "installed", 1));
  await report(progress("t", "downloading", 0.5));
  // The setup does not name a finished model any more.
  rerender(<DownloadPanel modelIds={["t"]} />);
  expect(screen.getByRole("heading")).toHaveTextContent("Downloading 2 models");
  expect(screen.getByText(/^750 MB of 1.0 GB/)).toBeInTheDocument();
  await userEvent.click(button("Cancel download"));
  expect(backend.argsOf("cancel_download")).toEqual([{ id: "t" }]);

  await report(progress("t", "installed", 1));
  expect(screen.getByRole("heading")).toHaveTextContent("All models are ready");
});

it("promises no time while the speed is unknown", () => {
  expect(describeDownload(progress("a", "queued"))).toBe("Waiting to start");
  expect(describeDownload({ ...progress("a", "downloading", 0.5), bytesPerSecond: 0 })).toBe("250 MB of 500 MB");
  expect(describeDownload(progress("a", "verifying", 1))).toBe("Checking the files");
});
