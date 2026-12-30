import { spawnSync } from "node:child_process";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setWords } from "@/i18n";
import { getBackend } from "@/stores/backend";
import { resetRouter, SETTINGS_SECTIONS, type SettingsSection, useRoute } from "@/stores/router";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Bootstrap, Settings } from "@/types";
// The real descriptions of the providers, so that the sections show what the application shows.
import * as data from "../../../tests/preview/data";
import { ENTRIES } from "./entries";
import SettingsPage from "./index";
import { findLabel } from "./jump";

beforeEach(() => {
  // jsdom has neither a canvas nor animations.
  Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, value: () => null });
  Object.defineProperty(Element.prototype, "animate", { configurable: true, value: () => undefined });
});
afterEach(disconnect);
afterEach(() => setWords("en", {}));

function CurrentSection() {
  const route = useRoute();
  return route.page === "settings" ? <SettingsPage section={route.section} /> : null;
}

/** Shows one section. `sessions` is the number of saved sessions. */
async function openSection(
  section: SettingsSection,
  { change, state, sessions = 5 }: { change?: (settings: Settings) => void; state?: Partial<Bootstrap>; sessions?: number } = {},
) {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  change?.(settings);
  let total = sessions;
  const backend = await startApp({
    state: { settings, providers: data.providers, connections: data.connections, ...state },
    commands: {
      list_local_models: () => data.localModels,
      list_voices: () => data.voices,
      list_audio_devices: () => data.devices,
      list_audio_apps: () => data.audioApps,
      list_service_models: () => [],
      list_sessions: () => ({ sessions: [], total }),
      delete_all_sessions: () => {
        total = 0;
      },
      reset_settings: () => defaultSettings(),
      open_folder: () => null,
    },
  });
  resetRouter({ page: "settings", section });
  render(
    <TooltipProvider>
      <CurrentSection />
    </TooltipProvider>,
  );
  return backend;
}

const settings = () => getBackend().settings;

it("has every setting that the search can find in the section it names", async () => {
  await openSection("general");
  for (const section of SETTINGS_SECTIONS) {
    act(() => resetRouter({ page: "settings", section }));
    const labels = ENTRIES.filter((entry) => entry.section === section).map(({ label }) => label);
    expect(labels).not.toHaveLength(0);
    // Some parts wait for a list from the backend.
    await waitFor(() =>
      expect(labels.filter((label) => !findLabel(screen.getByRole("tabpanel"), label))).toEqual([]),
    );
  }
});

it("jumps from the search to a setting of another section", async () => {
  await openSection("general");
  await userEvent.keyboard("{Control>}f{/Control}tray");
  expect(screen.getByRole("option")).toHaveTextContent("Keep running when the window is closed");
  await userEvent.clear(screen.getByRole("combobox", { name: "Search settings" }));
  await userEvent.keyboard("ram start{Enter}");
  expect(screen.getByRole("tab", { name: "Performance" })).toHaveAttribute("aria-selected", "true");
  await waitFor(() => expect(screen.getByRole("switch", { name: "Keep models in memory" })).toHaveFocus());
  expect(screen.queryByRole("option")).not.toBeInTheDocument();
});

it("has every setting that the search can find in the section it names, in another language too", async () => {
  const { stdout } = spawnSync(process.execPath, ["scripts/texts.mjs", "missing", "none"], { encoding: "utf8" });
  const texts = JSON.parse(stdout) as { key: string }[];
  // Whoever adds a note for translators to a label on the page has to add it in the index as well.
  setWords("vi", Object.fromEntries(texts.map(({ key }) => [key, `⟦${key}⟧`])));
  await openSection("general");
  for (const section of SETTINGS_SECTIONS) {
    act(() => resetRouter({ page: "settings", section }));
    const labels = ENTRIES.filter((entry) => entry.section === section).map(({ label }) => label);
    await waitFor(() =>
      expect(labels.filter((label) => !findLabel(screen.getByRole("tabpanel"), label))).toEqual([]),
    );
  }
});

it("finds a setting by the translated texts and by the English ones", async () => {
  setWords("vi", {
    "Catch up": "Bắt kịp video",
    "faster behind late sync##search words": "chậm trễ",
    "Voice providers": "Nhà cung cấp giọng nói",
    Volume: "Âm lượng",
  });
  await openSection("general");
  const find = async (query: string) => {
    await userEvent.clear(screen.getByRole("combobox", { name: "Search settings" }));
    await userEvent.paste(query);
    return screen.queryAllByRole("option").map(({ textContent }) => textContent);
  };
  // It is also in "names", but the label of the volume begins with it.
  expect((await find("am"))[0]).toContain("Âm lượng");
  // This stands only in the notes for translators.
  expect(await find("people may type")).toEqual([]);
  const queries = ["bat kip", "cham tre", "giọng nói bắt kịp", "catch up", "faster behind", "voice providers catch"];
  for (const query of queries) expect(await find(query), query).toEqual(["Bắt kịp videoNhà cung cấp giọng nói"]);
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(screen.getByRole("switch", { name: "Bắt kịp video" })).toHaveFocus());
});

it("asks before a shorter time deletes sessions", async () => {
  await openSection("privacy", { change: ({ privacy }) => (privacy.historyDays = 90) });
  await screen.findByText("5 sessions are saved.");
  const choose = async (name: string) => {
    await userEvent.click(screen.getByRole("combobox", { name: "Delete old sessions" }));
    await userEvent.click(await screen.findByRole("option", { name }));
  };
  await choose("After 7 days");
  const question = await screen.findByRole("alertdialog", { name: "Delete sessions after 7 days?" });
  await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));
  await settingsSaved();
  expect(settings().privacy.historyDays).toBe(90);

  await choose("After 7 days");
  await userEvent.click(await screen.findByRole("button", { name: "Delete old sessions" }));
  await waitFor(() => expect(settings().privacy.historyDays).toBe(7));

  // A longer time deletes nothing.
  await choose("After a year");
  await waitFor(() => expect(settings().privacy.historyDays).toBe(365));
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
});

it("deletes the whole history only after a question, and not during a session", async () => {
  const backend = await openSection("privacy", { state: { status: exampleStatus("listening") } });
  const button = screen.getByRole("button", { name: "Delete history" });
  expect(await screen.findByText("Stop the running session first.")).toBeInTheDocument();
  expect(button).toBeDisabled();

  await act(() => backend.emit({ type: "status", status: exampleStatus("idle") }));
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
  expect(backend.argsOf("delete_all_sessions")).toHaveLength(0);
  const question = await screen.findByRole("alertdialog");
  await userEvent.click(within(question).getByRole("button", { name: "Delete history" }));
  expect(await screen.findByText("Nothing is saved.")).toBeInTheDocument();
  expect(backend.argsOf("delete_all_sessions")).toHaveLength(1);
});

it("counts again when the history is switched on, because that saves the last session", async () => {
  const backend = await openSection("privacy", { change: ({ privacy }) => (privacy.saveHistory = false) });
  await screen.findByText("5 sessions are saved.");
  expect(backend.argsOf("list_sessions")).toHaveLength(1);
  await userEvent.click(screen.getByRole("switch", { name: "Save the history" }));
  await waitFor(() => expect(backend.argsOf("list_sessions")).toHaveLength(2));
});

it("names the providers that get data, and moves their jobs to this computer", async () => {
  await openSection("privacy", {
    change: ({ features, recognition, translation, dubbing }) => {
      features.voice = true;
      recognition.service = { connectionId: "local", model: null };
      translation.service = { connectionId: "openai", model: null };
      dubbing.service = { connectionId: "elevenlabs", model: null };
    },
  });
  expect(screen.getByText("While a session runs, OpenAI and ElevenLabs get data from you.")).toBeInTheDocument();
  expect(screen.getAllByText("For you it does no recognition, so it gets text but no sound.")).toHaveLength(2);
  await userEvent.click(screen.getByRole("switch", { name: "Keep everything on this computer" }));
  expect(await screen.findByText("Nothing leaves this computer.")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Use this computer" }));
  await waitFor(() => expect(settings().translation.service.connectionId).toBe("local"));
  expect(settings().dubbing.service.connectionId).toBe("local");
  expect(screen.queryByRole("button", { name: "Use this computer" })).not.toBeInTheDocument();
});

it("resets the settings after a question that says what stays", async () => {
  const backend = await openSection("advanced", { change: ({ general }) => (general.theme = "light") });
  await userEvent.click(screen.getByRole("button", { name: "Reset settings" }));
  const question = await screen.findByRole("alertdialog", { name: "Reset all settings?" });
  expect(question).toHaveTextContent(/^Reset all settings\?The display language, the languages of the translation/);
  expect(question).toHaveTextContent("Your accounts, keys, models, history, glossary and favourite voices stay.");
  expect(backend.argsOf("reset_settings")).toHaveLength(0);
  await userEvent.click(within(question).getByRole("button", { name: "Reset settings" }));
  await waitFor(() => expect(settings().general.theme).toBe("dark"));
});

it("tells about the reset in the language that LINGUA has afterwards", async () => {
  await openSection("advanced", { change: ({ general }) => (general.interfaceLanguage = "de") });
  act(() => setWords("de", { "All settings are back to their defaults": "Alles wieder wie am Anfang" }));
  await userEvent.click(screen.getByRole("button", { name: "Reset settings" }));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Reset settings" }));
  const titles = () => toast.getToasts().map((shown) => ("title" in shown ? shown.title : null));
  await waitFor(() => expect(titles()).toContain("All settings are back to their defaults"));
  expect(titles()).not.toContain("Alles wieder wie am Anfang");
});

it("never lets the wait before speaking reach the limit for late lines", async () => {
  await openSection("speech", {
    change: ({ dubbing }) => {
      dubbing.delayMs = 1000;
      dubbing.maxLagMs = 3000;
    },
  });
  const wait = screen.getByRole("slider", { name: "Wait before speaking" });
  act(() => wait.focus());
  await userEvent.keyboard("{End}");
  await waitFor(() => expect(settings().dubbing.delayMs).toBe(10_000));
  expect(settings().dubbing.maxLagMs).toBe(12_000);
  expect(wait).toHaveAttribute("aria-valuetext", "10 s");
});

it("shows the measured numbers during a session", async () => {
  const backend = await openSection("performance");
  expect(screen.getByText("Nothing is running")).toBeInTheDocument();
  await act(() => backend.emit({ type: "status", status: exampleStatus("listening") }));
  await act(() => backend.emit({ type: "metrics", metrics: { ...data.metrics, cpuPercent: 23 } }));
  expect(await screen.findByText("23%")).toBeInTheDocument();
  expect(screen.queryByText("Nothing is running")).not.toBeInTheDocument();
});

it("lists only the delays that the session can measure", async () => {
  const backend = await openSection("performance");
  const listen = (originalSubtitles: boolean, translatedSubtitles: boolean, voice: boolean) => {
    const features = { originalSubtitles, translatedSubtitles, voice };
    return act(() => backend.emit({ type: "status", status: exampleStatus("listening", { features }) }));
  };
  const steps = () => screen.getAllByRole("rowheader").map((step) => step.textContent);
  const [recognition, translation] = ["Recognition Sound to text", "Translation Text to your language"];
  const [live, subtitle] = ["Live text From a spoken word to its text", "Subtitle From the end of the line"];
  await listen(true, true, false);
  await act(() => backend.emit({ type: "metrics", metrics: data.metrics }));
  expect(steps()).toEqual([recognition, translation, live, subtitle]);
  expect(screen.getByRole("row", { name: /^Live text/ })).toHaveTextContent(`${live}380 ms410 ms646 ms`);

  await listen(true, false, false);
  expect(steps()).toEqual([recognition, live]);
  await listen(false, false, true);
  expect(steps()).toEqual([recognition, translation, "Voice Until its first sound", "Line read aloud From the end of the line"]);

  await listen(true, true, false);
  await userEvent.click(screen.getByRole("switch", { name: "Live text" }));
  expect(steps()).toEqual([recognition, translation, subtitle]);
});
