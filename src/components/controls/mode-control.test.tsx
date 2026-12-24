import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { getBackend } from "@/stores/backend";
import { receiveSettings, settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { OutputFeatures } from "@/types";
import { ModeControl } from "./mode-control";

afterEach(disconnect);

const features = (original: boolean, translated: boolean, voice: boolean): OutputFeatures => ({
  originalSubtitles: original,
  translatedSubtitles: translated,
  voice,
});

describe.each([{ compact: false }, { compact: true }])("the mode with $compact as compact", ({ compact }) => {
  async function open(start: OutputFeatures) {
    const settings = { ...defaultSettings(), features: start };
    await startApp({ state: { settings } });
    render(<ModeControl compact={compact} />);
  }
  const mode = () => screen.getAllByRole("radio").find((radio) => radio.getAttribute("aria-checked") === "true");
  const saved = async () => {
    await act(settingsSaved);
    return getBackend().settings.features;
  };

  it("sets the switches with a mode and marks the mode that the switches make", async () => {
    await open(features(true, true, false));
    await userEvent.click(screen.getByRole("radio", { name: "Voice" }));
    expect(await saved()).toEqual(features(false, false, true));
    await userEvent.click(screen.getByRole("switch", { name: "Translated subtitles" }));
    expect(await saved()).toEqual(features(false, true, true));
    expect(mode()).toHaveAccessibleName("Both");
    await userEvent.click(screen.getByRole("switch", { name: "Translated voice" }));
    expect(mode()).toHaveAccessibleName("Subtitles");
  });

  it("keeps the languages that the user reads when the voice is added", async () => {
    await open(features(false, true, false));
    await userEvent.click(screen.getByRole("radio", { name: "Both" }));
    expect(await saved()).toEqual(features(false, true, true));
  });

  it("comes back from the voice to the languages that the user reads", async () => {
    await open(features(false, true, false));
    await userEvent.click(screen.getByRole("radio", { name: "Voice" }));
    await userEvent.click(screen.getByRole("radio", { name: "Both" }));
    expect(await saved()).toEqual(features(false, true, true));
    // The shortcut for the mode changes the settings without this page.
    await act(() => receiveSettings({ ...defaultSettings(), features: features(false, false, true) }));
    await userEvent.click(screen.getByRole("radio", { name: "Subtitles" }));
    expect(await saved()).toEqual(features(false, true, false));
  });

  it("shows both languages when it does not know what the user reads", async () => {
    await open(features(false, false, true));
    await userEvent.click(screen.getByRole("radio", { name: "Subtitles" }));
    expect(await saved()).toEqual(features(true, true, false));
  });

  it("does not let the last result be switched off, and says why", async () => {
    await open(features(false, false, true));
    const last = screen.getByRole("switch", { name: "Translated voice" });
    expect(last).toBeDisabled();
    expect(last).toHaveAccessibleDescription(/Switch on another one first/);
    expect(screen.getByRole("switch", { name: "Original subtitles" })).toBeEnabled();
  });
});
