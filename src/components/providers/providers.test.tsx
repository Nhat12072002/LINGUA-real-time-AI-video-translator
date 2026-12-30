import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { testModel } from "@/components/voices/testVoice";
import { getBackend } from "@/stores/backend";
import { routerStore } from "@/stores/router";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { readySetup, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type {
  AppError,
  Capabilities,
  Connection,
  LocalModel,
  ProviderDescriptor,
  ServiceDescriptor,
  ServiceKind,
  ServiceState,
  Settings,
} from "@/types";
import { CapabilityMatrix } from "./capability-matrix";
import { draftOf, fieldOf, newDraft, storedKey, validate } from "./connection-form";
import { ConnectionList } from "./connection-list";
import { SpokenLanguageNote } from "./detected-languages";
import { findUnsupported } from "./language-support";
import { ServiceChoice } from "./service-choice";
import { chooseService } from "./services";
import { SetupNeed } from "./setup-need";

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

const job = (service: ServiceKind, model: string | null = null, languages: string[] = []): ServiceDescriptor => ({
  service,
  capabilities: NOTHING,
  models: model ? [{ id: model, name: model, description: "" }] : [],
  defaultModel: model,
  languages,
});

const provider = (change: Partial<ProviderDescriptor> & Pick<ProviderDescriptor, "kind" | "name">): ProviderDescriptor => ({
  summary: `What ${change.name} is.`,
  services: [],
  needsKey: true,
  needsRegion: false,
  customEndpoint: true,
  defaultEndpoint: null,
  keyUrl: "https://example.com/keys",
  isLocal: false,
  privacyNote: `Lines are sent to ${change.name}.`,
  ...change,
});

const LOCAL = provider({
  kind: "local",
  name: "This computer",
  services: [
    { ...job("recognition"), capabilities: { ...NOTHING, languageDetection: true } },
    { ...job("translation"), capabilities: { ...NOTHING, glossary: true } },
    job("speech"),
  ],
  needsKey: false,
  isLocal: true,
});
const OPENAI = provider({
  kind: "open_ai",
  name: "OpenAI",
  services: [job("recognition", "gpt-transcribe"), job("translation", "gpt-luna"), job("speech", "gpt-audio")],
});
const DEEPL = provider({ kind: "deep_l", name: "DeepL", services: [job("translation", "automatic", ["en", "vi"])] });
const AZURE = provider({
  kind: "azure_speech",
  name: "Azure Speech",
  services: [job("speech", null, ["en", "th", "vi"])],
  needsRegion: true,
});
const SERVER = provider({
  kind: "open_ai_compatible",
  name: "OpenAI-compatible server",
  services: [job("recognition"), job("translation"), job("speech")],
  needsKey: false,
  keyUrl: null,
});

const connection = (kind: Connection["kind"], id: string, name: string, change: Partial<Connection> = {}): Connection => ({
  id,
  kind,
  name,
  endpoint: null,
  region: null,
  timeoutMs: 20_000,
  maxRetries: 2,
  models: { recognition: null, translation: null, speech: null },
  hasKey: true,
  builtin: false,
  status: "ready",
  statusMessage: null,
  checkedAt: null,
  ...change,
});

const HERE = connection("local", "local", "This computer", { builtin: true, hasKey: false });
const ACCOUNT = connection("open_ai", "openai", "OpenAI");
const KEY = "sk-very-secret";

const localModel = (id: string, kind: LocalModel["kind"], languages: string[], installed: boolean): LocalModel => ({
  id,
  kind,
  name: `Model ${id}`,
  description: "",
  languages,
  detectsLanguage: true,
  downloadBytes: 500_000_000,
  license: "MIT",
  licenseUrl: null,
  sourceUrl: "https://example.com/model",
  speed: 4,
  quality: 4,
  recommended: false,
  installed,
});

const MODELS = [
  localModel("small", "recognition", ["en", "vi"], true),
  localModel("wide", "recognition", ["en", "vi", "th"], false),
  localModel("translator", "translation", [], true),
];

const notReady = (service: ServiceKind, problem: AppError, missingModels: string[] = []): ServiceState => ({
  service,
  ready: false,
  provider: null,
  problem,
  missingModels,
  optionalModels: [],
});

interface World {
  connections?: Connection[];
  settings?: (settings: Settings) => void;
  commands?: NonNullable<Parameters<typeof startApp>[0]>["commands"];
}

/** A backend with these connections that saves, tests and deletes like the real one. */
async function open(ui: React.ReactNode, { connections = [HERE, ACCOUNT], settings: change, commands }: World = {}) {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  change?.(settings);
  let known = connections;
  const backend = await startApp({
    state: { settings, connections, providers: [LOCAL, OPENAI, DEEPL, AZURE, SERVER] },
    commands: {
      list_local_models: () => MODELS,
      list_service_models: () => [],
      test_connection: () => ({ ok: true, latencyMs: 212, message: "Connected.", error: null }),
      save_connection: ({ input }) => {
        const { apiKey, id, ...rest } = input as { apiKey: string | null; id: string | null } & Partial<Connection>;
        const old = known.find((entry) => entry.id === id) ?? connection("open_ai", "new", "", { hasKey: false });
        const hasKey = apiKey === null ? old.hasKey : apiKey !== "";
        const saved: Connection = { ...old, ...rest, hasKey, status: "unknown" };
        known = [...known.filter((entry) => entry.id !== saved.id), saved];
        void backend.emit({ type: "connections", connections: known });
        return saved;
      },
      delete_connection: ({ id }) => {
        known = known.filter((entry) => entry.id !== id);
        void backend.emit({ type: "connections", connections: known });
      },
      ...commands,
    },
  });
  render(ui, { wrapper: TooltipProvider });
  await act(() => vi.waitFor(() => expect(getBackend().setup.status).not.toBeNull()));
  return backend;
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const click = (name: string | RegExp) => userEvent.click(button(name));

async function addProvider(name: RegExp) {
  await click("Add provider");
  await click(name);
}

const testFails = (error: AppError) => ({
  test_connection: () => ({ ok: false, latencyMs: 90, message: error.message, error }),
});

it("sends a new key once and keeps nothing of it in the window", async () => {
  const backend = await open(<ConnectionList />);
  await addProvider(/^DeepL/);
  expect(screen.getByText("Lines are sent to DeepL.")).toBeInTheDocument();
  await userEvent.type(screen.getByLabelText("API key"), KEY);
  expect(screen.getByText("Not tested. You can save it anyway.")).toBeInTheDocument();
  await click("Save");

  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(backend.argsOf("save_connection")).toEqual([
    { input: expect.objectContaining({ id: null, kind: "deep_l", name: "DeepL", apiKey: KEY, endpoint: null }) },
  ]);
  // The test after saving uses the stored key and gives the new row its state.
  expect(backend.argsOf("test_connection")).toEqual([{ input: expect.objectContaining({ id: "new", apiKey: null }) }]);
  expect(await screen.findByRole("heading", { name: "DeepL" })).toBeInTheDocument();
  expect(document.documentElement.outerHTML).not.toContain(KEY);
  expect(JSON.stringify(getBackend())).not.toContain(KEY);
});

it("hides the key while it is typed until somebody wants to see it", async () => {
  await open(<ConnectionList />);
  await addProvider(/^DeepL/);
  const field = screen.getByLabelText("API key");
  await userEvent.type(field, KEY);
  expect(field).toHaveAttribute("type", "password");
  await click("Show the key");
  expect(field).toHaveAttribute("type", "text");
});

it("shows the answer of a test before anything is saved", async () => {
  const backend = await open(<ConnectionList />);
  await addProvider(/^DeepL/);
  await userEvent.type(screen.getByLabelText("API key"), KEY);
  await click("Test connection");
  expect(await screen.findByText("Answered in 212 ms.")).toBeInTheDocument();
  expect(backend.argsOf("save_connection")).toEqual([]);
  // Another key has not been tested.
  await userEvent.type(screen.getByLabelText("API key"), "x");
  expect(screen.queryByText("Answered in 212 ms.")).not.toBeInTheDocument();
});

it("puts the problem with a key below the key, and one with the account next to the buttons", async () => {
  let error = appError("invalid_api_key", "DeepL rejected the API key.", "Check the key.");
  await open(<ConnectionList />, { commands: { test_connection: () => testFails(error).test_connection() } });
  await addProvider(/^DeepL/);
  const field = screen.getByLabelText("API key");
  await userEvent.type(field, KEY);
  await click("Test connection");
  await waitFor(() => expect(field).toHaveAccessibleDescription(/^DeepL rejected the API key. Check the key./));
  expect(field).toBeInvalid();

  error = appError("quota_exceeded", "The account has no credit left.", "Add credit at DeepL.");
  await click("Test connection");
  expect(await screen.findByRole("alert")).toHaveTextContent("The account has no credit left.Add credit at DeepL.");
  expect(field).toBeValid();
});

it("ignores the answer to a test of values that have changed meanwhile", async () => {
  let answer: (value: unknown) => void = () => {};
  await open(<ConnectionList />, { commands: { test_connection: () => new Promise((done) => (answer = done)) } });
  await addProvider(/^DeepL/);
  await userEvent.type(screen.getByLabelText("API key"), KEY);
  await click("Test connection");
  await userEvent.type(screen.getByLabelText("API key"), "x");
  await act(async () => answer({ ok: true, latencyMs: 1, message: "Connected.", error: null }));
  expect(screen.queryByText("Connected.")).not.toBeInTheDocument();
  expect(screen.getByText("Not tested. You can save it anyway.")).toBeInTheDocument();
});

it("loads the models of a server at home and warns while it has none for any job", async () => {
  const backend = await open(<ConnectionList />, {
    commands: { list_service_models: () => [{ id: "gemma3:12b", name: "gemma3:12b", description: "" }] },
  });
  await addProvider(/^OpenAI-compatible server/);
  await click("Ollama");
  expect(screen.getByLabelText("Address of the server")).toHaveValue("http://localhost:11434/v1");
  expect(screen.getByLabelText("Name")).toHaveValue("Ollama");
  expect(screen.getByText("On this computer")).toBeInTheDocument();
  expect(screen.getByText("Without a model, this server cannot do any job yet.")).toBeInTheDocument();

  await click("Save and load models");
  await userEvent.click(await screen.findByRole("combobox", { name: /^Translation/ }));
  await userEvent.click(screen.getByRole("option", { name: /gemma3/ }));
  expect(screen.getByText("Not available with this server: recognition and voice.")).toBeInTheDocument();
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(backend.argsOf("save_connection")[1]).toEqual({
    input: expect.objectContaining({
      id: "new",
      endpoint: "http://localhost:11434/v1",
      models: { recognition: null, translation: "gemma3:12b", speech: null },
    }),
  });
});

const GROQ = connection("open_ai_compatible", "groq", "Groq", { endpoint: "https://api.groq.com/openai/v1" });

it("takes the stored key away from a server that works without one", async () => {
  const backend = await open(<ConnectionList />, { connections: [HERE, GROQ, ACCOUNT] });
  await click("Edit OpenAI");
  expect(screen.queryByRole("button", { name: "Remove the key" })).not.toBeInTheDocument();
  await userEvent.keyboard("{Escape}");

  await click("Edit Groq");
  const key = () => screen.getByLabelText("API key");
  expect(key()).toHaveAttribute("placeholder", "A key is stored. Enter a new one to replace it");
  await click("Remove the key");
  expect(key()).toHaveAccessibleDescription(/removed as soon as you save/);
  // Nothing has happened yet, so the user can think again.
  await click("Keep the key");
  expect(key()).toHaveAttribute("placeholder", "A key is stored. Enter a new one to replace it");
  await click("Remove the key");
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(backend.argsOf("save_connection")).toEqual([{ input: expect.objectContaining({ id: "groq", apiKey: "" }) }]);

  await click("Edit Groq");
  expect(key()).toHaveAttribute("placeholder", "Paste your key");
  expect(screen.queryByRole("button", { name: "Remove the key" })).not.toBeInTheDocument();
});

it("asks for the key again when the address leads to another server", async () => {
  const backend = await open(<ConnectionList />);
  await click("Edit OpenAI");
  await click("Advanced");
  await userEvent.type(screen.getByLabelText("Address"), "https://proxy.example.com/v1");
  const key = screen.getByLabelText("API key");
  expect(key).toHaveAccessibleDescription(/belongs to another address/);
  await click("Save");
  expect(key).toHaveAccessibleDescription(/^Enter the key of your account\./);
  await userEvent.type(key, KEY);
  await click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(backend.argsOf("save_connection")).toEqual([{ input: expect.objectContaining({ id: "openai", apiKey: KEY }) }]);
});

it("takes another path, or the usual address written out, for the same server", () => {
  const usual = { ...SERVER, defaultEndpoint: "https://api.groq.com" };
  const after = (endpoint: string) => storedKey({ ...draftOf(GROQ), endpoint }, GROQ, usual);
  expect([" https://API.groq.com:443/v2 ", ""].map(after)).toEqual(["kept", "kept"]);
  const others = ["http://api.groq.com/openai/v1", "https://api.groq.com:8443/openai/v1", "https://groq.com", "htt"];
  expect(new Set(others.map(after))).toEqual(new Set(["foreign"]));
});

it("asks for a region only when there is no address of its own, and never lets a key travel openly", () => {
  const draft = { ...newDraft(AZURE, []), apiKey: KEY };
  expect(validate(draft, AZURE, false)).toEqual({ region: "Enter the region, for example westeurope." });
  expect(validate({ ...draft, endpoint: "https://voice.example.com" }, AZURE, false)).toEqual({});
  expect(validate({ ...draft, endpoint: "http://voice.example.com" }, AZURE, false)).toHaveProperty("endpoint");
  expect(validate({ ...draft, endpoint: "http://localhost:5000" }, AZURE, false)).toEqual({});
  // A stored key does not have to be entered again.
  expect(validate({ ...draft, apiKey: "", region: "westeurope" }, AZURE, true)).toEqual({});
});

it("blames the address only when the user has entered one", () => {
  const draft = newDraft(OPENAI, []);
  const offline = appError("offline", "There is no connection.");
  expect(fieldOf(offline, draft, OPENAI)).toBeNull();
  expect(fieldOf(offline, { ...draft, endpoint: "https://proxy.example.com" }, OPENAI)).toBe("endpoint");
});

it("keeps the focus in the form after a provider was chosen", async () => {
  await open(<ConnectionList />);
  await addProvider(/^DeepL/);
  // The list of providers closes a moment later and must not take the focus with it.
  await act(() => new Promise((done) => setTimeout(done, 50)));
  expect(screen.getByLabelText("API key")).toHaveFocus();
});

it("gives the focus back to the button that opened the dialog", async () => {
  await open(<ConnectionList />);
  await addProvider(/^DeepL/);
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(button("Add provider")).toHaveFocus());
});

it("says what stops before a provider is deleted, and gives its jobs to this computer", async () => {
  const voice = { connectionId: "openai", voiceId: "nova" };
  const backend = await open(<ConnectionList />, {
    settings: (settings) => {
      settings.translation.service = { connectionId: "openai", model: "gpt-luna" };
      settings.dubbing.voices = { vi: voice };
    },
  });
  await click("Delete OpenAI");
  const dialog = screen.getByRole("alertdialog", { name: "Delete OpenAI?" });
  expect(dialog).toHaveTextContent("Translation uses it now and will change to the models on this computer.");
  expect(dialog).toHaveTextContent("Where you have chosen one of its voices, LINGUA will choose another one.");
  expect(dialog).toHaveTextContent("Its key is deleted from the Windows Credential Manager.");
  await userEvent.click(within(dialog).getByRole("button", { name: "Delete provider" }));

  await waitFor(() => expect(backend.argsOf("update_settings")).toHaveLength(1));
  await act(settingsSaved);
  expect(backend.argsOf("delete_connection")).toEqual([{ id: "openai" }]);
  const { translation, dubbing, recognition } = getBackend().settings;
  expect(translation.service).toEqual({ connectionId: "local", model: null });
  expect(dubbing.voices).toEqual({});
  expect(recognition).toEqual(defaultSettings().recognition);
  expect(screen.queryByRole("heading", { name: "OpenAI" })).not.toBeInTheDocument();
});

it("tests a saved provider with its stored key and shows the reason of a failure in the row", async () => {
  const backend = await open(<ConnectionList />, {
    commands: testFails(appError("invalid_api_key", "OpenAI rejected the API key.", "Create a new one.")),
  });
  await click("Test OpenAI");
  expect(await screen.findByText(/OpenAI rejected the API key. Create a new one./)).toHaveTextContent(/^Failed/);
  expect(backend.argsOf("test_connection")).toEqual([
    { input: expect.objectContaining({ id: "openai", apiKey: null }) },
  ]);
});

it("says why the models of an account cannot be loaded, and what helps", async () => {
  const world: World = {
    settings: (settings) => {
      settings.translation.service = { connectionId: "openai", model: null };
    },
    commands: {
      list_service_models: () => {
        throw appError("invalid_api_key", "OpenAI refused access.", "Country not supported. Check the key.");
      },
    },
  };
  const said = /could not be loaded\. OpenAI refused access\. Country not supported\. Check the key\./;
  await open(<ServiceChoice service="translation" />, world);
  expect(await screen.findByText(said)).toBeInTheDocument();
  cleanup();
  await open(<ConnectionList />, world);
  await click("Edit OpenAI");
  expect(await screen.findAllByText(said)).toHaveLength(3);
});

it("saves who does a job at once, with the default model and with a typed one", async () => {
  await open(<ServiceChoice service="translation" />);
  await userEvent.click(screen.getByRole("radio", { name: /^OpenAI/ }));
  expect(screen.getByText("Lines are sent to OpenAI.")).toBeInTheDocument();
  await act(settingsSaved);
  expect(getBackend().settings.translation.service).toEqual({ connectionId: "openai", model: null });

  await userEvent.click(screen.getByRole("combobox", { name: /^Model/ }));
  await click("Type a name");
  await userEvent.keyboard("ft:my-model{Enter}");
  await act(settingsSaved);
  expect(getBackend().settings.translation.service).toEqual({ connectionId: "openai", model: "ft:my-model" });
});

it("selects a provider for the job for which it was added", async () => {
  await open(<ServiceChoice service="translation" />, { connections: [HERE] });
  await click("Add a provider");
  expect(screen.queryByRole("button", { name: /^Azure/ })).not.toBeInTheDocument();
  await click(/^DeepL/);
  await userEvent.type(screen.getByLabelText("API key"), KEY);
  await click("Save");
  await waitFor(() => expect(getBackend().settings.translation.service).toEqual({ connectionId: "new", model: null }));
});

it("leaves a job where it is when the added server has no model for it", async () => {
  await open(<ServiceChoice service="translation" />, { connections: [HERE] });
  await click("Add a provider");
  await click(/^OpenAI-compatible server/);
  await click("faster-whisper");
  await userEvent.type(screen.getByRole("textbox", { name: "Recognition" }), "whisper-large-v3");
  await click("Save");
  expect(await screen.findByRole("radio", { name: /^faster-whisper/ })).not.toBeChecked();
  expect(screen.getByRole("radio", { name: /^This computer/ })).toBeChecked();
});

it("offers only what stays on this computer when the user wants that", async () => {
  const server = connection("open_ai_compatible", "ollama", "Ollama", { endpoint: "http://localhost:11434/v1" });
  await open(<ServiceChoice service="translation" />, {
    connections: [HERE, ACCOUNT, server],
    settings: (settings) => {
      settings.privacy.localOnly = true;
    },
  });
  expect(screen.getByRole("radio", { name: /^OpenAI/ })).toBeDisabled();
  expect(screen.getByText("Not allowed: your privacy settings keep everything on this computer.")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: /^Ollama/ })).toBeEnabled();
});

it("says in the comparison when an online service sends the times of the words", async () => {
  const able = { ...job("recognition"), capabilities: { ...NOTHING, wordTimestamps: true } };
  await startApp({ state: { providers: [{ ...SERVER, services: [able] }] }, commands: { list_local_models: () => [] } });
  render(<CapabilityMatrix service="recognition" />);
  expect(screen.getByText("Word times", { selector: "dt" }).parentElement).toHaveTextContent(
    /Some online services send the times only when you have chosen Accurate\.$/,
  );
});

it("names the providers and downloads that know a language which the chosen one lacks", () => {
  const world = { providers: [LOCAL, OPENAI, DEEPL], models: MODELS, model: null };
  expect(findUnsupported(LOCAL, "recognition", { source: "th", target: "vi" }, world)).toEqual([
    { code: "th", others: [], downloads: ["Model wide"] },
  ]);
  expect(findUnsupported(LOCAL, "recognition", { source: "th", target: "vi" }, { ...world, model: "wide" })).toEqual([]);
  // An unknown list of languages is no reason for a warning.
  expect(findUnsupported(OPENAI, "translation", { source: "th", target: "vi" }, world)).toEqual([]);
  expect(findUnsupported(DEEPL, "translation", { source: null, target: "th" }, world)).toMatchObject([{ code: "th" }]);
});

it("says which languages it tells apart, and asks the user for any other one", async () => {
  const models = [
    localModel("small", "recognition", ["en", "zh-Hans", "zh-Hant"], true),
    localModel("wide", "recognition", ["en", "th"], true),
    localModel("huge", "recognition", ["ru"], false),
  ];
  await open(<SpokenLanguageNote />, { commands: { list_local_models: () => models } });
  const names = await screen.findByRole("button", { name: "3 languages" });
  expect(names.closest("p")).toHaveTextContent(
    "LINGUA finds out by itself which of 3 languages is spoken, and notices when it changes. Choose any other language yourself.",
  );
  await userEvent.click(names);
  // Both ways to write Chinese sound the same.
  expect(screen.getByText("Chinese, English, Thai")).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await act(() => chooseService("recognition", { connectionId: "local", model: "wide" }));
  expect(button("2 languages")).toBeInTheDocument();
});

it("tells before the first download which languages the model will tell apart", async () => {
  const setup = readySetup();
  setup.recognition = notReady("recognition", appError("model_not_installed", "A model is missing."), ["small"]);
  const models = MODELS.map((entry) => ({ ...entry, installed: false }));
  await open(<SpokenLanguageNote />, { commands: { list_local_models: () => models, setup_status: () => setup } });
  await userEvent.click(await screen.findByRole("button", { name: "2 languages" }));
  expect(screen.getByText("English, Vietnamese")).toBeInTheDocument();
});

it("asks for the spoken language when no model that listens can tell it", async () => {
  const european = { ...localModel("european", "recognition", ["en", "ru"], true), detectsLanguage: false };
  const models = [european, localModel("wide", "recognition", ["en", "th"], false)];
  await open(
    <>
      <SpokenLanguageNote />
      <ServiceChoice service="recognition" />
    </>,
    { commands: { list_local_models: () => models } },
  );
  const warning =
    "Your models on this computer cannot tell which language is spoken. Choose the spoken language yourself, or use a model that can: Model wide.";
  expect(await screen.findAllByText(warning)).toHaveLength(2);
  expect(screen.queryByText(/^Detects/)).not.toBeInTheDocument();

  // With the language of the user nothing is wrong, but LINGUA must not promise to follow another one.
  await act(() => updateSection("recognition", { sourceLanguage: "ru" }));
  expect(screen.queryByText(warning)).not.toBeInTheDocument();
  expect(screen.getByText("If the language changes, choose the new one here.")).toBeInTheDocument();
});

it("counts the languages of all installed packs together", () => {
  const pack = (language: string, installed: boolean) =>
    localModel(`quick-${language}`, "quick_translation", [language, "en"], installed);
  const world = { providers: [LOCAL], models: [pack("vi", true), pack("ja", true), pack("th", false)], model: null };
  expect(findUnsupported(LOCAL, "translation", { source: "ja", target: "vi" }, world)).toEqual([]);
  expect(findUnsupported(LOCAL, "translation", { source: "th", target: "vi" }, { ...world, model: "quick" })).toEqual([
    { code: "th", others: [], downloads: ["Model quick-th"] },
  ]);
});

it("offers the quick packs as one choice", async () => {
  const packs = ["vi", "ja", "th"].map((language, index) =>
    localModel(`quick-${language}`, "quick_translation", [language, "en"], index < 2),
  );
  await open(<ServiceChoice service="translation" />, { commands: { list_local_models: () => [...MODELS, ...packs] } });
  (await screen.findByRole("combobox", { name: /^Model/ })).focus();
  await userEvent.keyboard("{Enter}");
  expect(screen.getAllByRole("option")).toHaveLength(3);
  expect(screen.getByText("Always the small packs, 2 packs are installed")).toBeInTheDocument();
  expect(screen.getByText("Glossary")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("option", { name: "Quick translation" }));
  await act(settingsSaved);
  expect(getBackend().settings.translation.service).toEqual({ connectionId: "local", model: "quick" });
  // The packs know only the words of the line.
  expect(screen.getByText("Without: glossary")).toBeInTheDocument();
});

it("leads from a missing key straight to the field for it, or to this computer", async () => {
  const state = notReady("translation", appError("missing_api_key", "OpenAI has no API key."));
  await open(<SetupNeed state={state} />, {
    connections: [HERE, { ...ACCOUNT, hasKey: false, status: "needs_setup" }],
    settings: (settings) => {
      settings.translation.service = { connectionId: "openai", model: null };
    },
  });
  await click("Enter a key");
  expect(screen.getByLabelText("API key")).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  await click("Choose another provider");
  expect(routerStore.getState().entries.at(-1)).toEqual({ page: "settings", section: "translation" });
  await click("Use this computer");
  await act(settingsSaved);
  expect(getBackend().settings.translation.service).toEqual({ connectionId: "local", model: null });
});

it("helps with the provider of the chosen voice, which speaks instead of the one in the list", async () => {
  const [here, german] = [{ connectionId: "local", model: null }, { connectionId: "windows", voiceId: "Katja" }];
  const problem = appError("missing_api_key", "OpenAI has no API key.");
  const speech = { ...notReady("speech", problem), provider: { connectionId: "openai", name: "OpenAI", model: null, isLocal: false } };
  await open(
    <>
      <ServiceChoice service="speech" />
      <SetupNeed state={speech} />
    </>,
    {
      connections: [HERE, { ...ACCOUNT, hasKey: false, status: "needs_setup" }],
      settings: ({ dubbing }) => {
        dubbing.voices = { vi: { connectionId: "openai", voiceId: "nova" }, de: german };
      },
      commands: { setup_status: () => ({ ...readySetup(), speech }) },
    },
  );
  const row = (name: RegExp) => screen.getByRole("radio", { name });
  expect(row(/^This computer/)).toBeChecked();
  expect(row(/^This computer/)).not.toHaveTextContent("Not ready");
  expect(row(/^OpenAI/)).toHaveTextContent("Needs setup");

  await click("Enter a key");
  expect(screen.getByRole("dialog", { name: "Edit OpenAI" })).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await click("Use this computer");
  await act(settingsSaved);
  // The voice would bring its provider back. The voices of other languages stay.
  expect(getBackend().settings.dubbing).toMatchObject({ service: here, voices: { de: german } });
  expect(getBackend().settings.dubbing.voices).not.toHaveProperty("vi");
});

it("downloads the missing models of a job with one click", async () => {
  const state = notReady("recognition", appError("model_not_installed", "A model is missing."), ["wide"]);
  const backend = await open(<SetupNeed state={state} />, { commands: { download_models: () => null } });
  await userEvent.click(await screen.findByRole("button", { name: "Download 500 MB" }));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["wide"] }]);
});

it("names who speaks a language that the voices of this computer lack", async () => {
  const setup = readySetup();
  const problem = appError("unsupported_language", "No voice on this computer speaks Thai.", "Choose a cloud service.");
  setup.speech = notReady("speech", problem);
  await open(<ServiceChoice service="speech" />, {
    settings: (settings) => {
      settings.translation.targetLanguage = "th";
    },
    commands: {
      list_local_models: () => [localModel("voices", "voice", ["en", "vi"], true)],
      setup_status: () => setup,
    },
  });
  const need = screen.getByRole("region", { name: "Voice is not ready." });
  expect(await within(need).findByText(/Providers that support Thai: Azure Speech\.$/)).toBeInTheDocument();
  // The reason is said once, by the backend.
  expect(screen.queryByText(/do not know Thai/)).not.toBeInTheDocument();
});

it("names the rules of a missing voice before its download", async () => {
  const state = notReady("speech", appError("model_not_installed", "A voice is missing."), ["strict"]);
  const strict = testModel("strict", { license: "OpenRAIL-M", licenseUrl: "https://example.com/rules" });
  await open(<SetupNeed state={state} />, { commands: { list_local_models: () => [strict] } });
  expect(await screen.findByRole("link", { name: "rules of use" })).toBeInTheDocument();
});

it("offers the automatic model when the chosen one does not know the language", async () => {
  const setup = readySetup();
  setup.recognition = notReady("recognition", appError("unsupported_language", "Model small does not understand Thai."));
  await open(<ServiceChoice service="recognition" />, {
    settings: (settings) => {
      settings.recognition.sourceLanguage = "th";
      settings.recognition.service = { connectionId: "local", model: "small" };
    },
    commands: { setup_status: () => setup },
  });
  // Said once, by the backend.
  expect(screen.getByText("Model small does not understand Thai.")).toBeInTheDocument();
  expect(screen.queryByText(/The chosen model does not know Thai/)).not.toBeInTheDocument();
  await click("Choose the model automatically");
  await act(settingsSaved);
  expect(getBackend().settings.recognition.service).toEqual({ connectionId: "local", model: null });
});
