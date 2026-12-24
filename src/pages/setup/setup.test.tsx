import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { routerStore } from "@/stores/router";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Connection, DownloadProgress, LocalModel, LocalModelKind, ProviderDescriptor, ServiceKind, Settings } from "@/types";
import SetupPage from "./index";

afterEach(disconnect);

const model = (id: string, kind: LocalModelKind, installed: boolean): LocalModel => ({
  id,
  kind,
  name: `Model ${id}`,
  description: "",
  languages: [],
  detectsLanguage: true,
  downloadBytes: 500_000_000,
  license: "MIT",
  licenseUrl: null,
  sourceUrl: "https://example.com/model",
  speed: 4,
  quality: 4,
  recommended: true,
  installed,
});

const provider = (kind: ProviderDescriptor["kind"], name: string, services: ServiceKind[]): ProviderDescriptor => ({
  kind,
  name,
  summary: "",
  services: services.map((service) => ({
    service,
    capabilities: {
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
    },
    models: [],
    defaultModel: null,
    languages: [],
  })),
  needsKey: false,
  needsRegion: false,
  customEndpoint: false,
  defaultEndpoint: null,
  keyUrl: null,
  isLocal: kind === "local",
  privacyNote: `Lines are sent to ${name}.`,
});

const connection = (id: string, kind: Connection["kind"], name: string): Connection => ({
  id,
  kind,
  name,
  endpoint: null,
  region: null,
  timeoutMs: 20_000,
  maxRetries: 2,
  models: { recognition: null, translation: null, speech: null },
  hasKey: kind !== "local",
  builtin: kind === "local",
  status: "ready",
  statusMessage: null,
  checkedAt: null,
});

const HERE = connection("local", "local", "This computer");

interface World {
  /** Ids of the models that are already there: "heard", "translated", "speakers". */
  installed?: string[];
  connections?: Connection[];
  settings?: (settings: Settings) => void;
}

/** The setup of a new user. As in the backend, what is ready follows from the settings and the models. */
async function open({ installed = [], connections = [HERE], settings: change }: World = {}) {
  const settings = defaultSettings();
  change?.(settings);
  let models = [
    model("heard", "recognition", installed.includes("heard")),
    model("translated", "translation", installed.includes("translated")),
    model("speakers", "speaker_identification", installed.includes("speakers")),
  ];
  const isMissing = (id: string) => models.some((entry) => entry.id === id && !entry.installed);
  const backend = await startApp({
    state: {
      settings,
      connections,
      providers: [
        provider("local", "This computer", ["recognition", "translation", "speech"]),
        provider("open_ai", "OpenAI", ["recognition", "translation"]),
        provider("deep_l", "DeepL", ["translation"]),
      ],
    },
    commands: {
      list_local_models: () => models,
      list_voices: () => [],
      list_service_models: () => [],
      download_models: () => null,
      start_session: () => exampleStatus("listening"),
      save_connection: ({ input }) => ({ ...connection("new", "open_ai", "OpenAI"), ...Object(input), id: "new" }),
      setup_status: () => {
        const { recognition, translation } = getBackend().settings;
        const ready = readySetup();
        const state = (service: "recognition" | "translation", id: string, local: boolean) =>
          local && isMissing(id)
            ? { ...ready[service], ready: false, problem: appError("model_not_installed", `${id} is missing.`), missingModels: [id] }
            : ready[service];
        const heard = state("recognition", "heard", recognition.service.connectionId === "local");
        const extra = isMissing("speakers") ? ["speakers"] : [];
        return {
          ...ready,
          recognition: { ...heard, optionalModels: extra },
          translation: state("translation", "translated", translation.service.connectionId === "local"),
        };
      },
    },
  });
  await waitFor(() => expect(getBackend().setup.status).not.toBeNull());
  render(<SetupPage />, { wrapper: TooltipProvider });
  const report = (modelId: string, state: DownloadProgress["state"], part = 0) =>
    act(async () => {
      if (state === "installed") models = models.map((entry) => (entry.id === modelId ? { ...entry, installed: true } : entry));
      const numbers = { downloadedBytes: 500_000_000 * part, totalBytes: 500_000_000, bytesPerSecond: 5_000_000 };
      await backend.emit({ type: "download", progress: { modelId, state, ...numbers, error: null } });
    });
  return { backend, report };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const page = () => routerStore.getState().entries.at(-1)?.page;
const services = async () => {
  await act(settingsSaved);
  const { recognition, translation } = getBackend().settings;
  return [recognition.service.connectionId, translation.service.connectionId];
};

it("downloads what is missing in the background and offers the start on every step as soon as it is there", async () => {
  const { backend, report } = await open();
  await userEvent.click(button("Continue"));
  await userEvent.click(await screen.findByRole("button", { name: "Download 1.5 GB" }));
  // The model that tells speakers apart belongs to it, because that is switched on.
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["heard", "translated", "speakers"] }]);

  await report("heard", "downloading", 0.5);
  await userEvent.click(button("Continue"));
  expect(screen.getByRole("region", { name: "Download in the background" })).toHaveTextContent("250 MB of 1.5 GB");
  expect(screen.queryByRole("button", { name: "Start translating" })).not.toBeInTheDocument();

  for (const id of ["heard", "translated", "speakers"]) await report(id, "installed", 1);
  await userEvent.click(await screen.findByRole("button", { name: "Start translating" }));
  await waitFor(() => expect(backend.argsOf("start_session")).toHaveLength(1));
  expect(page()).toBe("live");
  expect(getBackend().settings.general.setupDone).toBe(true);
});

it("keeps every choice when the user goes back, and tells which step is open", async () => {
  await open({ installed: ["heard", "translated", "speakers"] });
  await userEvent.click(button(/^Voice/));
  await userEvent.click(screen.getByRole("switch", { name: "Speak the translation" }));
  await userEvent.click(button("Continue"));
  expect(await heading("Everything is ready")).toHaveFocus();
  await userEvent.click(button("Back"));
  expect(screen.getByRole("switch", { name: "Speak the translation" })).toBeChecked();
  expect(button(/^Voice/)).toHaveAttribute("aria-current", "step");
});

it("can be left at any time, and the next start then opens the dashboard", async () => {
  const { backend } = await open();
  await userEvent.click(button("Set up later"));
  expect(page()).toBe("dashboard");
  await act(settingsSaved);
  expect(backend.argsOf("update_settings")).toEqual([
    { patch: { general: expect.objectContaining({ setupDone: true }) } },
  ]);
});

it("gives a new account every job that it can do", async () => {
  const { backend } = await open();
  await userEvent.click(button("Continue"));
  await userEvent.click(screen.getByRole("radio", { name: "With your own account" }));
  await userEvent.click(button("Add an account"));
  await userEvent.click(await screen.findByRole("button", { name: /OpenAI/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.argsOf("save_connection")).toHaveLength(1));
  await waitFor(async () => expect(await services()).toEqual(["new", "new"]));
});

it("brings the account back after a look at the other choice", async () => {
  await open({
    connections: [HERE, connection("deepl", "deep_l", "DeepL")],
    settings: (settings) => {
      settings.translation.service = { connectionId: "deepl", model: "quality" };
    },
  });
  await userEvent.click(button("Continue"));
  await userEvent.click(screen.getByRole("radio", { name: "On this computer" }));
  expect(await services()).toEqual(["local", "local"]);
  await userEvent.click(screen.getByRole("radio", { name: "With your own account" }));
  expect(await services()).toEqual(["local", "deepl"]);
  expect(getBackend().settings.translation.service.model).toBe("quality");
});

it("does not send anything to an account while online services are switched off", async () => {
  await open({
    connections: [HERE, connection("openai", "open_ai", "OpenAI")],
    settings: (settings) => {
      settings.privacy.localOnly = true;
    },
  });
  await userEvent.click(button("Continue"));
  await userEvent.click(screen.getByRole("radio", { name: "With your own account" }));
  expect(screen.getByText("Online services are switched off")).toBeInTheDocument();
  expect(await services()).toEqual(["local", "local"]);
});

it("says that sound and text stay here, even with an account that has no job", async () => {
  await open({
    installed: ["heard", "translated", "speakers"],
    connections: [HERE, connection("openai", "open_ai", "OpenAI")],
  });
  await userEvent.click(button(/^Good to know/));
  expect(screen.getByText("Sound and text never leave this computer.")).toBeInTheDocument();
});

it("opens where something is missing when the user comes back", async () => {
  await open({
    settings: (settings) => {
      settings.general.setupDone = true;
    },
  });
  expect(await heading("Where should LINGUA work?")).toBeInTheDocument();
});

it("lets a translation start without the model that tells speakers apart", async () => {
  await open({ installed: ["heard", "translated"] });
  await userEvent.click(button(/^Good to know/));
  expect(await heading("Everything is ready")).toBeInTheDocument();
  expect(await screen.findByRole("heading", { name: "Extras for LINGUA" })).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: /Gives every speaker a colour and a voice/ })).toBeChecked();
  expect(button("Start translating")).toBeEnabled();
});
