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
import { OverlayControls } from "./overlay-controls";

afterEach(disconnect);

interface Start {
  compact?: boolean;
  change?: (settings: Settings) => void;
  commands?: Record<string, () => unknown>;
}

async function open({ compact, change, commands }: Start = {}) {
  const settings = defaultSettings();
  change?.(settings);
  const backend = await startApp({ state: { settings }, commands });
  render(<OverlayControls compact={compact} />, { wrapper: TooltipProvider });
  return backend;
}

it("lets clicks through only while the window is locked, and names the way back", async () => {
  await open();
  const clicks = () => screen.getByRole("switch", { name: "Let clicks through" });
  expect(clicks()).toBeDisabled();
  await userEvent.click(screen.getByRole("switch", { name: "Lock its position" }));
  await userEvent.click(clicks());
  await act(settingsSaved);
  expect(getBackend().settings.overlay).toMatchObject({ locked: true, clickThrough: true });
  expect(clicks()).toHaveAccessibleDescription(/Ctrl.*Shift.*K.*unlocks it again/);
});

it("warns before clicks go through when there is no shortcut to come back", async () => {
  await open({
    change: (settings) => {
      settings.overlay.locked = true;
      settings.shortcuts = [];
    },
  });
  expect(screen.getByRole("switch", { name: "Let clicks through" })).toHaveAccessibleDescription(/Unlock it here, or in the menu of the LINGUA icon/);
});

it("brings the subtitle window back to its first place", async () => {
  const backend = await open({ compact: true, commands: { reset_overlay_position: () => null } });
  await userEvent.click(screen.getByRole("button", { name: "Reset position" }));
  await waitFor(() => expect(backend.argsOf("reset_overlay_position")).toHaveLength(1));
  // The button is usable again as soon as the window has moved.
  await waitFor(() => expect(screen.getByRole("button", { name: "Reset position" })).toBeEnabled());
});
