import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { routerStore } from "@/stores/router";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { readySetup, startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Capabilities, Connection, LocalModel, ProviderDescriptor, ProviderKind, Settings } from "@/types";
import { LatencyModeSetting, LivePreviewSetting, VoiceSensitivitySetting } from "./recognition";
import { ContextLinesSetting, TranslationStyleSetting } from "./translation";

afterEach(disconnect);

const NOTHING: Capabilities = {
  streaming: false,
  languageDetection: false,
  wordTimestamps: false,
  context: false,
  glossary: false,
  styles: false,
  speed: false,
  stability: false,
  similarity: false,
  speakingStyle: false,
  voiceCloning: false,
};

const translator = (kind: ProviderKind, name: string, change: Partial<Capabilities>): ProviderDescriptor => ({
  kind,
  name,
  summary: "",
  services: [
    { service: "translation", capabilities: { ...NOTHING, ...change }, models: [], defaultModel: null, languages: [] },
  ],
  needsKey: false,
  needsRegion: false,
  customEndpoint: false,
  defaultEndpoint: null,
  keyUrl: null,
  isLocal: kind === "local",
  privacyNote: "",
});

const connection = (id: string, kind: ProviderKind, name: string): Connection => ({
  id,
  kind,
  name,
  endpoint: null,
  region: null,
  timeoutMs: 1000,
  maxRetries: 0,
  models: { recognition: null, translation: null, speech: null },
  hasKey: false,
  builtin: false,
  status: "ready",
  statusMessage: null,
  checkedAt: null,
});

const providers = [
  translator("local", "This computer", { context: true }),
  translator("open_ai", "OpenAI", { context: true, styles: true }),
  translator("google_cloud", "Google Cloud", {}),
];
const connections = [
  connection("local", "local", "This computer"),
  connection("cloud", "open_ai", "OpenAI"),
  connection("google", "google_cloud", "Google Cloud"),
];

async function open(element: React.ReactElement, change: (settings: Settings) => void = () => {}, commands = {}) {
  const settings = defaultSettings();
  change(settings);
  const backend = await startApp({ state: { settings, providers, connections }, commands });
  render(element, { wrapper: TooltipProvider });
  return backend;
}

const settings = () => getBackend().settings;

it("offers translation styles only when the provider has them", async () => {
  await open(<TranslationStyleSetting compact />);
  expect(screen.queryByRole("combobox")).toBeNull();
  expect(screen.getByText(/one natural style\. You can choose one with OpenAI\./)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Change provider" }));
  expect(routerStore.getState().entries.at(-1)).toEqual({ page: "settings", section: "translation" });
});

it("changes the style and the context of a provider that supports them", async () => {
  const cloud = (all: Settings) => {
    all.translation.service.connectionId = "cloud";
  };
  await open(
    <>
      <TranslationStyleSetting />
      <ContextLinesSetting />
    </>,
    cloud,
  );
  screen.getByRole("combobox", { name: /Translation style/ }).focus();
  await userEvent.keyboard("{Enter}");
  await userEvent.click(screen.getByRole("option", { name: /Cinematic/ }));
  screen.getByRole("slider", { name: "Context" }).focus();
  await userEvent.keyboard("{Home}");
  await act(settingsSaved);
  expect(settings().translation).toMatchObject({ style: "cinematic", contextLines: 0 });
});

it("says that a provider without context translates every line on its own", async () => {
  await open(<ContextLinesSetting />, (all) => {
    all.translation.service.connectionId = "google";
  });
  expect(screen.queryByRole("slider")).toBeNull();
  expect(screen.getByText(/Google Cloud translates every line on its own/)).toBeInTheDocument();
});

const localModel = (id: string, kind: LocalModel["kind"], installed = true): LocalModel => ({
  id,
  kind,
  name: id,
  description: "",
  languages: ["vi", "en"],
  detectsLanguage: true,
  downloadBytes: 1,
  license: "MIT",
  licenseUrl: null,
  sourceUrl: "https://example.com",
  speed: 4,
  quality: 4,
  recommended: false,
  installed,
});

it("says who translates on this computer, and what only the large model can do", async () => {
  const models = [localModel("large", "translation"), localModel("quick-vi", "quick_translation")];
  await open(
    <>
      <LatencyModeSetting />
      <ContextLinesSetting />
    </>,
    undefined,
    { list_local_models: () => models },
  );
  expect(await screen.findByText(/The quick models translate the languages they are good at/)).toBeInTheDocument();
  expect(screen.getByText(/Earlier lines that the large model reads along/)).toBeInTheDocument();
  expect(screen.getAllByText(/The quick models see one line at a time\.$/)).toHaveLength(1);
  await userEvent.click(screen.getByRole("radio", { name: "Fast" }));
  expect(screen.getByText(/The quick models translate every language that has a pack on this computer/)).toBeInTheDocument();
});

const ONE_BY_ONE = "Only the large model reads earlier lines. The quick models see one line at a time.";
const SPEEDS = ["low_latency", "balanced", "accuracy"] as const;
const quickPack = (language: string, installed = true) => ({
  ...localModel(`quick-${language}`, "quick_translation", installed),
  languages: [language, "en"],
});

/** The cases of the test in `automatic.rs`, with the same packs. Without a language, any of the packs may be needed. */
it.each<[spoken: string | null, read: string, speeds: (typeof SPEEDS)[number][]]>([
  ["en", "vi", ["low_latency", "balanced"]],
  ["fr", "vi", ["low_latency", "balanced"]],
  ["en", "ja", ["low_latency"]],
  ["vi", "en", ["low_latency"]],
  ["vi", "ja", ["low_latency"]],
  ["ja", "vi", ["low_latency"]],
  ["ko", "vi", []],
  [null, "vi", ["low_latency", "balanced"]],
  [null, "ja", ["low_latency"]],
  [null, "ko", []],
])("says in the sidebar when quick models translate from %s into %s without the lines before", async (spoken, read, speeds) => {
  const packs = [quickPack("vi"), quickPack("ja"), quickPack("fr"), quickPack("ko", false)];
  const languages = (all: Settings) => {
    all.recognition.sourceLanguage = spoken;
    all.translation.targetLanguage = read;
  };
  const backend = await open(<ContextLinesSetting compact />, languages, {
    list_local_models: () => [localModel("large", "translation"), ...packs],
  });
  await waitFor(() => expect(backend.argsOf("list_local_models")).toHaveLength(1));
  await act(() => Promise.resolve());
  const said = SPEEDS.filter((latencyMode) => {
    act(() => void updateSection("recognition", { latencyMode }));
    return screen.queryByText(ONE_BY_ONE);
  });
  await act(settingsSaved);
  expect(said).toEqual(speeds);
});

it("does not speak of the quick models in the sidebar when somebody else was chosen to translate", async () => {
  const models = [localModel("large", "translation"), quickPack("vi")];
  await open(<ContextLinesSetting compact />, undefined, { list_local_models: () => models });
  expect(await screen.findByText(ONE_BY_ONE)).toBeInTheDocument();
  for (const service of [{ connectionId: "local", model: "large" }, { connectionId: "cloud", model: null }]) {
    await act(() => updateSection("translation", { service }));
    expect(screen.getByRole("slider", { name: "Context" })).toBeInTheDocument();
    expect(screen.queryByText(ONE_BY_ONE)).not.toBeInTheDocument();
  }
});

it("offers nothing that the quick models cannot do when they are alone", async () => {
  await open(
    <>
      <ContextLinesSetting />
      <TranslationStyleSetting />
    </>,
    undefined,
    { list_local_models: () => [localModel("large", "translation", false), localModel("quick-vi", "quick_translation")] },
  );
  expect(await screen.findByText("Quick translation translates every line on its own.")).toBeInTheDocument();
  expect(screen.queryByRole("slider")).toBeNull();
  // The large model has no styles either, so nobody should download it for them.
  expect(screen.getByText(/one natural style\. You can choose one with OpenAI\./)).toBeInTheDocument();
});

it("counts on the large model as long as no translation is installed", async () => {
  const models = [localModel("large", "translation", false), localModel("quick-vi", "quick_translation", false)];
  const backend = await open(<ContextLinesSetting />, undefined, { list_local_models: () => models });
  await waitFor(() => expect(backend.argsOf("list_local_models")).toHaveLength(1));
  await act(() => Promise.resolve());
  expect(screen.getByRole("slider", { name: "Context" })).toBeInTheDocument();
});

it("ends the context where the model on this computer stops reading, and keeps a larger choice for the others", async () => {
  const change = (all: Settings) => {
    all.translation.contextLines = 14;
  };
  await open(<ContextLinesSetting />, change);
  const slider = () => screen.getByRole("slider", { name: "Context" });
  expect(slider()).toHaveAttribute("aria-valuemax", "6");
  expect(slider()).toHaveAttribute("aria-valuetext", "6 lines");
  await act(() => updateSection("translation", { service: { connectionId: "cloud", model: null } }));
  expect(slider()).toHaveAttribute("aria-valuemax", "20");
  expect(slider()).toHaveAttribute("aria-valuetext", "14 lines");
});

it("hears more when the sensitivity is raised", async () => {
  await open(<VoiceSensitivitySetting />);
  screen.getByRole("slider", { name: "Voice sensitivity" }).focus();
  await userEvent.keyboard("{ArrowRight}");
  await act(settingsSaved);
  expect(settings().recognition.voiceThreshold).toBe(0.45);
});

it("does not promise live text with a cloud service", async () => {
  const setup = readySetup();
  setup.recognition.provider = { connectionId: "cloud", name: "OpenAI", model: null, isLocal: false };
  await open(<LivePreviewSetting />, undefined, { setup_status: () => setup });
  expect(await screen.findByText(/OpenAI would charge for every attempt/)).toBeInTheDocument();
  const preview = screen.getByRole("switch", { name: "Live text" });
  expect(preview).toBeDisabled();
  expect(preview).not.toBeChecked();
});
