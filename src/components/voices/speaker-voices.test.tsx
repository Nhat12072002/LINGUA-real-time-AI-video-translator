import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Settings, SpeakerProfile } from "@/types";
import { SpeakerVoices } from "./speaker-voices";
import { giveElementsASize, testConnection, testModel, testSpeaker, testVoice } from "./testVoice";

vi.mock("sonner", () => ({ toast: { info: vi.fn(), success: vi.fn(), warning: vi.fn(), error: vi.fn() } }));

beforeAll(giveElementsASize);
afterEach(disconnect);

interface Options {
  speakers?: SpeakerProfile[];
  settings?: (settings: Settings) => void;
  update?: (args: Record<string, unknown>) => unknown;
  speakerModel?: boolean;
}

async function open({ speakers = [], settings: change, update = () => null, speakerModel = true }: Options = {}) {
  const settings = defaultSettings();
  settings.features.voice = true;
  change?.(settings);
  const speech = { connectionId: "azure", name: "Azure", model: null, isLocal: false };
  const backend = await startApp({
    state: {
      settings,
      speakers,
      status: exampleStatus("listening", { speech }),
      connections: [testConnection("local", "local"), testConnection("azure", "azure_speech")],
    },
    commands: {
      list_voices: () => [testVoice("local", "Calm"), testVoice("azure", "Hoài My"), testVoice("azure", "Nam Minh")],
      list_local_models: () => [testModel("campplus", { kind: "speaker_identification", installed: speakerModel })],
      update_speaker: update,
    },
  });
  render(<SpeakerVoices />, { wrapper: TooltipProvider });
  return backend;
}

const name = () => screen.getByRole("textbox", { name: "Name of speaker 1" });

it("renames a speaker with Enter, and Escape takes a change back", async () => {
  const backend = await open({ speakers: [testSpeaker(1, { name: "Mara" })] });
  await userEvent.type(name(), "x{Escape}");
  expect(name()).toHaveValue("Mara");
  await userEvent.tab();
  expect(backend.argsOf("update_speaker")).toHaveLength(0);
  await userEvent.clear(name());
  await userEvent.type(name(), " Linh {Enter}");
  expect(backend.argsOf("update_speaker")).toEqual([{ id: "speaker-1", patch: { name: "Linh" } }]);
});

it("keeps the new name in the field when it cannot be saved", async () => {
  await open({
    speakers: [testSpeaker(1)],
    update: () => {
      throw appError("database", "The name could not be saved.");
    },
  });
  await userEvent.type(name(), "Linh{Enter}");
  expect(name()).toHaveValue("Linh");
});

it("gives a speaker a voice of the provider that speaks in this session", async () => {
  const backend = await open({ speakers: [testSpeaker(1)] });
  await userEvent.click(screen.getByRole("combobox", { name: "Voice of Speaker 1" }));
  // A voice of another provider would be ignored by the running session.
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(3));
  await userEvent.click(screen.getByRole("option", { name: /Nam Minh/ }));
  await userEvent.click(screen.getByRole("combobox", { name: "Voice of Speaker 1" }));
  await userEvent.click(await screen.findByRole("option", { name: /Automatic/ }));
  expect(backend.argsOf("update_speaker")).toEqual([
    { id: "speaker-1", patch: { voice: { connectionId: "azure", voiceId: "Nam Minh" } } },
    { id: "speaker-1", patch: { automaticVoice: true } },
  ]);
});

it("shows an automatic voice only while voices are assigned, a chosen one always", async () => {
  const voice = { connectionId: "azure", voiceId: "Hoài My" };
  await open({ speakers: [testSpeaker(1, { voice }), testSpeaker(2, { voice, voiceLocked: true })] });
  const voiceOf = (number: number) => screen.getByRole("combobox", { name: `Voice of Speaker ${number}` });
  await waitFor(() => expect(voiceOf(1)).toHaveTextContent("Hoài My"));
  await userEvent.click(screen.getByRole("switch", { name: "A voice for every speaker" }));
  expect(getBackend().settings.dubbing.autoAssign).toBe(false);
  expect(voiceOf(1)).toHaveTextContent("Same voice for all");
  expect(voiceOf(2)).toHaveTextContent("Hoài My");
});

it("takes a chosen voice back while nobody gets one automatically", async () => {
  const voice = { connectionId: "azure", voiceId: "Hoài My" };
  const backend = await open({
    speakers: [testSpeaker(1, { voice, voiceLocked: true }), testSpeaker(2)],
    settings: (settings) => {
      settings.dubbing.autoAssign = false;
    },
  });
  await userEvent.click(screen.getByRole("combobox", { name: "Voice of Speaker 1" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Automatic.*The voice of the language/ }));
  expect(backend.argsOf("update_speaker")).toEqual([{ id: "speaker-1", patch: { automaticVoice: true } }]);
  // This speaker has nothing to take back.
  await userEvent.click(screen.getByRole("combobox", { name: "Voice of Speaker 2" }));
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(2));
});

it("leads out of every state in which nobody would appear", async () => {
  await open({
    speakerModel: false,
    settings: (settings) => {
      settings.features.voice = false;
      settings.recognition.identifySpeakers = false;
    },
  });
  await userEvent.click(screen.getByRole("button", { name: "Tell speakers apart" }));
  expect(getBackend().settings.recognition.identifySpeakers).toBe(true);
  await userEvent.click(screen.getByRole("button", { name: "Switch voice on" }));
  expect(getBackend().settings.features.voice).toBe(true);
  expect(await screen.findByRole("button", { name: "Download campplus (64 MB)" })).toBeInTheDocument();
  await act(async () => {});
});
