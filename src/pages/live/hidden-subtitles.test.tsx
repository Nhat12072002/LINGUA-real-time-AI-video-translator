import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings } from "@/types";
import { HiddenSubtitles } from "./hidden-subtitles";

afterEach(disconnect);

const withWindow = (visible: boolean): Settings => {
  const settings = defaultSettings();
  return { ...settings, overlay: { ...settings.overlay, visible } };
};

const showPage = () =>
  render(
    <TooltipProvider>
      <HiddenSubtitles />
    </TooltipProvider>,
  );

/** Opens the page during a session. */
async function open(settings = withWindow(false), status = exampleStatus("listening")) {
  const { emit, argsOf } = await startApp({ state: { settings, status } });
  showPage();
  return {
    argsOf,
    user: userEvent.setup(),
    setWindow: (visible: boolean) => act(() => emit({ type: "settings", settings: withWindow(visible) })),
    setStatus: (next: typeof status) => act(() => emit({ type: "status", status: next })),
  };
}

const notice = () => screen.queryByText("The subtitle window is hidden.");
const button = (name: string) => screen.getByRole("button", { name });

it("shows the window again", async () => {
  const { user, argsOf } = await open();
  expect(notice()).toBeVisible();
  await user.click(button("Show it"));
  expect(notice()).toBeNull();
  const { overlay } = withWindow(true);
  await waitFor(() => expect(argsOf("update_settings")).toEqual([{ patch: { overlay } }]));
});

it("names the keys that do the same, if there are any", async () => {
  await open();
  const text = screen.getByRole("status");
  expect(text).toHaveTextContent("The subtitle window is hidden. Ctrl+Shift+H brings it back.");
  cleanup();
  await open({ ...withWindow(false), shortcuts: [{ action: "toggle_overlay", keys: "" }] });
  expect(screen.getByRole("status")).toHaveTextContent(/hidden\.$/);
});

it("follows the window", async () => {
  const { setWindow } = await open(withWindow(true));
  expect(notice()).toBeNull();
  await setWindow(false);
  expect(notice()).toBeVisible();
  await setWindow(true);
  expect(notice()).toBeNull();
});

it("says nothing when no session runs, and when there are no subtitles to show", async () => {
  await open(withWindow(false), exampleStatus("idle"));
  expect(notice()).toBeNull();
  cleanup();
  const features = { originalSubtitles: false, translatedSubtitles: false, voice: true };
  await open({ ...withWindow(false), features });
  expect(notice()).toBeNull();
});

it("stays away when the window is hidden on purpose, until it was shown and hidden again", async () => {
  const { user, setWindow } = await open();
  await user.click(button("Leave it hidden"));
  expect(notice()).toBeNull();
  // Another page is open for a while.
  cleanup();
  showPage();
  expect(notice()).toBeNull();
  cleanup();
  await setWindow(true);
  await setWindow(false);
  showPage();
  expect(notice()).toBeVisible();
});

it("asks again in the next session", async () => {
  const { user, setStatus } = await open();
  await user.click(button("Leave it hidden"));
  // News about the same session changes nothing.
  await setStatus(exampleStatus("listening", { offline: true }));
  expect(notice()).toBeNull();
  await setStatus(exampleStatus("idle"));
  await setStatus(exampleStatus("listening", { sessionId: "s2" }));
  expect(notice()).toBeVisible();
});
