import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { settingsSaved, updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings } from "@/types";
import { isDefault } from "./appearance";
import { SubtitleAppearance, SubtitleQuickSettings } from "./SubtitleAppearance";
import { SubtitleStage } from "./SubtitleStage";

afterEach(disconnect);

async function open(element: React.ReactElement, change: (settings: Settings) => void = () => {}) {
  const settings = defaultSettings();
  change(settings);
  const backend = await startApp({ state: { settings } });
  const { container } = render(
    <TooltipProvider>
      {element}
      <Toaster />
    </TooltipProvider>,
  );
  return { backend, container };
}

const subtitles = () => getBackend().settings.subtitles;

it("shows a size in the preview while the slider moves and saves it only on release", async () => {
  const { backend, container } = await open(
    <>
      <SubtitleStage />
      <SubtitleQuickSettings />
    </>,
  );
  const size = () => container.querySelector<HTMLElement>(".subtitles")?.style.getPropertyValue("--font-size");
  const slider = screen.getByRole("slider", { name: "Text size" });
  const track = slider.parentElement?.parentElement as HTMLElement;
  // There is no layout here, so every point of the track is its left end.
  track.hasPointerCapture = () => true;
  expect(size()).toBe("30px");

  fireEvent.pointerDown(track);
  expect(size()).toBe("14px");
  expect(backend.argsOf("update_settings")).toHaveLength(0);

  fireEvent.pointerUp(track);
  await act(settingsSaved);
  expect(size()).toBe("14px");
  expect(subtitles().fontSize).toBe(14);
});

it("switches between presets, and brings back a look of the user's own", async () => {
  await open(<SubtitleAppearance />, (settings) => {
    settings.subtitles.textColor = "#A8F0E6";
  });
  const presets = within(screen.getByRole("radiogroup", { name: "Preset" }));
  expect(presets.getByRole("radio", { name: "Custom" })).toBeChecked();

  await userEvent.click(presets.getByRole("radio", { name: "Cinema" }));
  await act(settingsSaved);
  expect(presets.getByRole("radio", { name: "Cinema" })).toBeChecked();
  expect(presets.queryByRole("radio", { name: "Custom" })).toBeNull();
  expect(subtitles().textColor).toBe("#FFE27A");

  await act(() => updateSection("subtitles", { fontSize: 44 }));
  await userEvent.click(await screen.findByRole("button", { name: "Undo" }));
  await act(settingsSaved);
  expect(subtitles()).toMatchObject({ textColor: "#A8F0E6", fontSize: 44 });
});

it("resets everything to the default", async () => {
  await open(<SubtitleAppearance />, (settings) => {
    settings.subtitles = { ...settings.subtitles, fontSize: 60, align: "left", delayMs: 900 };
  });
  await userEvent.click(screen.getByRole("button", { name: "Reset to default" }));
  await act(settingsSaved);
  expect(isDefault(subtitles())).toBe(true);
  expect(subtitles()).toMatchObject({ fontSize: 30, align: "center", delayMs: 0 });
  expect(screen.getByRole("button", { name: "Reset to default" })).toBeDisabled();
});

it("takes over a weight that the new font has", async () => {
  await open(<SubtitleAppearance />);
  screen.getByRole("combobox", { name: /^Font/ }).focus();
  await userEvent.keyboard("{Enter}");
  await userEvent.click(screen.getByRole("option", { name: /Arial/ }));
  await act(settingsSaved);
  expect(subtitles()).toMatchObject({ fontFamily: "Arial", fontWeight: 700 });
});

it("explains an empty preview and offers the way out", async () => {
  await open(<SubtitleStage />, (settings) => {
    settings.features = { originalSubtitles: false, translatedSubtitles: false, voice: true };
  });
  await userEvent.click(screen.getByRole("button", { name: "Show translated subtitles" }));
  await act(settingsSaved);
  expect(getBackend().settings.features.translatedSubtitles).toBe(true);
  expect(screen.queryByText(/All subtitles are switched off/)).toBeNull();
});
