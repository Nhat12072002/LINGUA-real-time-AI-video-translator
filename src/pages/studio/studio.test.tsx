import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { giveElementsASize, testConnection, testSpeaker, testVoice } from "@/components/voices/testVoice";
import { navigate, resetRouter, type Route, useRoute } from "@/stores/router";
import { disconnect } from "@/stores/start";
import { exampleLine, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { SegmentPatch, Session, SpeakerPatch } from "@/types";
import StudioPage from "./index";
import { useStudio } from "./store";

// On a computer that is busy with something else a page can need more than the usual second.
configure({ asyncUtilTimeout: 10_000 });

beforeEach(() => {
  giveElementsASize();
  Element.prototype.scrollTo = () => {};
  useStudio.setState(useStudio.getInitialState(), true);
});
afterEach(disconnect);

const exampleSession = (id: string, title: string): Session => ({
  id,
  title,
  sourceLanguage: "en",
  targetLanguage: "vi",
  captureLabel: "All applications",
  features: { originalSubtitles: true, translatedSubtitles: true, voice: false },
  recognitionName: "This computer",
  translationName: "OpenAI",
  speechName: null,
  startedAt: Date.now() - 3_600_000,
  endedAt: Date.now(),
  durationMs: 60_000,
  segmentCount: 3,
  wordCount: 12,
});

const lines = [
  exampleLine({ id: "a", sequence: 1, originalText: "You came back.", translatedText: "Anh quay lại rồi.", translationStatus: "done", speakerId: "speaker-1" }),
  exampleLine({ id: "b", sequence: 2, originalText: "I said I would.", translatedText: null, translationStatus: "failed", speakerId: "speaker-2" }),
  exampleLine({ id: "c", sequence: 3, originalText: "Show me the letter.", translatedText: "Cho em xem lá thư.", translationStatus: "done", speakerId: "speaker-1" }),
];

function Page() {
  const route = useRoute();
  return route.page === "studio" ? <StudioPage sessionId={route.sessionId} /> : <p>Page {route.page}</p>;
}

type Options = NonNullable<Parameters<typeof startApp>[0]>;

async function openStudio(route: Route, { state, commands }: Options = {}) {
  const user = userEvent.setup();
  const sessions = [exampleSession("s1", "The harbour"), exampleSession("s2", "Second film")];
  const speakers = [testSpeaker(1, { name: "Mara" }), testSpeaker(2)];
  const backend = await startApp({
    state: { connections: [testConnection("local", "local")], ...state },
    commands: {
      list_sessions: () => ({ sessions, total: 2 }),
      get_session: ({ id }) => ({
        session: sessions.find((session) => session.id === id) ?? exampleSession(String(id), "Only in memory"),
        segments: lines.map((line) => ({ ...line, sessionId: String(id) })),
        speakers,
      }),
      update_segment: ({ id, patch }) => ({
        ...lines.find((line) => line.id === id),
        ...(patch as SegmentPatch),
        revision: 2,
        translationStatus: "edited",
      }),
      update_speaker: ({ id, patch }) => ({ ...speakers.find((speaker) => speaker.id === id), ...(patch as SpeakerPatch) }),
      list_voices: () => [testVoice("local", "Sarah", { languages: ["vi"] }), testVoice("local", "Hans", { languages: ["de"] })],
      list_local_models: () => [],
      ...commands,
    },
  });
  resetRouter(route);
  render(
    <TooltipProvider>
      <Page />
    </TooltipProvider>,
  );
  return { user, backend };
}

const rows = () => screen.findAllByRole("article");

it("starts with the look of the subtitles, and keeps the place when the user comes back", async () => {
  const { user } = await openStudio({ page: "studio" });
  expect(screen.getByRole("tab", { name: "Appearance" })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("figure", { name: "Preview of the subtitles" })).toBeInTheDocument();
  await user.click(screen.getByRole("tab", { name: "Edit and export" }));
  await user.click(await screen.findByRole("button", { name: "Session: The harbour" }));
  await user.click(await screen.findByRole("option", { name: /Second film/ }));
  const picker = await screen.findByRole("button", { name: "Session: Second film" });
  await waitFor(() => expect(picker).toHaveFocus());
  act(() => navigate({ page: "live" }));
  act(() => navigate({ page: "studio" }));
  expect(await screen.findByRole("button", { name: "Session: Second film" })).toBeVisible();
});

it("opens the session of the route in the editor", async () => {
  await openStudio({ page: "studio", sessionId: "s2" });
  expect(await screen.findByRole("button", { name: "Session: Second film" })).toBeVisible();
  expect(await rows()).toHaveLength(3);
  expect(screen.getByRole("button", { name: "Export" })).toBeEnabled();
});

it("shows only the lines without a translation, and keeps one that was just corrected", async () => {
  const { user, backend } = await openStudio({ page: "studio", sessionId: "s1" });
  await rows();
  await user.click(screen.getByRole("combobox", { name: "Lines to show" }));
  await user.click(await screen.findByRole("option", { name: "Without translation (1)" }));
  const [row] = await rows();
  expect(screen.getAllByRole("article")).toHaveLength(1);
  act(() => row?.focus());
  await user.keyboard("{Enter}");
  await user.type(await screen.findByRole("textbox", { name: "Translation" }), "Anh đã hứa mà.");
  await user.keyboard("{Control>}{Enter}{/Control}");
  await waitFor(() => expect(backend.argsOf("update_segment")).toHaveLength(1));
  expect(await screen.findByText("Anh đã hứa mà.", { selector: "[data-part=translation]" })).toBeVisible();
  expect(screen.getByRole("combobox", { name: "Lines to show" })).toHaveTextContent("Without translation (0)");
});

it("keeps what was typed when the line is filtered away and comes back", async () => {
  const { user, backend } = await openStudio({ page: "studio", sessionId: "s1" });
  const show = async (choice: RegExp) => {
    await user.click(screen.getByRole("combobox", { name: "Lines to show" }));
    await user.click(await screen.findByRole("option", { name: choice }));
  };
  const field = () => screen.getByRole("textbox", { name: "Translation" });
  const edit = async () => {
    const [row] = await rows();
    act(() => row?.focus());
    await user.keyboard("{Enter}");
  };
  await edit();
  await user.type(field(), " Thật đấy");
  await show(/Without translation/);
  expect(screen.queryByRole("textbox", { name: "Translation" })).not.toBeInTheDocument();
  await show(/All lines/);
  expect(field()).toHaveValue("Anh quay lại rồi. Thật đấy");

  // After the user has given it up, the editor starts with the saved text again.
  await user.type(field(), "{Escape}");
  await edit();
  expect(field()).toHaveValue("Anh quay lại rồi.");
  expect(backend.argsOf("update_segment")).toEqual([]);
});

it("shows the line that the user goes to as a subtitle", async () => {
  await openStudio({ page: "studio", sessionId: "s1" });
  const stage = await screen.findByRole("figure", { name: "The chosen line as a subtitle" });
  const text = () => [...stage.querySelectorAll("[data-text]")].map((part) => part.getAttribute("data-text"));
  expect(text()).toEqual(["Anh quay lại rồi.", "You came back."]);
  fireEvent.focus((await rows())[2]!);
  await waitFor(() => expect(text()).toEqual(["Cho em xem lá thư.", "Show me the letter."]));
});

it("saves the name of a speaker once and shows it in the lines", async () => {
  const { user, backend } = await openStudio({ page: "studio", sessionId: "s1" });
  const name = await screen.findByRole("textbox", { name: "Name of speaker 2" });
  await user.type(name, "Jonas{Enter}");
  await waitFor(() => expect(backend.argsOf("update_speaker")).toEqual([{ id: "speaker-2", patch: { name: "Jonas" } }]));
  expect(await screen.findByRole("button", { name: "Speaker: Jonas" })).toBeInTheDocument();
  await user.type(name, " Weber{Escape}");
  expect(name).toHaveValue("Jonas");
  expect(backend.argsOf("update_speaker")).toHaveLength(1);
});

it("offers a speaker only voices for the language of the session", async () => {
  const { user, backend } = await openStudio({ page: "studio", sessionId: "s1" });
  await user.click(await screen.findByRole("combobox", { name: "Voice of Mara" }));
  const list = await screen.findByRole("listbox");
  expect(await within(list).findByRole("option", { name: /Sarah/ })).toBeInTheDocument();
  expect(within(list).queryByRole("option", { name: /Hans/ })).not.toBeInTheDocument();
  expect(within(list).getByRole("option", { name: /^Automatic/ })).toHaveTextContent("The voice for Vietnamese");
  await user.click(within(list).getByRole("option", { name: /Sarah/ }));
  await waitFor(() =>
    expect(backend.argsOf("update_speaker")).toEqual([
      { id: "speaker-1", patch: { voice: { connectionId: "local", voiceId: "Sarah" } } },
    ]),
  );
});

it("edits the last session also when no history is kept, but does not offer what needs one", async () => {
  const settings = defaultSettings();
  settings.privacy.saveHistory = false;
  await openStudio({ page: "studio", sessionId: "last" }, { state: { settings, segments: [exampleLine({ sessionId: "last" })] } });
  expect(await screen.findByText("Not saved")).toBeVisible();
  expect(await rows()).toHaveLength(3);
  expect(screen.queryByRole("button", { name: "More actions for this session" })).not.toBeInTheDocument();
});

it("says before the first session how long it can be edited when no history is kept", async () => {
  const settings = defaultSettings();
  settings.privacy.saveHistory = false;
  const { user } = await openStudio(
    { page: "studio" },
    { state: { settings }, commands: { list_sessions: () => ({ sessions: [], total: 0 }) } },
  );
  await user.click(screen.getByRole("tab", { name: "Edit and export" }));
  expect(await screen.findByText(/can be edited here until the next one starts or LINGUA is closed/)).toBeVisible();
});

it("says what to do without a session, and when a session was deleted", async () => {
  const { user } = await openStudio(
    { page: "studio" },
    {
      commands: {
        list_sessions: () => ({ sessions: [], total: 0 }),
        get_session: () => {
          throw appError("not_found", "This session no longer exists.");
        },
      },
    },
  );
  await user.click(screen.getByRole("tab", { name: "Edit and export" }));
  expect(await screen.findByText("Nothing to edit yet")).toBeVisible();
  act(() => navigate({ page: "studio", sessionId: "deleted" }));
  expect(await screen.findByText("This session no longer exists")).toBeVisible();
});
