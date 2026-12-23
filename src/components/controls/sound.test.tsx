import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { AudioApp, AudioDevice, AudioSettings } from "@/types";
import { CaptureSourceSetting } from "./capture-source";
import { OriginalSoundSetting, OutputDeviceSetting } from "./playback";

afterEach(disconnect);

const device = (id: string, name: string, change: Partial<AudioDevice> = {}): AudioDevice => ({
  id,
  name,
  kind: "playback",
  formFactor: "speakers",
  isDefault: false,
  sampleRate: 48_000,
  channels: 2,
  ...change,
});
const app = (processId: number, name: string, executable: string, change: Partial<AudioApp> = {}): AudioApp => ({
  processId,
  name,
  executable,
  icon: null,
  deviceName: null,
  isActive: false,
  peak: 0,
  volume: 1,
  muted: false,
  ...change,
});

const DEVICES = [
  device("speakers", "Speakers", { isDefault: true }),
  device("headphones", "Headphones"),
  device("mic", "Desk microphone", { kind: "recording", formFactor: "microphone", isDefault: true }),
];
const APPS = [app(10, "Edge", "msedge.exe", { isActive: true, peak: 0.4 }), app(20, "Firefox", "firefox.exe", { muted: true })];

async function open(audio: Partial<AudioSettings> = {}, options: Parameters<typeof startApp>[0] = {}) {
  const settings = defaultSettings();
  Object.assign(settings.audio, audio);
  return startApp({
    state: { settings, ...options.state },
    commands: { list_audio_devices: () => DEVICES, list_audio_apps: () => APPS, ...options.commands },
  });
}

const show = (element: React.ReactElement) => render(element, { wrapper: TooltipProvider });
const source = () => screen.getByRole("button", { name: /Listen to/ });
const audio = () => getBackend().settings.audio;

it("listens to one application, and asks for the list again when it is opened", async () => {
  const backend = await open();
  show(<CaptureSourceSetting />);
  await userEvent.click(source());
  expect(backend.argsOf("list_audio_apps")).toHaveLength(2);
  await userEvent.click(await screen.findByRole("menuitemradio", { name: /Edge/ }));
  await act(settingsSaved);
  expect(audio().source).toEqual({ type: "application", processId: 10, executable: "msedge.exe", name: "Edge" });
  expect(source()).toHaveTextContent("Edge");
  expect(screen.getByText(/Only Edge/)).toBeInTheDocument();
});

it("keeps devices and microphones apart and says what cannot be heard", async () => {
  await open();
  show(<CaptureSourceSetting />);
  await userEvent.click(source());
  const names = (group: string) =>
    within(screen.getByRole("group", { name: new RegExp(group) }))
      .getAllByRole("menuitemradio")
      .map((item) => item.textContent);
  await screen.findByRole("menuitemradio", { name: /Edge/ });
  expect(names("One playback device")).toEqual(["SpeakersDefault", "Headphones"]);
  expect(names("Microphone")).toEqual(["Default microphoneDesk microphone", "Desk microphone"]);
  expect(screen.getByRole("menuitemradio", { name: /Firefox/ })).toHaveTextContent("LINGUA cannot hear it");
});

it("finds an application again that was restarted, and still names one that is closed", async () => {
  await open({ source: { type: "application", processId: 99, executable: "MSEdge.exe", name: "Edge" } });
  const view = show(<CaptureSourceSetting />);
  await userEvent.click(source());
  expect(await screen.findByRole("menuitemradio", { name: /Edge/ })).toBeChecked();
  view.unmount();

  await open({ source: { type: "application", processId: 99, executable: "vlc.exe", name: "VLC" } });
  show(<CaptureSourceSetting />);
  await userEvent.click(source());
  expect(await screen.findByRole("menuitemradio", { name: /VLC.*Not open/ })).toBeChecked();
});

it("offers another try when a list cannot be loaded, also with the keyboard", async () => {
  let failing = true;
  await open({}, {
    commands: {
      list_audio_apps: () => {
        if (failing) throw appError("internal", "The applications could not be read.");
        return APPS;
      },
    },
  });
  show(<CaptureSourceSetting />);
  source().focus();
  await userEvent.keyboard("{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("The applications could not be read.");
  failing = false;
  await userEvent.keyboard("{ArrowDown}");
  expect(screen.getByRole("menuitem", { name: "Try again" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(await screen.findByRole("menuitemradio", { name: /Edge/ })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("tells that the engine had to take another source, but only during a session", async () => {
  const warning = "LINGUA listens to all applications instead.";
  const capture = { source: { type: "system" as const }, label: "All applications", excludesOwnVoice: true, warning };
  await open({}, { state: { status: exampleStatus("listening", { capture }) } });
  const view = show(<CaptureSourceSetting />);
  expect(screen.getByText(warning)).toBeInTheDocument();
  view.unmount();
  await open({}, { state: { status: exampleStatus("idle", { capture }) } });
  show(<CaptureSourceSetting />);
  expect(screen.queryByText(warning)).toBeNull();
});

it("plays the voice on another device and warns when that one is gone", async () => {
  await open({ outputDeviceId: "gone" });
  show(<OutputDeviceSetting />);
  expect(await screen.findByText(/This device is not connected/)).toBeInTheDocument();
  screen.getByRole("combobox", { name: /Play the voice on/ }).focus();
  await userEvent.keyboard("{Enter}");
  const options = screen.getAllByRole("option").map((option) => option.textContent);
  expect(options).toEqual(["Windows defaultNow: Speakers", "Speakers", "Headphones", "Unknown device"]);
  await userEvent.click(screen.getByRole("option", { name: "Headphones" }));
  await act(settingsSaved);
  expect(audio().outputDeviceId).toBe("headphones");
  expect(screen.queryByText(/This device is not connected/)).toBeNull();
});

it("says that the original keeps its volume while there is no translated voice", async () => {
  await open();
  show(<OriginalSoundSetting compact />);
  const hint = /only matters while the translated voice is switched on/;
  expect(screen.getByText(hint)).toBeInTheDocument();
  await act(() => updateSection("features", { voice: true }));
  expect(screen.queryByText(hint)).toBeNull();
});

it("offers the level only while the original is lowered, and nothing for a microphone", async () => {
  await open();
  const view = show(<OriginalSoundSetting />);
  expect(screen.getByRole("slider", { name: "Lowered volume" })).toHaveAttribute("aria-valuetext", "20%");
  screen.getByRole("slider").focus();
  await userEvent.keyboard("{ArrowRight}");
  await userEvent.click(screen.getByRole("radio", { name: "Mute" }));
  await act(settingsSaved);
  expect(audio()).toMatchObject({ originalAudio: "mute", duckLevel: 0.25 });
  expect(screen.queryByRole("slider")).toBeNull();
  view.unmount();

  await open({ source: { type: "microphone", deviceId: null } });
  show(<OriginalSoundSetting />);
  for (const choice of screen.getAllByRole("radio")) expect(choice).toBeDisabled();
});
