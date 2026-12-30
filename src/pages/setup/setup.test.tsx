import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { deleteModel } from "@/components/models/store";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setWords, useInterfaceLanguage } from "@/i18n";
import { getBackend } from "@/stores/backend";
import { routerStore } from "@/stores/router";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type {
  Connection,
  ConnectionInput,
  DownloadProgress,
  LocalModel,
  LocalModelKind,
  ProviderDescriptor,
  ServiceKind,
  ServiceState,
  Settings,
} from "@/types";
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
const SERVER_MODELS = ["gemma3:12b", "whisper-large-v3"];

interface World {
  /** Ids of the models that are already there: "heard", "translated", "speakers". */
  installed?: string[];
  connections?: Connection[];
  settings?: (settings: Settings) => void;
}

/** The setup of a new user. As in the backend, what is ready follows from the settings, the models and the accounts. */
async function open({ installed = [], connections = [HERE], settings: change }: World = {}, Page = SetupPage) {
  const settings = defaultSettings();
  change?.(settings);
  let known = connections;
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
        provider("open_ai_compatible", "OpenAI-compatible server", ["recognition", "translation", "speech"]),
      ],
    },
    commands: {
      list_local_models: () => models,
      list_voices: () => [],
      list_service_models: () => SERVER_MODELS.map((id) => ({ id, name: id, description: "" })),
      download_models: () => null,
      delete_model: ({ id }) => {
        models = models.map((entry) => (entry.id === id ? { ...entry, installed: false } : entry));
        return models;
      },
      start_session: () => exampleStatus("listening"),
      test_connection: () => ({ ok: true, latencyMs: 20, message: "Connected.", error: null }),
      save_connection: ({ input }) => {
        const { apiKey, ...entered } = input as ConnectionInput;
        const saved = { ...connection("new", entered.kind, entered.name), ...entered, id: "new", hasKey: apiKey !== null };
        known = [...connections, saved];
        // The list arrives before the answer.
        void backend.emit({ type: "connections", connections: known });
        return saved;
      },
      setup_status: () => {
        const ready = readySetup();
        const state = (service: "recognition" | "translation", id: string): ServiceState => {
          const { connectionId, model: chosen } = getBackend().settings[service].service;
          const missing = connectionId === "local" && isMissing(id);
          if (missing) {
            const problem = appError("model_not_installed", `${id} is missing.`);
            return { ...ready[service], ready: false, problem, missingModels: [id] };
          }
          const { kind, name, models: own } = known.find((entry) => entry.id === connectionId) ?? HERE;
          if (kind !== "open_ai_compatible" || chosen || own[service]) return ready[service];
          return { ...ready[service], ready: false, problem: appError("provider_not_configured", `No model is selected for ${name}.`) };
        };
        const extra = isMissing("speakers") ? ["speakers"] : [];
        return {
          ...ready,
          recognition: { ...state("recognition", "heard"), optionalModels: extra },
          translation: state("translation", "translated"),
        };
      },
    },
  });
  await waitFor(() => expect(getBackend().setup.status).not.toBeNull());
  render(<Page />, { wrapper: TooltipProvider });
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
/** Clicks on the texts that a user reads, one after the other. */
const follow = async (...texts: string[]) => {
  for (const text of texts) await userEvent.click(await screen.findByText(text));
};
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

it("promises a start soon only while everything that is needed is on its way", async () => {
  const { report } = await open();
  await userEvent.click(button(/^Good to know/));
  await report("speakers", "downloading", 0.5);
  await report("heard", "downloading", 0.5);
  expect(await heading("Something is still missing")).toBeInTheDocument();
  expect(button(/^Where it works/)).toHaveTextContent("Needs a download");
  await report("translated", "queued");
  expect(await heading("Almost ready")).toBeInTheDocument();
  expect(button(/^Where it works/)).toHaveTextContent("Downloading");
  await report("translated", "failed", 0.5);
  expect(await heading("Something is still missing")).toBeInTheDocument();
  expect(button(/^Where it works/)).toHaveTextContent("Needs a download");
});

it("asks for a model again that was downloaded and then deleted", async () => {
  const { report } = await open({ installed: ["heard", "speakers"] });
  await userEvent.click(button(/^Good to know/));
  await report("translated", "installed", 1);
  expect(await heading("Everything is ready")).toBeInTheDocument();
  await act(() => deleteModel("translated"));
  expect(await heading("Something is still missing")).toBeInTheDocument();
  expect(button(/^Where it works/)).toHaveTextContent("Needs a download");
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

it("shows every step to somebody who double-clicks", async () => {
  await open();
  await userEvent.dblClick(button("Continue"));
  expect(await heading("Where should LINGUA work?")).toBeInTheDocument();
  await userEvent.dblClick(button("Continue"));
  expect(await heading("Do you want to hear the translation?")).toBeInTheDocument();
  await userEvent.dblClick(button("Back"));
  expect(await heading("Where should LINGUA work?")).toBeInTheDocument();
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
  await userEvent.click(await screen.findByRole("button", { name: /^OpenAI(?!-)/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.argsOf("save_connection")).toHaveLength(1));
  await waitFor(async () => expect(await services()).toEqual(["new", "new"]));
  // The button that opened the dialog is gone, and the lists stand in its place.
  const recognisers = within(screen.getByRole("radiogroup", { name: "Provider for recognition" }));
  await waitFor(() => expect(recognisers.getByRole("radio", { name: /^OpenAI/ })).toHaveFocus());
});

it.each([
  { server: "Ollama", job: "Translation", model: "gemma3:12b", chosen: ["local", "new"], download: "heard" },
  { server: "faster-whisper", job: "Recognition", model: "whisper-large-v3", chosen: ["new", "local"], download: "translated" },
])("leads a new user with $server from the first click to the start", async ({ server, job, model, chosen, download }) => {
  const { backend, report } = await open();
  await follow("Continue", "With your own account", "Add an account", "OpenAI-compatible server", server, "Save and load models");
  await userEvent.click(await screen.findByLabelText(job));
  await follow(model, "Save");

  // The server does what it has a model for. The rest stays on this computer.
  await waitFor(async () => expect(await services()).toEqual(chosen));
  await follow("Download 500 MB");
  expect(backend.argsOf("download_models")).toEqual([{ ids: [download] }]);
  await report(download, "installed", 1);
  await follow("Start translating");
  await waitFor(() => expect(backend.argsOf("start_session")).toHaveLength(1));
  expect(page()).toBe("live");
});

it("takes the account that can translate, not the server without a model for it", async () => {
  const server = connection("server", "open_ai_compatible", "faster-whisper");
  await open({
    connections: [
      HERE,
      { ...server, models: { recognition: "whisper-large-v3", translation: null, speech: null } },
      connection("deepl", "deep_l", "DeepL"),
    ],
  });
  await userEvent.click(button("Continue"));
  await userEvent.click(screen.getByRole("radio", { name: "With your own account" }));
  expect(await services()).toEqual(["local", "deepl"]);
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

it("goes on with the server of this computer while online services are switched off", async () => {
  const server = connection("server", "open_ai_compatible", "Ollama");
  await open({
    connections: [
      HERE,
      {
        ...server,
        endpoint: "http://localhost:11434/v1",
        models: { recognition: null, translation: "gemma3:12b", speech: null },
      },
    ],
    settings: (settings) => {
      settings.privacy.localOnly = true;
    },
  });
  await userEvent.click(button("Continue"));
  await userEvent.click(screen.getByRole("radio", { name: "With your own account" }));
  expect(await services()).toEqual(["local", "server"]);
  expect(screen.queryByText("Online services are switched off")).not.toBeInTheDocument();
  const translators = within(screen.getByRole("radiogroup", { name: "Provider for translation" }));
  expect(translators.getByRole("radio", { name: /^Ollama/ })).toBeChecked();
});

it("says that sound and text stay here, even with an account that has no job", async () => {
  await open({
    installed: ["heard", "translated", "speakers"],
    connections: [HERE, connection("openai", "open_ai", "OpenAI")],
  });
  await userEvent.click(button(/^Good to know/));
  expect(screen.getByText("Sound and text never leave this computer.")).toBeInTheDocument();
});

it("says how long the text is kept", async () => {
  await open({
    settings: ({ privacy }) => {
      privacy.historyDays = 30;
    },
  });
  await userEvent.click(button(/^Good to know/));
  expect(screen.getByText(/stays in your history on this computer for 30 days\./)).toBeInTheDocument();
  await act(() => updateSection("privacy", { historyDays: 1 }));
  expect(screen.getByText(/for one day\./)).toBeInTheDocument();
  await act(() => updateSection("privacy", { historyDays: null }));
  expect(screen.getByText(/until you delete it\./)).toBeInTheDocument();
});

it("opens where something is missing when the user comes back", async () => {
  await open({
    settings: (settings) => {
      settings.general.setupDone = true;
    },
  });
  expect(await heading("Where should LINGUA work?")).toBeInTheDocument();
});

it("stays on the step with the choice when the display language changes", async () => {
  // As in the window, another language draws the page again.
  const Page = () => <SetupPage key={useInterfaceLanguage()} />;
  await open({ settings: ({ general }) => void (general.setupDone = true) }, Page);
  await userEvent.click(button(/^Languages/));
  await userEvent.click(screen.getByRole("combobox", { name: /Display language/ }));
  await userEvent.click(screen.getByRole("option", { name: /Deutsch/ }));
  act(() => setWords("de", {}));
  expect(screen.getByRole("combobox", { name: /Display language/ })).toHaveTextContent("Deutsch");
  act(() => setWords("en", {}));
  // Without a choice, the page begins where something is missing.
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
