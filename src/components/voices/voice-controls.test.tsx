import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings } from "@/types";
import { testConnection, testProvider, testVoice } from "./testVoice";
import { DEFAULT_PAUSE_MS, DEFAULT_TUNING, VoiceControls } from "./voice-controls";

afterEach(disconnect);

async function open(change: (settings: Settings) => void = () => {}) {
  const settings = defaultSettings();
  change(settings);
  await startApp({
    state: {
      settings,
      connections: [testConnection("local", "local"), testConnection("eleven", "eleven_labs")],
      providers: [testProvider("local"), testProvider("eleven_labs", { stability: true, similarity: true })],
    },
    commands: {
      list_voices: () => [
        testVoice("local", "Calm"),
        testVoice("eleven", "Plain"),
        testVoice("eleven", "Actor", { styles: ["50%", "very-sad"] }),
      ],
      list_local_models: () => [],
    },
  });
  render(<VoiceControls compact />, { wrapper: TooltipProvider });
  await screen.findByRole("button", { name: /Listen to/ });
}

const use = (voiceId: string) => (settings: Settings) => {
  settings.dubbing.voices = { vi: { connectionId: "eleven", voiceId } };
};
const sliders = () => screen.getAllByRole("slider").map((slider) => slider.getAttribute("aria-labelledby")).length;

it("shows only what the provider of the voice supports", async () => {
  await open();
  expect(sliders()).toBe(4);
  expect(screen.queryByRole("slider", { name: "Stability" })).not.toBeInTheDocument();
  expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
});

it("shows stability and similarity for a provider that has them, and styles for a voice that has them", async () => {
  await open(use("Plain"));
  expect(screen.getByRole("slider", { name: "Stability" })).toBeInTheDocument();
  expect(screen.getByRole("slider", { name: "Similarity" })).toBeInTheDocument();
  expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
});

it("saves a style as the provider names it", async () => {
  await open(use("Actor"));
  await userEvent.click(screen.getByRole("combobox", { name: /Style/ }));
  await userEvent.click(screen.getByRole("option", { name: "Very sad" }));
  expect(getBackend().settings.dubbing.tuning.style).toBe("very-sad");
});

it("changes one value and sets everything back", async () => {
  await open();
  const reset = screen.getByRole("button", { name: "Reset the voice controls" });
  expect(reset).toHaveAttribute("aria-disabled", "true");
  screen.getByRole("slider", { name: "Speed" }).focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(getBackend().settings.dubbing.tuning).toEqual({ ...DEFAULT_TUNING, speed: 1.05 });
  await waitFor(() => expect(reset).not.toHaveAttribute("aria-disabled"));
  await userEvent.click(reset);
  await act(settingsSaved);
  expect(getBackend().settings.dubbing.tuning).toEqual(DEFAULT_TUNING);
});

it("resets to the values that the backend starts with", () => {
  const { tuning, pauseMs } = defaultSettings().dubbing;
  expect({ tuning, pauseMs }).toEqual({ tuning: DEFAULT_TUNING, pauseMs: DEFAULT_PAUSE_MS });
});
