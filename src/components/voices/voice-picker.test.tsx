import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings, VoiceRef } from "@/types";
import { giveElementsASize, testConnection, testModel, testProvider, testVoice } from "./testVoice";
import { LanguageVoicePicker, VoicePicker } from "./voice-picker";

beforeAll(giveElementsASize);
afterEach(disconnect);

const VOICES = [
  testVoice("local", "Calm"),
  testVoice("local", "Piper", { languages: ["vi"], installed: false, modelId: "piper" }),
  testVoice("azure", "Hoài My", { languages: ["vi"], favorite: true }),
  testVoice("azure", "Zoe", { languages: ["en"] }),
  testVoice("silent", "Somchai", { languages: ["th"], installed: false, modelId: "piper" }),
  testVoice("account", "Rachel", { languages: ["en"] }),
];

async function open(
  change: Partial<Parameters<typeof VoicePicker>[0]> = {},
  chosen?: VoiceRef,
  adjust: (settings: Settings) => void = () => {},
) {
  const settings = defaultSettings();
  adjust(settings);
  if (chosen) settings.dubbing.voices = { vi: chosen };
  const backend = await startApp({
    state: {
      settings,
      providers: [testProvider("windows"), testProvider("eleven_labs", {}, ["flash", "v4"])],
      connections: [
        testConnection("local", "local", { name: "This computer" }),
        testConnection("azure", "azure_speech", { name: "Azure" }),
        testConnection("keyless", "eleven_labs", { name: "ElevenLabs", status: "needs_setup", hasKey: false }),
        testConnection("silent", "windows", { name: "Windows voices" }),
        testConnection("account", "eleven_labs", { name: "My account" }),
        testConnection("kokoro", "open_ai_compatible", {
          name: "Kokoro server",
          models: { recognition: null, translation: null, speech: "kokoro" },
        }),
      ],
    },
    commands: {
      list_voices: () => VOICES,
      list_local_models: () => [testModel("piper", { name: "Piper" })],
      preview_voice: () => null,
      download_models: () => null,
      set_favorite_voice: () => null,
    },
  });
  const onChange = vi.fn();
  const isBound = Object.keys(change).length === 0;
  render(
    isBound ? (
      <LanguageVoicePicker label="Voice" />
    ) : (
      <VoicePicker label="Voice" language="vi" value={null} onChange={onChange} {...change} />
    ),
    { wrapper: TooltipProvider },
  );
  return { backend, onChange };
}

const openList = () => userEvent.click(screen.getByRole("combobox", { name: "Voice" }));
const options = () => screen.getAllByRole("option").map((option) => option.querySelector("p")?.textContent);

it("offers automatic, favourites and the voices of the language, and saves the choice", async () => {
  await open();
  await openList();
  await waitFor(() => expect(options()).toEqual(["Automatic", "Hoài My", "Calm", "Piper"]));
  await userEvent.keyboard("hoai{Enter}");
  await act(settingsSaved);
  expect(getBackend().settings.dubbing.voices).toEqual({ vi: { connectionId: "azure", voiceId: "Hoài My" } });
  expect(screen.getByRole("combobox", { name: "Voice" })).toHaveTextContent("Hoài My");
});

it("finds voices by the provider that their rows name", async () => {
  await open({ automatic: true, connectionId: "local" });
  await openList();
  await userEvent.keyboard("this computer");
  await waitFor(() => expect(options()).toEqual(["Calm", "Piper"]));
});

it("goes back to automatic with the keyboard", async () => {
  await open({}, { connectionId: "local", voiceId: "Calm" });
  await openList();
  await screen.findByRole("option", { name: /Calm/, selected: true });
  await userEvent.keyboard("{ArrowUp}{ArrowUp}{Enter}");
  await act(settingsSaved);
  expect(getBackend().settings.dubbing.voices).toEqual({});
});

it("listens to the highlighted voice without choosing it", async () => {
  const { backend, onChange } = await open({ automatic: true });
  await openList();
  await userEvent.keyboard("calm{Control>}{Enter}{/Control}");
  await waitFor(() =>
    expect(backend.argsOf("preview_voice")).toEqual([
      { voice: { connectionId: "local", voiceId: "Calm" }, language: "vi", text: null },
    ]),
  );
  expect(onChange).not.toHaveBeenCalled();
});

it("offers the download of a voice that is not here yet, and does not choose it", async () => {
  const { backend, onChange } = await open({ automatic: true });
  await openList();
  await userEvent.keyboard("piper{Enter}");
  expect(onChange).not.toHaveBeenCalled();
  expect(screen.getByRole("option", { name: /Piper/ })).toHaveAttribute("aria-disabled", "true");
  await userEvent.click(screen.getByRole("button", { name: "Download Piper (64 MB)" }));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["piper"] }]);
});

it("takes the id of a voice for a server that has no list", async () => {
  const { onChange } = await open({ automatic: true });
  await openList();
  await userEvent.keyboard("af_sky{Enter}");
  expect(onChange).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ connectionId: "kokoro", voiceId: "af_sky" }));
});

it("offers only the voices of one connection when it is asked to", async () => {
  await open({ connectionId: "azure" });
  await openList();
  await waitFor(() => expect(options()).toEqual(["Hoài My"]));
  await userEvent.keyboard("af_sky");
  expect(screen.queryByRole("option")).not.toBeInTheDocument();
  expect(screen.getByText("No voice matches “af_sky”")).toBeInTheDocument();
});

it.each([
  [{ connectionId: "local", voiceId: "Piper" }, "This voice has to be downloaded first."],
  [{ connectionId: "azure", voiceId: "Zoe" }, "This voice does not speak Vietnamese."],
  [{ connectionId: "account", voiceId: "Rachel" }, "This voice does not speak Vietnamese with the chosen model."],
  [{ connectionId: "azure", voiceId: "Gone" }, "Azure does not offer this voice any more."],
  [{ connectionId: "keyless", voiceId: "x" }, "ElevenLabs is not set up yet, so it cannot speak."],
  [{ connectionId: "deleted", voiceId: "x" }, "The provider of this voice was removed. Choose another voice."],
])("says why the chosen voice %o cannot speak", async (chosen, problem) => {
  await open({}, chosen);
  expect(await screen.findByText(problem)).toBeInTheDocument();
});

it.each([
  ["silent", "Windows voices has no voice for Vietnamese. Choose another provider for the voice, or another language."],
  ["account", "My account has no voice for Vietnamese. Choose another model for the voice, another provider, or another language."],
  ["kokoro", "Kokoro server does not list its voices. Type the id of one."],
])("says why there is no automatic voice of %s", async (connectionId, problem) => {
  await open({}, undefined, (settings) => {
    settings.dubbing.service.connectionId = connectionId;
  });
  expect(await screen.findByText(problem)).toBeInTheDocument();
});

it("offers the download when the automatic voice is not here yet", async () => {
  await open({}, undefined, (settings) => {
    settings.translation.targetLanguage = "th";
    settings.dubbing.service.connectionId = "silent";
  });
  expect(await screen.findByText("A voice for Thai has to be downloaded first.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Download Piper (64 MB)" })).toBeInTheDocument();
});

it("does not blame a provider that the privacy settings switch off", async () => {
  await open({}, { connectionId: "azure", voiceId: "Gone" }, (settings) => {
    settings.privacy.localOnly = true;
  });
  expect(await screen.findByText("Azure is an online service, and you have switched those off.")).toBeInTheDocument();
});

it("accepts an unlisted voice of a server without a list", async () => {
  await open({}, { connectionId: "kokoro", voiceId: "af_sky" });
  expect(await screen.findByRole("button", { name: "Listen to af_sky" })).toBeInTheDocument();
  expect(screen.queryByText(/does not offer/)).not.toBeInTheDocument();
});
