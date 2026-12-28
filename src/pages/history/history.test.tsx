import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { giveElementsASize } from "@/components/voices/testVoice";
import { navigate, resetRouter, routerStore, useRoute } from "@/stores/router";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, startApp } from "@/test/app";
import { appError, defaultSettings } from "@/test/backend";
import type { Session, SessionQuery } from "@/types";
import { periodOf } from "./describe";
import HistoryPage from "./index";

// On a computer that is busy with something else a page can need more than the usual second.
configure({ asyncUtilTimeout: 10_000 });

beforeEach(() => {
  giveElementsASize();
  Element.prototype.scrollTo = () => {};
});
afterEach(() => {
  vi.restoreAllMocks();
  disconnect();
});

const HOUR = 3_600_000;

const exampleSession = (index: number, change: Partial<Session> = {}): Session => ({
  id: `s${index}`,
  title: `Film ${index}`,
  sourceLanguage: "en",
  targetLanguage: "vi",
  captureLabel: "All applications",
  features: { originalSubtitles: true, translatedSubtitles: true, voice: false },
  recognitionName: "This computer",
  translationName: "OpenAI",
  speechName: null,
  startedAt: Date.now() - index * HOUR,
  endedAt: Date.now() - index * HOUR + 60_000,
  durationMs: 60_000,
  segmentCount: 1,
  wordCount: 5,
  ...change,
});

type Options = NonNullable<Parameters<typeof startApp>[0]>;

function Page() {
  const route = useRoute();
  return route.page === "history" ? <HistoryPage sessionId={route.sessionId} /> : <p>Page {route.page}</p>;
}

/** A backend with a history that can be searched, renamed and deleted. Line 1 of film 2 is about a harbour. */
async function openHistory(count: number, { state, commands }: Options = {}) {
  const user = userEvent.setup();
  let sessions = Array.from({ length: count }, (_, index) => exampleSession(index + 1));
  const textOf = (id: unknown) => (id === "s2" ? "The harbour is closed." : "You came back.");
  const backend = await startApp({
    state,
    commands: {
      list_sessions: ({ query }) => {
        const { text = "", limit = 50, offset = 0 } = query as SessionQuery;
        const found = sessions.filter(({ id, title }) => `${title} ${textOf(id)}`.toLowerCase().includes(text.toLowerCase()));
        return { sessions: found.slice(offset, offset + limit), total: found.length };
      },
      get_session: ({ id }) => {
        const session = sessions.find((known) => known.id === id);
        if (!session) throw appError("not_found", "This session no longer exists.");
        const line = exampleLine({ sessionId: String(id), originalText: textOf(id), translatedText: "…", translationStatus: "done" });
        return { session, segments: [line], speakers: [] };
      },
      rename_session: ({ id, title }) => {
        sessions = sessions.map((known) => (known.id === id ? { ...known, title: String(title) } : known));
        return sessions.find((known) => known.id === id);
      },
      delete_session: ({ id }) => {
        sessions = sessions.filter((known) => known.id !== id);
      },
      delete_all_sessions: () => {
        sessions = [];
      },
      ...commands,
    },
  });
  resetRouter({ page: "history" });
  render(
    <TooltipProvider>
      <Page />
    </TooltipProvider>,
  );
  return { user, backend };
}

const session = (name: string) => screen.findByRole("option", { name: new RegExp(`^${name}\\b`) });
/** Not by role: that is slow for a whole page, and this is asked often. */
const heading = (name: string) => waitFor(() => expect(document.querySelector("h2")).toHaveTextContent(name));

it("shows the newest session with its transcript, and opens another one", async () => {
  const { user } = await openHistory(3);
  await heading("Film 1");
  expect(await screen.findByText("You came back.")).toBeVisible();
  await user.click(await session("Film 2"));
  await heading("Film 2");
  expect(await screen.findByText("The harbour is closed.")).toBeVisible();
  expect(await session("Film 2")).toHaveAttribute("aria-selected", "true");
  // The choice is not a new step for "back".
  expect(routerStore.getState()).toMatchObject({ index: 0, entries: [{ page: "history", sessionId: "s2" }] });
});

it("goes through the sessions with the arrow keys", async () => {
  const { user } = await openHistory(3);
  await session("Film 1");
  await user.click(screen.getByRole("searchbox", { name: "Search titles and dialogue" }));
  await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
  await heading("Film 3");
  await user.keyboard("{Home}");
  await heading("Film 1");
});

it("waits with the transcript while an arrow key is held down", async () => {
  const { user, backend } = await openHistory(9);
  (await screen.findByRole("listbox", { name: "Sessions" })).focus();
  await heading("Film 1");
  await user.keyboard("{ArrowDown>5}");
  expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Film 2");
  await user.keyboard("{/ArrowDown}");
  await heading("Film 6");
  expect(backend.argsOf("get_session").map(({ id }) => id)).toEqual(["s1", "s2", "s6"]);
});

it("finds a session by its dialogue and marks the words in the transcript", async () => {
  const { backend } = await openHistory(3);
  await session("Film 1");
  const search = screen.getByRole("searchbox", { name: "Search titles and dialogue" });
  // Typed without a pause, however slow the computer is.
  fireEvent.change(search, { target: { value: "harb" } });
  fireEvent.change(search, { target: { value: "harbour" } });
  await heading("Film 2");
  expect(screen.getAllByRole("option")).toHaveLength(1);
  await waitFor(() => expect(screen.getByRole("searchbox", { name: "Search the transcript" })).toHaveValue("harbour"));
  // One question for the word, not one for every letter.
  expect(backend.argsOf("list_sessions").map(({ query }) => (query as SessionQuery).text)).toEqual(["", "harbour"]);
});

it("does not search the transcript for words that are only in the title", async () => {
  const { user } = await openHistory(3);
  await session("Film 1");
  await user.type(screen.getByRole("searchbox", { name: "Search titles and dialogue" }), "film 3");
  await heading("Film 3");
  expect(await screen.findByRole("searchbox", { name: "Search the transcript" })).toHaveValue("");
});

it("loads the next page only when the end of the list comes near", async () => {
  const { user, backend } = await openHistory(250);
  await session("Film 1");
  expect(backend.argsOf("list_sessions")).toHaveLength(1);
  screen.getByRole("listbox", { name: "Sessions" }).focus();
  await user.keyboard("{End}");
  await heading("Film 100");
  expect(await session("Film 1")).toHaveAttribute("aria-setsize", "250");
});

it("renames a session in the list and in its heading", async () => {
  const { user, backend } = await openHistory(2);
  (await screen.findByRole("listbox", { name: "Sessions" })).focus();
  await user.keyboard("{F2}");
  const title = await screen.findByRole("textbox", { name: "Title" });
  await user.clear(title);
  await user.click(screen.getByRole("button", { name: "Rename" }));
  expect(await screen.findByText("Enter a title.")).toBeVisible();
  await user.type(title, "Casablanca{Enter}");
  await heading("Casablanca");
  expect(await session("Casablanca")).toBeInTheDocument();
  expect(backend.argsOf("rename_session")).toEqual([{ id: "s1", title: "Casablanca" }]);

  // Out of the menu the focus comes back as well.
  const menu = screen.getByRole("button", { name: "More actions for this session" });
  await user.click(menu);
  await user.click(await screen.findByRole("menuitem", { name: /^Rename/ }));
  await screen.findByRole("dialog", { name: "Rename session" });
  await user.keyboard("{Escape}");
  await waitFor(() => expect(menu).toHaveFocus());
});

it("deletes one session after a question and shows the next one", async () => {
  const { user, backend } = await openHistory(3);
  await user.click(await session("Film 2"));
  await user.keyboard("{Delete}");
  const question = await screen.findByRole("alertdialog", { name: "Delete this session?" });
  expect(question).toHaveTextContent("This cannot be undone.");
  expect(backend.argsOf("delete_session")).toHaveLength(0);
  await user.click(within(question).getByRole("button", { name: "Delete session" }));
  await heading("Film 3");
  expect(backend.argsOf("delete_session")).toEqual([{ id: "s2" }]);
  expect(screen.queryByRole("option", { name: /^Film 2\b/ })).not.toBeInTheDocument();
  expect(screen.getByText(/^2 sessions on this computer/)).toBeVisible();
});

it("deletes the whole history after a question that names the number", async () => {
  const { user, backend } = await openHistory(3);
  await user.click(await screen.findByRole("button", { name: "Delete all" }));
  await user.click(await screen.findByRole("button", { name: "Delete 3 sessions" }));
  expect(await screen.findByText("No sessions yet")).toBeVisible();
  expect(backend.argsOf("delete_all_sessions")).toHaveLength(1);
});

it("does not offer to delete a session that is still running", async () => {
  const { user, backend } = await openHistory(2, { state: { status: exampleStatus("listening") } });
  expect(await session("Film 1")).toHaveTextContent("Running now");
  await user.click(await screen.findByRole("button", { name: "Delete all" }));
  await user.click(screen.getByRole("button", { name: "More actions for this session" }));
  expect(await screen.findByRole("menuitem", { name: "Stop the translation to delete" })).toHaveAttribute("aria-disabled", "true");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  // The finished session has another title and length.
  act(() => void backend.emit({ type: "status", status: exampleStatus("idle") }));
  await waitFor(() => expect(backend.argsOf("list_sessions")).toHaveLength(2));
});

it("says that nothing is saved, and leads to the setting and to the last session", async () => {
  const settings = defaultSettings();
  settings.privacy.saveHistory = false;
  const { user } = await openHistory(0, { state: { settings, segments: [exampleLine({ sessionId: "last" })] } });
  expect(await screen.findByText("Your sessions are not saved")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Privacy settings" }));
  expect(routerStore.getState().entries.at(-1)).toEqual({ page: "settings", section: "privacy" });
  act(() => navigate({ page: "history" }));
  await user.click(await screen.findByRole("button", { name: "Open the last session" }));
  expect(routerStore.getState().entries.at(-1)).toEqual({ page: "studio", sessionId: "last" });
});

it.each([
  ["without any saved session", 0],
  ["next to sessions that were saved before", 2],
])("does not promise the last session for longer than it stays, %s", async (_, count) => {
  const settings = defaultSettings();
  settings.privacy.saveHistory = false;
  await openHistory(count, { state: { settings, segments: [exampleLine({ sessionId: "last" })] } });
  expect(await screen.findByText(/stays in the studio until the next (one|session) starts or LINGUA is closed/)).toBeVisible();
});

it("says when a session is gone, and when the history cannot be read", async () => {
  let broken = true;
  const { user } = await openHistory(1, {
    commands: {
      list_sessions: () => {
        if (broken) throw appError("database", "The history could not be read.");
        return { sessions: [exampleSession(1)], total: 1 };
      },
    },
  });
  expect(await screen.findByText("The history could not be read.")).toBeVisible();
  broken = false;
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await heading("Film 1");
  act(() => navigate({ page: "history", sessionId: "deleted" }));
  expect(await screen.findByText("This session no longer exists")).toBeVisible();
});

it("puts sessions under the heading that people would look for", () => {
  const now = new Date(2026, 2, 10, 1, 0).getTime();
  expect(periodOf(new Date(2026, 2, 10, 0, 30).getTime(), now)).toBe("Today");
  expect(periodOf(new Date(2026, 2, 9, 23, 59).getTime(), now)).toBe("Yesterday");
  expect(periodOf(new Date(2026, 2, 4, 12, 0).getTime(), now)).toBe("Last 7 days");
  expect(periodOf(new Date(2026, 2, 3, 12, 0).getTime(), now)).toBe("March 2026");
  expect(periodOf(new Date(2025, 11, 31, 12, 0).getTime(), now)).toBe("December 2025");
});
