import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { getBackend } from "@/stores/backend";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import { ShortcutRow } from "./shortcut-field";
import { DEFAULT_SHORTCUTS, keysOf, readKeys, SHORTCUT_ACTIONS } from "./shortcuts";

afterEach(disconnect);

const press = (keyCode: number, modifiers: Partial<Parameters<typeof readKeys>[0]> = {}) =>
  readKeys({ key: "x", keyCode, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...modifiers });

describe("reading the keys", () => {
  it.each([
    [83, { ctrlKey: true, shiftKey: true }, "Ctrl+Shift+S"],
    [49, { altKey: true, ctrlKey: true, shiftKey: true }, "Ctrl+Alt+Shift+1"],
    [38, { altKey: true }, "Alt+ArrowUp"],
    [187, { ctrlKey: true }, "Ctrl+="],
    [220, { ctrlKey: true }, "Ctrl+\\"],
    [32, { ctrlKey: true }, "Ctrl+Space"],
    [135, {}, "F24"],
    [116, { shiftKey: true }, "Shift+F5"],
  ])("names key %i with %o", (keyCode, modifiers, keys) => {
    expect(press(keyCode, modifiers)).toEqual({ type: "complete", keys });
  });

  it("refuses keys that people need for typing, and keys that Windows keeps", () => {
    expect(press(83)).toMatchObject({ type: "refused" });
    expect(press(83, { shiftKey: true })).toMatchObject({ type: "refused" });
    expect(press(83, { ctrlKey: true, metaKey: true })).toMatchObject({ type: "refused" });
    expect(press(144, { ctrlKey: true })).toMatchObject({ type: "refused" });
  });

  it("waits while only modifiers are held", () => {
    expect(press(17, { key: "Control", ctrlKey: true })).toEqual({ type: "incomplete" });
  });
});

it("has the defaults of the backend", () => {
  const { shortcuts } = defaultSettings();
  expect(shortcuts).toHaveLength(SHORTCUT_ACTIONS.length);
  for (const action of SHORTCUT_ACTIONS) expect(DEFAULT_SHORTCUTS[action]).toBe(keysOf(shortcuts, action));
});

describe("the field", () => {
  async function open(commands = {}) {
    const backend = await startApp({ commands });
    render(<ShortcutRow action="toggle_overlay" />, { wrapper: TooltipProvider });
    return backend;
  }
  const field = () => screen.getByRole("button", { name: /Show or hide the subtitle window/ });
  // `userEvent` leaves out the key code of letters, which is what the field reads.
  const pressLetter = (key: string, modifiers: object) =>
    fireEvent.keyDown(field(), { key, keyCode: key.toUpperCase().charCodeAt(0), ctrlKey: true, ...modifiers });
  const saved = () => keysOf(getBackend().settings.shortcuts, "toggle_overlay");

  it("records new keys and leaves the other shortcuts alone", async () => {
    await open();
    await userEvent.click(field());
    expect(field()).toHaveTextContent("Press the keys");
    pressLetter("k", { altKey: true });
    await waitFor(() => expect(saved()).toBe("Ctrl+Alt+K"));
    expect(field()).not.toHaveTextContent("Press the keys");
    expect(getBackend().settings.shortcuts).toHaveLength(5);
  });

  it("keeps the shortcuts from working while it records", async () => {
    const backend = await open();
    await userEvent.click(field());
    expect(backend.argsOf("pause_shortcuts")).toEqual([{ paused: true }]);
    pressLetter("k", { altKey: true });
    await waitFor(() => expect(backend.argsOf("pause_shortcuts")).toEqual([{ paused: true }, { paused: false }]));
    expect(saved()).toBe("Ctrl+Alt+K");
  });

  it("refuses keys that LINGUA uses already and goes on recording", async () => {
    const backend = await open();
    await userEvent.click(field());
    pressLetter("s", { shiftKey: true });
    expect(await screen.findByRole("alert")).toHaveTextContent("already belongs to “Start or stop translating”");
    expect(field()).toHaveTextContent("Press the keys");
    expect(backend.argsOf("update_settings")).toEqual([]);
  });

  it("shows in its place that another program has the keys", async () => {
    await open({
      update_settings: () => {
        throw appError("shortcut_unavailable", "Another program uses Ctrl+Alt+K.", "Choose other keys.");
      },
    });
    await userEvent.click(field());
    pressLetter("k", { altKey: true });
    expect(await screen.findByRole("alert")).toHaveTextContent("Another program uses Ctrl+Alt+K. Choose other keys.");
    expect(saved()).toBe("Ctrl+Shift+H");
  });

  it("does not record again when the keys are refused after the user has left", async () => {
    let refuse = () => {};
    await open({
      update_settings: () =>
        new Promise((_, reject) => {
          refuse = () => reject(appError("shortcut_unavailable", "Another program uses Ctrl+Alt+K."));
        }),
    });
    await userEvent.click(field());
    pressLetter("k", { altKey: true });
    expect(await screen.findByText("Saving")).toBeInTheDocument();
    await userEvent.tab();
    refuse();
    expect(await screen.findByRole("alert")).toHaveTextContent("Another program uses Ctrl+Alt+K.");
    expect(field()).toHaveTextContent("Ctrl+Shift+H");
  });

  it("can be left with Escape and with Tab", async () => {
    await open();
    field().focus();
    await userEvent.keyboard("{Enter}{Escape}");
    expect(field()).toHaveTextContent("Ctrl+Shift+H");
    await userEvent.keyboard(" ");
    expect(field()).toHaveTextContent("Press the keys");
    await userEvent.tab();
    expect(field()).not.toHaveFocus();
    expect(field()).not.toHaveTextContent("Press the keys");
    expect(saved()).toBe("Ctrl+Shift+H");
  });

  it("can be switched off and reset", async () => {
    await open();
    await userEvent.click(screen.getByRole("button", { name: "Switch this shortcut off" }));
    expect(await screen.findByText("Off")).toBeInTheDocument();
    expect(saved()).toBe("");
    await userEvent.click(screen.getByRole("button", { name: "Reset to Ctrl+Shift+H" }));
    expect(await screen.findByRole("button", { name: "This is the default" })).toBeInTheDocument();
    expect(saved()).toBe("Ctrl+Shift+H");
  });
});
