import { act, configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { giveElementsASize, testConnection, testModel, testProvider, testSpeaker, testVoice } from "@/components/voices/testVoice";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings, Voice } from "@/types";
import VoicesPage from ".";

// On a computer that is busy with something else, one search by role can take a second.
configure({ asyncUtilTimeout: 10_000 });
beforeAll(() => {
  giveElementsASize();
  Element.prototype.scrollTo = () => {};
});
afterEach(disconnect);

const VOICES = [
  testVoice("local", "Calm", { languages: ["vi", "en"] }),
  testVoice("local", "Deep", { languages: ["vi"], favorite: true }),
  testVoice("windows", "An", { languages: ["vi", "en"], favorite: true }),
];

interface Options {
  voices?: Voice[];
  settings?: (settings: Settings) => void;
  running?: boolean;
}

async function open({ voices = VOICES, settings: change, running }: Options = {}) {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  change?.(settings);
  const backend = await startApp({
    state: {
      settings,
      providers: [testProvider("local"), testProvider("windows"), testProvider("eleven_labs")],
      connections: [
        testConnection("local", "local", { name: "This computer" }),
        testConnection("windows", "windows", { name: "Windows voices" }),
        testConnection("cloud", "eleven_labs", { name: "ElevenLabs", hasKey: false, status: "needs_setup" }),
      ],
      ...(running && { status: exampleStatus("listening"), speakers: [testSpeaker(1, { sessionId: "s1", name: "Mara" })] }),
    },
    commands: { list_voices: () => voices, list_local_models: () => [testModel("campplus", { kind: "speaker_identification", installed: true })] },
  });
  render(<VoicesPage />, { wrapper: TooltipProvider });
  await waitFor(() => expect(backend.argsOf("list_voices")).not.toHaveLength(0));
  return backend;
}

const sidebar = () => within(screen.getByRole("complementary", { name: "Your voices" }));
const saved = async () => {
  await act(settingsSaved);
  return getBackend().settings;
};

it("shows who speaks the target language, and follows a choice in the library", async () => {
  await open();
  const automatic = await screen.findByRole("article", { name: "Deep" });
  expect(automatic).toHaveTextContent("Automatic choice");
  expect(sidebar().getByRole("region", { name: "Voice for Vietnamese" })).toHaveTextContent("Deep");
  await userEvent.click(within(screen.getByRole("article", { name: "An" })).getByRole("button", { name: "Use for Vietnamese" }));
  expect((await saved()).dubbing.voices).toEqual({ vi: { connectionId: "windows", voiceId: "An" } });
  expect(sidebar().getByRole("region", { name: "Voice for Vietnamese" })).toHaveTextContent("Windows voices");
  expect(screen.queryByText("Automatic choice")).not.toBeInTheDocument();
});

it("takes the automatic voice from another provider", async () => {
  await open();
  await userEvent.click(await screen.findByRole("combobox", { name: /Automatic takes a voice of/ }));
  await userEvent.click(await screen.findByRole("option", { name: /Windows voices/ }));
  expect((await saved()).dubbing.service).toEqual({ connectionId: "windows", model: null });
  expect(screen.getByRole("article", { name: "An" })).toHaveTextContent("Automatic choice");
});

it("shows the voice of another language and leads back", async () => {
  await open({
    settings: ({ dubbing }) => {
      dubbing.voices["en"] = { connectionId: "windows", voiceId: "An" };
    },
  });
  await userEvent.click(await sidebar().findByRole("button", { name: /English/ }));
  expect(sidebar().getByRole("region", { name: "Voice for English" })).toHaveTextContent("You translate into Vietnamese at the moment.");
  expect(screen.queryByRole("article", { name: "Deep" })).not.toBeInTheDocument();
  expect(screen.getByRole("complementary", { name: "Your voices" })).toHaveFocus();
  await userEvent.click(screen.getByRole("button", { name: "Show the voice for Vietnamese" }));
  expect(await screen.findByRole("article", { name: "Deep" })).toBeInTheDocument();
});

it("says who speaks while the provider of the chosen voice is not ready", async () => {
  await open({
    settings: ({ dubbing }) => {
      dubbing.voices["vi"] = { connectionId: "cloud", voiceId: "gone" };
    },
  });
  expect(await screen.findByText("ElevenLabs is not set up yet, so it cannot speak.")).toBeInTheDocument();
  expect(screen.getByText("Until then, Deep speaks.")).toBeInTheDocument();
});

it("compares the current voice with the favourites", async () => {
  await open();
  await userEvent.click(await sidebar().findByRole("button", { name: "Compare with other voices" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Compare voices" }));
  expect(dialog.getAllByRole("button", { name: /^Listen to/ }).map((button) => button.getAttribute("aria-label"))).toEqual([
    "Listen to Deep",
    "Listen to An",
  ]);
});

it("offers the voices of the speakers while a session speaks", async () => {
  await open({
    running: true,
    settings: ({ features }) => {
      features.voice = true;
    },
  });
  expect(await sidebar().findByRole("combobox", { name: /Voice of Mara/ })).toBeInTheDocument();
  await userEvent.click(sidebar().getByRole("switch", { name: "Translated voice" }));
  expect((await saved()).features.voice).toBe(false);
  expect(sidebar().queryByRole("combobox", { name: /Voice of Mara/ })).not.toBeInTheDocument();
});

it("leaves the page to the library when there is no voice at all", async () => {
  await open({ voices: [] });
  expect(await screen.findByText("No voices yet")).toBeInTheDocument();
  expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
});

it("leads to the voices of Windows and shows the new ones afterwards", async () => {
  const backend = await open();
  await userEvent.click(await sidebar().findByRole("button", { name: "Open Windows settings" }));
  expect(backend.argsOf("open_url")).toEqual([{ url: "ms-settings:speech" }]);
  const before = backend.argsOf("list_voices").length;
  act(() => void window.dispatchEvent(new Event("focus")));
  await waitFor(() => expect(backend.argsOf("list_voices")).toHaveLength(before + 1));
});
