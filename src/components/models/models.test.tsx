import { act, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { testConnection, testVoice } from "@/components/voices/testVoice";
import { disconnect } from "@/stores/start";
import { useVoices } from "@/stores/voices";
import { readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Bootstrap, DownloadProgress, LatencyMode, LocalModel } from "@/types";
import { describeDownload } from "./describe";
import { DownloadPanel } from "./download-panel";
import { LocalModels } from "./local-models";
import { decline } from "./declined";
import { SpeedOffer } from "./speed-offer";

afterEach(disconnect);
afterEach(() => decline(["words", "quick-vi", "quick-ja", "s"], true));

const model = (id: string, kind: LocalModel["kind"], change: Partial<LocalModel> = {}): LocalModel => ({
  id,
  kind,
  name: `Model ${id}`,
  description: "",
  languages: ["en", "vi"],
  detectsLanguage: false,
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

const pack = (language: string, change: Partial<LocalModel> = {}) =>
  model(`quick-${language}`, "quick_translation", {
    name: `Quick ${language} translation`,
    languages: [language, "en"],
    downloadBytes: 40_000_000,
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

/**
 * The list changes like in the real backend: a finished download is installed, a deleted model is not.
 * Every voice model has one voice. `extras` are models that LINGUA works without.
 */
async function open(ui: React.ReactNode, first: LocalModel[], extras: string[] = [], state?: Partial<Bootstrap>) {
  let models = first;
  const install = (id: string, installed: boolean) =>
    (models = models.map((entry) => (entry.id === id ? { ...entry, installed } : entry)));
  const backend = await startApp({
    state,
    commands: {
      list_local_models: () => models,
      list_voices: () =>
        models
          .filter(({ kind }) => kind === "voice")
          .map(({ id, installed }) => testVoice("local", id, { modelId: id, installed })),
      download_models: () => null,
      cancel_download: () => null,
      delete_model: ({ id }) => install(String(id), false),
      setup_status: () => {
        const setup = readySetup();
        const missing = extras.filter((id) => !models.some((entry) => entry.id === id && entry.installed));
        return { ...setup, recognition: { ...setup.recognition, optionalModels: missing } };
      },
    },
  });
  const view = render(ui, { wrapper: TooltipProvider });
  await waitFor(() => expect(backend.argsOf("list_local_models").length).toBeGreaterThan(0));
  await act(() => new Promise((done) => setTimeout(done)));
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
  expect(screen.getByText("1 model installed, 500 MB on your disk")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Download Model a" })).not.toBeInTheDocument();
});

it("says why a download failed and tries it again", async () => {
  const { backend, report } = await open(<LocalModels />, [model("a", "voice")]);
  await report(progress("a", "failed", 0.7));
  expect(screen.getByRole("alert")).toHaveTextContent("The file is damaged.Download it again.");
  await userEvent.click(button("Try again"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a"] }]);
});

it("removes what failed downloads have left, and then offers them again", async () => {
  const { backend, report } = await open(<LocalModels />, [model("a", "voice"), pack("vi"), pack("fr")]);
  const removeFrom = (alert: HTMLElement) => userEvent.click(within(alert).getByRole("button", { name: "Remove" }));
  await report(progress("a", "failed", 0.7));
  await removeFrom(screen.getByRole("alert"));
  expect(await screen.findByRole("button", { name: "Download Model a" })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();

  // Several packs fail for the same reason, so each notice says which one it means.
  await report(progress("quick-vi", "failed"));
  await report(progress("quick-fr", "failed"));
  const [first, second] = screen.getAllByRole("alert");
  expect(first).toHaveTextContent("Quick vi translation: The file is damaged.");
  await removeFrom(second!);
  await waitFor(() => expect(screen.getAllByRole("alert")).toEqual([first]));
  expect(backend.argsOf("delete_model")).toEqual([{ id: "a" }, { id: "quick-fr" }]);
});

it("removes only one failed download with a double click", async () => {
  const { backend, report } = await open(<LocalModels />, [pack("vi"), pack("fr")]);
  await report(progress("quick-vi", "failed"));
  await report(progress("quick-fr", "failed"));
  const [first, second] = screen.getAllByRole("alert");
  const press = (alert: HTMLElement, detail: number) =>
    act(async () => fireEvent.click(within(alert).getByRole("button", { name: "Remove" }), { detail }));
  await press(first!, 1);
  await waitFor(() => expect(screen.getAllByRole("alert")).toEqual([second]));
  // The second notice is now where the first one was.
  await press(second!, 2);
  expect(backend.argsOf("delete_model")).toEqual([{ id: "quick-vi" }]);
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

const here = { installed: true };
const german = pack("de", here);
const vietnamese = pack("vi", here);
const large = model("t", "translation", here);
const words = model("w", "instant_text", here);
const [first, second] = [model("a", "recognition", here), model("b", "recognition", here)];
const thai = model("c", "recognition", { ...here, languages: ["th"] });
const STOPS = "until you download a model again or choose another provider.";
const OTHER_LANGUAGES = "LINGUA does not use it for the languages that you have chosen.";
const PREVIEW_OFF = "LINGUA does not use it right now, because the live preview is off.";
const TRANSLATION_OFF = "LINGUA does not use it right now, because the translated subtitles and the voice are off.";

interface Situation {
  /** The first one is deleted. */
  have: LocalModel[];
  chosen?: string;
  provider?: string;
  spoken?: string;
  target?: string;
  livePreview?: boolean;
  mode?: LatencyMode;
  translated?: boolean;
}

it.each<[string, Situation, string]>([
  ["another model takes over", { have: [first, second], chosen: "a" }, "LINGUA then recognises speech with Model b"],
  ["the others do not know the language", { have: [thai, first, second], spoken: "th" }, `LINGUA uses it for speech recognition, and no other model on this computer knows Thai. LINGUA cannot listen ${STOPS}`],
  ["it does not know the language itself", { have: [first, thai], spoken: "th" }, OTHER_LANGUAGES],
  ["another model was chosen", { have: [first, second], chosen: "b" }, "LINGUA does not use it right now, because you have chosen Model b."],
  ["a provider listens", { have: [first], provider: "cloud" }, "LINGUA does not use it right now, because you have chosen OpenAI."],
  ["a provider listens, so nothing is written along", { have: [words], provider: "cloud" }, "LINGUA does not use it right now, because you have chosen OpenAI."],
  ["the user wants nothing to be written along", { have: [words], livePreview: false }, PREVIEW_OFF],
  ["it cannot write the language along", { have: [words], spoken: "th" }, OTHER_LANGUAGES],
  ["the packs go on translating", { have: [large, german, vietnamese], spoken: "de" }, "LINGUA then translates with the quick translation."],
  ["the packs do not know the language", { have: [large, vietnamese], spoken: "ja" }, `Translation stops ${STOPS}`],
  ["only the packs were wanted", { have: [large, vietnamese], chosen: "quick" }, "LINGUA does not use it right now, because you have chosen the quick translation."],
  ["the large model takes over", { have: [vietnamese, large], chosen: "quick" }, "All lines then wait for Model t, so their subtitles come later."],
  ["the large model takes over one language", { have: [german, vietnamese, large] }, "Lines in German then wait for Model t, so their subtitles come later."],
  ["nothing else translates", { have: [vietnamese, german] }, `Translation stops ${STOPS}`],
  ["the other packs go on", { have: [german, vietnamese] }, "Lines in German can then no longer be translated on this computer."],
  ["the large model may not help", { have: [german, vietnamese, large], chosen: "quick" }, "Lines in German can then no longer be translated, because you have chosen the quick translation."],
  ["a provider translates", { have: [german, vietnamese], provider: "cloud" }, "Lines in German then wait for OpenAI, so their subtitles come later."],
  ["a provider translates, and nothing is shown before", { have: [german, vietnamese], provider: "cloud", livePreview: false }, PREVIEW_OFF],
  ["the large model was chosen, and nothing is shown before", { have: [german, vietnamese, large], chosen: "t", livePreview: false }, PREVIEW_OFF],
  ["the large model writes every line, and nothing is shown before", { have: [german, vietnamese, large], mode: "accuracy", livePreview: false }, PREVIEW_OFF],
  ["the packs write finished lines, but nothing before", { have: [german, vietnamese, large], livePreview: false }, "Lines in German then wait for Model t"],
  ["only the original is shown, and the large model has no work", { have: [large], translated: false }, TRANSLATION_OFF],
  ["only the original is shown, and the packs have no work", { have: [german, vietnamese], translated: false }, TRANSLATION_OFF],
  ["the pack is for another language", { have: [german, vietnamese, large], spoken: "en" }, OTHER_LANGUAGES],
  ["the pack needs another one that is missing", { have: [german, large], spoken: "de" }, OTHER_LANGUAGES],
  ["the pack is for the other script of Chinese", { have: [pack("zh-Hant", here), pack("zh-Hans", here)], target: "zh-Hans" }, OTHER_LANGUAGES],
])("says before a model is deleted what follows when %s", async (_, situation, says) => {
  const { have, chosen = null, provider = "local", spoken = null, target = "vi" } = situation;
  const { livePreview = true, mode = "balanced", translated = true } = situation;
  const settings = defaultSettings();
  settings.features.translatedSubtitles = translated;
  const service = { connectionId: provider, model: chosen };
  Object.assign(settings.recognition, { service, livePreview, latencyMode: mode, sourceLanguage: spoken });
  Object.assign(settings.translation, { service, targetLanguage: target });
  const connections = [testConnection("local", "local"), testConnection("cloud", "open_ai", { name: "OpenAI" })];
  await open(<LocalModels />, have, [], { settings, connections });
  await userEvent.click(button(`Delete ${have[0]!.name}`));
  expect(screen.getByRole("alertdialog")).toHaveTextContent(says);
});

it("offers the voices of a deleted model for download again", async () => {
  await open(<LocalModels />, [model("a", "voice", { installed: true }), model("b", "voice", { installed: true })]);
  const { result } = renderHook(useVoices);
  const ready = () => result.current.voices?.filter((voice) => voice.installed).map((voice) => voice.voiceId);
  await waitFor(() => expect(ready()).toEqual(["a", "b"]));
  await userEvent.click(button("Delete Model a"));
  await userEvent.click(button("Delete model"));
  await waitFor(() => expect(ready()).toEqual(["b"]));
});

it.each([
  { spoken: "th", target: "vi", warnings: 1 },
  { spoken: "en", target: "th", warnings: 0 },
])("judges a model that writes along by the spoken language, from $spoken into $target", async ({ spoken, target, warnings }) => {
  const settings = defaultSettings();
  settings.recognition.sourceLanguage = spoken;
  settings.translation.targetLanguage = target;
  await open(<LocalModels />, [model("words", "instant_text")], [], { settings });
  expect(screen.queryAllByText("Does not know Thai")).toHaveLength(warnings);
});

it("downloads all missing models with one click and remembers the finished ones", async () => {
  const models = [model("a", "recognition"), model("t", "translation"), model("v", "voice")];
  const { backend, report, rerender } = await open(<DownloadPanel modelIds={["a", "t"]} />, models);
  expect(screen.getByRole("heading")).toHaveTextContent("LINGUA needs 2 models, 1.0 GB");
  await userEvent.click(button("Download 1.0 GB"));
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

it("lets the user leave out what LINGUA works without, and remembers that", async () => {
  const models = [model("a", "recognition"), model("words", "instant_text"), model("s", "speaker_identification")];
  const panel = <DownloadPanel modelIds={["a"]} optionalIds={["words", "s"]} />;
  const { backend, report, unmount } = await open(panel, models);
  // The size of what is needed stands apart from the size of the whole download.
  expect(screen.getByRole("heading")).toHaveTextContent("LINGUA needs 1 model, 500 MB");
  expect(button("Download 1.5 GB")).toBeInTheDocument();
  expect(screen.getByText("Extras. LINGUA works without them.")).toBeInTheDocument();
  const words = screen.getByRole("checkbox", { name: "Shows words while they are spoken: Model words" });
  expect(words).toBeChecked();
  await userEvent.click(words);
  await userEvent.click(button("Download 1.0 GB"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["a", "s"] }]);

  await report(progress("a", "downloading", 0.5));
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  await report(progress("a", "installed", 1));
  await report(progress("s", "installed", 1));
  expect(screen.getByRole("heading")).toHaveTextContent("All models are ready");
  unmount();

  render(<DownloadPanel modelIds={[]} optionalIds={["words"]} />, { wrapper: TooltipProvider });
  expect(screen.getByRole("heading")).toHaveTextContent("Extras for LINGUA");
  expect(screen.getByRole("checkbox", { name: /Model words/ })).not.toBeChecked();
  expect(button("Download")).toBeDisabled();
});

it("forgets a model that is not wanted any more, but not one that is loading", async () => {
  const models = [model("a", "recognition"), model("b", "recognition"), model("c", "recognition")];
  const { report, rerender } = await open(<DownloadPanel modelIds={["a", "b"]} />, models);
  await report(progress("a", "downloading", 0.5));
  await report(progress("b", "failed"));
  rerender(<DownloadPanel modelIds={["c"]} />);
  expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
    "Speech recognitionModel a50%",
    "Speech recognitionModel c500 MB",
  ]);
});

it("lists the quick packs by language, and the ones for the chosen languages first", async () => {
  const { backend, report } = await open(<LocalModels />, [
    model("t", "translation", { installed: true }),
    pack("fr"),
    pack("de", { installed: true }),
    pack("vi"),
  ]);
  const list = screen.getByRole("region", { name: "Quick translation" });
  const names = () => within(list).getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
  expect(names()).toEqual(["Vietnamese", "French", "German"]);
  await userEvent.click(button("Download Quick vi translation"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["quick-vi"] }]);
  await report({ ...progress("quick-vi", "downloading", 0.4), totalBytes: 400_000_000 });
  expect(within(list).getByText("50%")).toBeInTheDocument();
  await userEvent.click(button("Cancel the download of Quick vi translation"));
  expect(backend.argsOf("cancel_download")).toEqual([{ id: "quick-vi" }]);
  await report(progress("quick-vi", "failed"));
  expect(within(list).getByRole("alert")).toHaveTextContent("The file is damaged.");
});

it("offers with one click what makes LINGUA faster, and says when it is there", async () => {
  const models = [model("words", "instant_text"), pack("vi"), pack("ja"), model("s", "speaker_identification")];
  const { backend, report } = await open(<SpeedOffer />, models, models.map(({ id }) => id));
  expect(screen.getByRole("region")).toHaveTextContent("LINGUA can be faster. Two helpers write and translate");
  await userEvent.click(button("Download 580 MB"));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["words", "quick-vi", "quick-ja"] }]);
  await report(progress("words", "installed", 1));
  await report(progress("quick-vi", "installed", 1));
  await report({ ...progress("quick-ja", "downloading"), downloadedBytes: 20_000_000 });
  expect(screen.getByText(/^560 MB of 580 MB/)).toBeInTheDocument();
  await report(progress("quick-ja", "installed", 1));
  expect(screen.getByRole("region")).toHaveTextContent("LINGUA is faster now.");
});

it("offers a voice that speaks at once", async () => {
  await open(<SpeedOffer />, [model("v", "voice")], ["v"]);
  expect(screen.getByRole("region")).toHaveTextContent("LINGUA can be faster. A small voice speaks the translation nearly");
});

it("does not offer the same again after a no", async () => {
  const { unmount } = await open(<SpeedOffer />, [pack("vi")], ["quick-vi"]);
  await userEvent.click(button("No, thanks"));
  expect(screen.queryByRole("region")).not.toBeInTheDocument();
  unmount();
  render(<SpeedOffer />, { wrapper: TooltipProvider });
  expect(screen.queryByRole("region")).not.toBeInTheDocument();
});

it("promises no time while the speed is unknown", () => {
  expect(describeDownload(progress("a", "queued"))).toBe("Waiting to start");
  expect(describeDownload({ ...progress("a", "downloading", 0.5), bytesPerSecond: 0 })).toBe("250 MB of 500 MB");
  expect(describeDownload(progress("a", "verifying", 1))).toBe("Checking the files");
});

it("shows the rules of a voice before its download, and only for models that have some", async () => {
  const voice = model("v", "voice", { license: "OpenRAIL-M", licenseUrl: "https://example.com/rules" });
  const { backend, report } = await open(<DownloadPanel modelIds={["a", "v"]} />, [model("a", "recognition"), voice]);
  expect(screen.getByText(/With the download of Model v you accept/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("link", { name: "rules of use" }));
  expect(backend.argsOf("open_url")).toEqual([{ url: "https://example.com/rules" }]);
  await report(progress("v", "installed", 1));
  expect(screen.queryByText(/you accept/)).not.toBeInTheDocument();
});
