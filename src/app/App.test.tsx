import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { showNotice } from "@/lib/notify";
import { navigate } from "@/stores/router";
import { disconnect, start } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { appError, emptyBootstrap, mockBackend } from "@/test/backend";
import type { ActiveService } from "@/types";
import { version } from "../../package.json";
import { App } from "./App";
import { describePrivacy } from "./CaptureIndicator";
import { PageBoundary } from "./PageBoundary";
import { preloadPages } from "./pages";
import { Sidebar } from "./Sidebar";
import { TitleBar } from "./TitleBar";

beforeEach(() => {
  // jsdom has no canvas. The meters then draw nothing.
  Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, value: () => null });
});
afterEach(disconnect);

// The pages are loaded on demand. Here that would only measure the speed of the test server.
beforeAll(preloadPages);

/** Not by role: that is slow for a whole window, and this is asked often. */
const heading = (name: string) => waitFor(() => expect(document.querySelector("h1")).toHaveTextContent(name));

it("opens every page from the sidebar", async () => {
  await startApp();
  render(<App />);
  await heading("Dashboard");
  const buttons = document.querySelectorAll("nav button");
  expect(buttons).toHaveLength(7);
  for (const button of buttons) {
    fireEvent.click(button);
    await heading(button.getAttribute("aria-label") ?? "");
    expect(button).toHaveAttribute("aria-current", "page");
  }
});

it("shows the version beside the settings, or in their tooltip when there is room only for icons", async () => {
  await startApp();
  const { unmount } = render(<Sidebar />, { wrapper: TooltipProvider });
  expect(screen.getByText(`Version ${version}`)).toBeVisible();
  expect(screen.getByRole("button", { name: "Open settings" })).toBeVisible();
  unmount();

  const wide = window.matchMedia;
  vi.spyOn(window, "matchMedia").mockImplementation((media) => ({ ...wide(media), matches: media.includes("max-width") }));
  render(<Sidebar />, { wrapper: TooltipProvider });
  expect(screen.queryByText(`Version ${version}`)).not.toBeInTheDocument();
  act(() => screen.getByRole("button", { name: `Open settings, version ${version}` }).focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent(`Open settings, version ${version}`);
});

it("says on every page what it listens to, and stops with one click", async () => {
  const backend = await startApp({
    state: { status: exampleStatus("listening") },
    commands: { stop_session: () => exampleStatus("idle") },
  });
  render(<App />);
  for (const page of ["dashboard", "live", "voices", "history", "studio", "glossary", "settings", "setup"] as const) {
    act(() => navigate({ page }));
    const capture = screen.getByRole("group", { name: "Audio capture" });
    expect(capture).toHaveTextContent("Listening to All applications");
    expect(within(capture).getByRole("button", { name: "Stop" })).toBeEnabled();
  }
  await userEvent.click(screen.getByRole("button", { name: "Stop" }));
  expect(backend.argsOf("stop_session")).toHaveLength(1);
  await waitFor(() => expect(screen.queryByRole("group", { name: "Audio capture" })).not.toBeInTheDocument());
});

it("does not maximise the window after a double click on the stop button", async () => {
  await startApp({ state: { status: exampleStatus("listening") } });
  render(<TitleBar />, { wrapper: TooltipProvider });
  // Tauri listens here. A second press that arrives maximises the window.
  const arrived = vi.fn();
  document.addEventListener("mousedown", arrived);
  const bar = document.querySelector("[data-tauri-drag-region]")!;
  try {
    fireEvent.mouseDown(screen.getByRole("button", { name: "Stop" }), { detail: 1 });
    fireEvent.mouseDown(bar, { detail: 2 });
    expect(arrived).toHaveBeenCalledTimes(1);
    // A double click on the bar itself still does it.
    fireEvent.mouseDown(bar, { detail: 1 });
    fireEvent.mouseDown(bar, { detail: 2 });
    expect(arrived).toHaveBeenCalledTimes(3);
  } finally {
    document.removeEventListener("mousedown", arrived);
  }
});

it("names the services that receive sound or text", () => {
  const service = (name: string, isLocal: boolean): ActiveService => ({ connectionId: name, name, model: null, isLocal });
  expect(describePrivacy(exampleStatus("listening"))).toEqual({ cloud: false, text: "Everything stays on this computer" });
  expect(
    describePrivacy(
      exampleStatus("listening", {
        recognition: service("OpenAI", false),
        translation: service("DeepL", false),
        speech: service("This computer", true),
      }),
    ),
  ).toEqual({ cloud: true, text: "The sound goes to OpenAI, the text goes to DeepL" });
});

it("shows only the setup until it is done", async () => {
  const state = emptyBootstrap();
  await startApp({ state: { settings: state.settings } });
  render(<App />);
  await heading("Welcome to LINGUA");
  expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Close" })).toBeInTheDocument();
});

it("keeps the buttons of the setup free of notes", async () => {
  await startApp({ state: { settings: emptyBootstrap().settings } });
  render(<App />);
  await heading("Welcome to LINGUA");
  act(() => void showNotice({ level: "warning", title: "Ctrl+Shift+K does not work", message: null, code: null }));
  await screen.findByText("Ctrl+Shift+K does not work");
  const distance = () => document.querySelector<HTMLElement>("[data-sonner-toaster]")?.style.getPropertyValue("--offset-bottom");
  expect(distance()).toBe("84px");
  act(() => navigate({ page: "dashboard" }));
  expect(distance()).toBe("16px");
});

it("offers another try when the start fails", async () => {
  let broken = true;
  mockBackend({
    bootstrap: () => {
      if (broken) throw appError("database", "The database could not be opened.", "Close other copies of LINGUA.");
      return emptyBootstrap();
    },
    setup_status: () => null,
  });
  await start();
  render(<App />);
  expect(screen.getByRole("alert")).toHaveTextContent("The database could not be opened.");
  broken = false;
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  await heading("Welcome to LINGUA");
});

it("keeps a broken page inside its frame until another one is opened", () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  const Broken = () => {
    throw new Error("voices is undefined");
  };
  const { rerender } = render(
    <PageBoundary resetKey="voices">
      <Broken />
    </PageBoundary>,
  );
  expect(screen.getByRole("alert")).toHaveTextContent("voices is undefined");
  expect(screen.getByRole("button", { name: "Reload page" })).toBeInTheDocument();
  rerender(<PageBoundary resetKey="live">The live page</PageBoundary>);
  expect(screen.getByText("The live page")).toBeInTheDocument();
});

it("says which service needs attention", async () => {
  const problem = appError("model_not_installed", "The speech model is not installed.");
  await startApp({
    commands: {
      setup_status: () => ({
        recognition: { service: "recognition", ready: false, provider: null, problem, missingModels: ["m"], optionalModels: [] },
        translation: { service: "translation", ready: true, provider: null, problem: null, missingModels: [], optionalModels: [] },
        speech: { service: "speech", ready: false, provider: null, problem, missingModels: [], optionalModels: [] },
      }),
    },
  });
  render(<App />);
  expect(await screen.findByRole("button", { name: "Recognition: The speech model is not installed." })).toBeVisible();
  // The voice is switched off, so its missing model is no problem.
  expect(screen.getByRole("button", { name: "Voice: Switched off" })).toBeVisible();
});

it("does not call a voice ready that the session has to go on without", async () => {
  const features = { originalSubtitles: true, translatedSubtitles: true, voice: true };
  await startApp({ state: { status: exampleStatus("listening", { features }) } });
  render(<App />);
  expect(await screen.findByRole("button", { name: "Voice: Not available at the moment" })).toBeVisible();
});
