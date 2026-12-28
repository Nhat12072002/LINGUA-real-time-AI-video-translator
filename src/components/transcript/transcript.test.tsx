import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import * as format from "@/lib/format";
import { updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleLine, exampleStatus, startApp } from "@/test/app";
import { appError } from "@/test/backend";
import type { SegmentPatch, SpeakerProfile, TranscriptSegment } from "@/types";
import { LiveTranscript } from "./live-transcript";
import { useTranscriptSearch } from "./search";
import { StoredTranscript } from "./stored-transcript";
import type { TranscriptHandle } from "./transcript-list";
import { TranscriptSearch } from "./transcript-search";
import { useStoredSession } from "./useStoredSession";

vi.mock("@/lib/format", { spy: true });

beforeEach(() => {
  // jsdom has no layout, and a list without a height draws no rows.
  vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(60);
});
afterEach(() => {
  disconnect();
  vi.useRealTimers();
});

const speaker = (number: number, name: string | null = null): SpeakerProfile => ({
  id: `speaker-${number}`,
  sessionId: "s1",
  number,
  name,
  voiceType: "unknown",
  voice: null,
  voiceLocked: false,
  speechMs: 0,
});

const translated = (change: Partial<TranscriptSegment> = {}) =>
  exampleLine({ translatedText: "Anh làm gì ở đây?", translationStatus: "done", ...change });

type Commands = NonNullable<NonNullable<Parameters<typeof startApp>[0]>["commands"]>;

function Session() {
  const search = useTranscriptSearch();
  const { data, onChange, onSpeaker } = useStoredSession("s1");
  if (!data) return null;
  return (
    <>
      <TranscriptSearch search={search} />
      <StoredTranscript {...{ search, onChange, onSpeaker }} segments={data.segments} speakers={data.speakers} />
    </>
  );
}

/** A stored session. Corrections are answered like the backend does it. */
async function openStored(segments: TranscriptSegment[], commands: Commands = {}) {
  const user = userEvent.setup();
  const lines = new Map(segments.map((line) => [line.id, line]));
  const change = (id: unknown, values: Partial<TranscriptSegment>) => {
    const line = lines.get(String(id)) ?? exampleLine();
    const next = { ...line, ...values, revision: line.revision + 1 };
    lines.set(next.id, next);
    return next;
  };
  const backend = await startApp({
    commands: {
      get_session: () => ({ session: { id: "s1" }, segments, speakers: [speaker(1), speaker(2, "Mara")] }),
      update_segment: ({ id, patch }) => {
        const { originalText, translatedText } = patch as SegmentPatch;
        return change(id, {
          ...(patch as SegmentPatch),
          ...(originalText !== undefined && { transcriptionStatus: "edited" }),
          ...(translatedText !== undefined && { translationStatus: "edited" }),
        });
      },
      retranslate_segment: ({ id }) => change(id, { translatedText: "Bản dịch mới", translationStatus: "done" }),
      speak_segment: () => null,
      stop_preview: () => null,
      ...commands,
    },
  });
  render(
    <TooltipProvider>
      <Session />
    </TooltipProvider>,
  );
  await screen.findAllByRole("article");
  return { user, backend };
}

const row = (index = 0) => screen.getAllByRole("article")[index]!;
const focusRow = (index = 0) => act(() => row(index).focus());
const field = (name: string) => screen.getByRole("textbox", { name });

async function openMenu(user: ReturnType<typeof userEvent.setup>, index = 0) {
  await user.click(within(row(index)).getByRole("button", { name: "More actions" }));
  return (await screen.findAllByRole("menuitem")).map((item) => item.firstChild?.nextSibling?.textContent);
}
const choose = (user: ReturnType<typeof userEvent.setup>, name: RegExp) =>
  user.click(screen.getByRole("menuitem", { name }));

it("corrects a line with the keyboard and offers to translate it again", async () => {
  const { user, backend } = await openStored([translated()]);
  focusRow();
  await user.keyboard("{Enter}");
  expect(field("Translation")).toHaveFocus();
  await user.clear(field("Original"));
  await user.type(field("Original"), "Who are you?{Shift>}{Enter}{/Shift}Really?{Enter}");
  await waitFor(() => expect(screen.queryByRole("textbox", { name: "Original" })).not.toBeInTheDocument());
  expect(backend.argsOf("update_segment")).toEqual([{ id: "a", patch: { originalText: "Who are you?\nReally?" } }]);

  // The offer has the focus, so one more key is enough.
  const offer = within(row()).getByRole("button", { name: "Translate again" });
  expect(offer).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(await screen.findByText("Bản dịch mới")).toBeInTheDocument();
  expect(backend.argsOf("retranslate_segment")).toEqual([{ id: "a" }]);
  expect(row()).toHaveFocus();
  expect(within(row()).queryByRole("button", { name: "Translate again" })).not.toBeInTheDocument();
});

it("sends nothing when the editor is cancelled", async () => {
  const { user, backend } = await openStored([translated()]);
  focusRow();
  await user.keyboard("{Enter} more{Escape}");
  expect(row()).toHaveFocus();
  expect(row()).toHaveTextContent("Anh làm gì ở đây?");
  expect(backend.argsOf("update_segment")).toEqual([]);
});

it("opens the editor once and saves once while Enter is held down", async () => {
  const { user, backend } = await openStored([translated()]);
  focusRow();
  await user.keyboard("{Enter>2/}");
  expect(field("Translation")).toHaveFocus();
  await user.keyboard(" Nhanh lên{Enter>2/}");
  await waitFor(() => expect(row()).toHaveFocus());
  expect(row()).toHaveTextContent("Anh làm gì ở đây? Nhanh lên");
  expect(backend.argsOf("update_segment")).toHaveLength(1);
});

it("keeps the text of the user when saving fails, also when Escape is pressed meanwhile", async () => {
  let fail: () => void = () => {};
  const { user } = await openStored([translated()], {
    update_segment: () =>
      new Promise((_, reject) => {
        fail = () => reject(appError("database", "The line could not be saved."));
      }),
  });
  focusRow();
  await user.keyboard("{Enter} Nhanh lên{Enter}{Escape}");
  await act(async () => fail());
  expect(await screen.findByText(/The line could not be saved\./)).toBeInTheDocument();
  expect(field("Translation")).toHaveValue("Anh làm gì ở đây? Nhanh lên");
});

it("offers only what makes sense for the state of a line", async () => {
  const { user } = await openStored([
    exampleLine({ id: "waiting", sequence: 1 }),
    exampleLine({ id: "failed", sequence: 2, translationStatus: "failed", error: "The service is busy." }),
    exampleLine({ id: "same", sequence: 3, sourceLanguage: "vi", translationStatus: "skipped" }),
    translated({ id: "done", sequence: 4 }),
  ]);
  const usual = ["Change speaker…", "Add to glossary…"];
  expect(await openMenu(user, 0)).toEqual(["Edit", ...usual, "Copy original"]);
  await user.keyboard("{Escape}");
  expect(await openMenu(user, 1)).toEqual(["Edit", "Translate", ...usual, "Copy original"]);
  await user.keyboard("{Escape}");
  expect(await openMenu(user, 2)).toEqual(["Edit", ...usual, "Copy original"]);
  await user.keyboard("{Escape}");
  expect(await openMenu(user, 3)).toEqual([
    "Edit",
    "Translate again",
    ...usual,
    "Play voice",
    "Create voice again",
    "Copy translation",
    "Copy original",
    "Copy both",
  ]);
  await choose(user, /Copy both/);
  expect(await navigator.clipboard.readText()).toBe("What are you doing here?\nAnh làm gì ở đây?");
  expect(row(1)).toHaveTextContent("Translation unavailable. The service is busy.");
  expect(row(2)).toHaveTextContent("Already in Vietnamese");
});

it("plays the voice of a line, stops it and creates it again", async () => {
  const { user, backend } = await openStored([translated()]);
  focusRow();
  await user.keyboard(" ");
  expect(backend.argsOf("speak_segment")).toEqual([{ id: "a", regenerate: false }]);
  const voice = { connectionId: "local", voiceId: "v" };
  await act(() => backend.emit({ type: "voice_preview", voice, segmentId: "a", state: "playing" }));
  await user.click(within(row()).getByRole("button", { name: "Stop voice" }));
  expect(backend.argsOf("stop_preview")).toHaveLength(1);
  await act(() => backend.emit({ type: "voice_preview", voice, segmentId: "a", state: "stopped" }));
  await openMenu(user);
  await choose(user, /Create voice again/);
  expect(backend.argsOf("speak_segment")[1]).toEqual({ id: "a", regenerate: true });
});

it("claims no reason for a voice that was skipped, because there are several", async () => {
  await openStored([translated({ voiceStatus: "skipped" })]);
  expect(within(row()).getByTitle("This line was not spoken, or not to its end")).toHaveTextContent("Voice skipped");
});

it("goes on playing after a double click and while the space bar is held down", async () => {
  const voice = { connectionId: "local", voiceId: "v" };
  const { user, backend } = await openStored([translated()], {
    speak_segment: () => backend.emit({ type: "voice_preview", voice, segmentId: "a", state: "loading" }),
  });
  const press = (name: string, detail: number) =>
    act(async () => fireEvent.click(within(row()).getByRole("button", { name }), { detail }));
  await press("Play voice", 1);
  await press("Stop voice", 2);
  expect(backend.argsOf("stop_preview")).toEqual([]);
  await press("Stop voice", 1);
  expect(backend.argsOf("stop_preview")).toHaveLength(1);

  await act(() => backend.emit({ type: "voice_preview", voice, segmentId: "a", state: "stopped" }));
  await press("Play voice", 2);
  expect(backend.argsOf("speak_segment")).toHaveLength(1);
  focusRow();
  await user.keyboard("{ >3/}");
  expect(backend.argsOf("speak_segment")).toHaveLength(2);
  expect(backend.argsOf("stop_preview")).toHaveLength(1);
});

it("asks before a translation that the user wrote is replaced", async () => {
  const { user, backend } = await openStored([translated({ translationStatus: "edited" })]);
  await openMenu(user);
  await choose(user, /Translate again/);
  const dialog = await screen.findByRole("alertdialog", { name: "Replace your translation?" });
  expect(backend.argsOf("retranslate_segment")).toEqual([]);
  await user.click(within(dialog).getByRole("button", { name: "Translate again" }));
  expect(await screen.findByText("Bản dịch mới")).toBeInTheDocument();
});

it("gives a line another speaker of the session", async () => {
  const { user, backend } = await openStored([translated({ speakerId: "speaker-1" })]);
  await user.click(screen.getByRole("button", { name: "Speaker: Speaker 1" }));
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Mara" }));
  expect(await screen.findByRole("button", { name: "Speaker: Mara" })).toBeInTheDocument();
  expect(backend.argsOf("update_segment")).toEqual([{ id: "a", patch: { speakerId: "speaker-2" } }]);
});

it("adds a new speaker only once when the line cannot be changed at first", async () => {
  let broken = true;
  const { user, backend } = await openStored([translated({ speakerId: "speaker-1" })], {
    add_speaker: ({ name }) => speaker(3, String(name)),
    update_segment: () => {
      if (broken) throw appError("database", "The line could not be saved.");
      return translated({ speakerId: "speaker-3", revision: 2 });
    },
  });
  await user.click(screen.getByRole("button", { name: "Speaker: Speaker 1" }));
  await user.click(await screen.findByRole("menuitem", { name: "New speaker…" }));
  await user.type(await screen.findByRole("textbox", { name: "Name" }), "Ilse{Enter}");
  expect(await screen.findByText(/The line could not be saved\./)).toBeInTheDocument();
  broken = false;
  await user.click(screen.getByRole("button", { name: "Add speaker" }));
  expect(await screen.findByRole("button", { name: "Speaker: Ilse" })).toBeInTheDocument();
  expect(backend.argsOf("add_speaker")).toEqual([{ sessionId: "s1", name: "Ilse" }]);
});

it("starts a glossary entry with the selected words and the languages of the line", async () => {
  const { user } = await openStored([translated()]);
  await openMenu(user);
  const text = screen.getByText("What are you doing here?").firstChild!;
  act(() => window.getSelection()?.setBaseAndExtent(text, 0, text, 8));
  // Unlike a browser, `user.click` would remove the selection.
  fireEvent.click(screen.getByRole("menuitem", { name: /Add to glossary/ }));
  expect(await screen.findByRole("textbox", { name: "Original" })).toHaveValue("What are");
  expect(field("Translation")).toHaveValue("");
  expect(screen.getByRole("combobox", { name: "Spoken language" })).toHaveTextContent("English");
  expect(screen.getByRole("combobox", { name: "Translated into" })).toHaveTextContent("Vietnamese");
});

it.each([
  { useGlossary: true, offers: 1 },
  { useGlossary: false, offers: 0 },
])("offers to translate the line again when a new entry can change it: $useGlossary", async ({ useGlossary, offers }) => {
  const { user } = await openStored([translated()], { save_glossary_entry: ({ input }) => input });
  render(<Toaster />);
  await act(() => updateSection("translation", { useGlossary }));
  await openMenu(user);
  await choose(user, /Add to glossary/);
  await user.type(await screen.findByRole("textbox", { name: "Original" }), "here");
  await user.type(field("Translation"), "ở đây");
  await user.click(screen.getByRole("button", { name: "Add entry" }));
  expect(await screen.findByText("Added to the glossary")).toBeInTheDocument();
  expect(screen.queryAllByRole("button", { name: "Translate line again" })).toHaveLength(offers);
});

it("finds text without its accents and goes from match to match", async () => {
  const { user } = await openStored([
    translated({ id: "a", sequence: 1, translatedText: "Tôi cảm ơn" }),
    translated({ id: "b", sequence: 2 }),
    translated({ id: "c", sequence: 3, originalText: "A camera" }),
  ]);
  await user.keyboard("{Control>}f{/Control}cam");
  expect(await screen.findByText("1 of 2")).toBeInTheDocument();
  expect([...document.querySelectorAll("mark")].map((mark) => mark.textContent)).toEqual(["cảm", "cam"]);
  await user.keyboard("{Enter}");
  expect(screen.getByText("2 of 2")).toBeInTheDocument();
  await user.keyboard("{Shift>}{Enter}{/Shift}");
  expect(screen.getByText("1 of 2")).toBeInTheDocument();
  await user.keyboard("xyz");
  expect(await screen.findByText("No matches")).toBeInTheDocument();
});

it("moves between the lines with the arrow keys", async () => {
  const { user } = await openStored([translated({ id: "a", sequence: 1 }), translated({ id: "b", sequence: 2 })]);
  focusRow();
  await user.keyboard("{ArrowDown}{ArrowDown}");
  expect(row(1)).toHaveFocus();
  await user.keyboard("{Home}");
  expect(row(0)).toHaveFocus();
});

async function openLive(segments: TranscriptSegment[], commands: Commands = {}) {
  const state = { status: exampleStatus("listening"), segments, speakers: [speaker(1)] };
  const backend = await startApp({ state, commands });
  const transcript = createRef<TranscriptHandle>();
  render(
    <TooltipProvider>
      <LiveTranscript ref={transcript} />
    </TooltipProvider>,
  );
  const say = (line: TranscriptSegment) => act(() => backend.emit({ type: "segment", segment: line }));
  return { backend, transcript, say };
}

/** The live list with the height of one row or more. jsdom does not scroll by itself. */
async function openShortList(segments: TranscriptSegment[], height = 60) {
  vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(height);
  vi.useFakeTimers();
  const { transcript, say } = await openLive(segments);
  const feed = screen.getByRole("feed");
  const list = feed.firstElementChild as HTMLElement;
  Object.defineProperty(feed, "scrollHeight", { get: () => Number.parseFloat(list.style.height) });
  feed.scrollTo = (place?: ScrollToOptions | number) => {
    feed.scrollTop = typeof place === "object" ? (place.top ?? 0) : 0;
    feed.dispatchEvent(new Event("scroll"));
  };
  // A selection is reported a moment later, and the list needs some frames to arrive.
  const settle = () => act(() => vi.advanceTimersByTime(500));
  const next = async (sequence: number) => {
    await say(translated({ id: `${sequence}`, sequence }));
    settle();
  };
  settle();
  return { transcript, feed, settle, next, end: () => feed.scrollHeight - feed.clientHeight };
}

it("shows what was saved for a line that only the history still knows", async () => {
  const user = userEvent.setup();
  let line = translated({ speakerId: "speaker-1" });
  // Both commands are answered without an event.
  await openLive([line], {
    update_segment: ({ patch }) => (line = { ...line, ...(patch as SegmentPatch), revision: line.revision + 1 }),
    add_speaker: ({ name }) => speaker(2, String(name)),
  });
  focusRow();
  await user.keyboard("{Enter} Nhanh lên{Enter}");
  expect(await screen.findByText("Anh làm gì ở đây? Nhanh lên")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Speaker: Speaker 1" }));
  await user.click(await screen.findByRole("menuitem", { name: "New speaker…" }));
  await user.type(await screen.findByRole("textbox", { name: "Name" }), "Ilse{Enter}");
  expect(await screen.findByRole("button", { name: "Speaker: Ilse" })).toBeInTheDocument();
});

it("draws only the row whose line has changed", async () => {
  const { say } = await openLive([1, 2, 3].map((sequence) => translated({ id: `${sequence}`, sequence, startMs: sequence })));
  const drawn = vi.mocked(format.formatClock);
  drawn.mockClear();
  await say(translated({ id: "2", sequence: 2, startMs: 2, revision: 2, translatedText: "Mới" }));
  expect(screen.getByText("Mới")).toBeInTheDocument();
  expect(drawn.mock.calls).toEqual([[2]]);
});

it("shows a line while it is spoken, but no actions for it", async () => {
  const { say } = await openLive([]);
  expect(screen.getByText("Waiting for speech")).toBeInTheDocument();
  await say(exampleLine({ transcriptionStatus: "partial", originalText: "What are" }));
  expect(row()).toHaveTextContent("Still speaking");
  expect(within(row()).queryByRole("button")).not.toBeInTheDocument();
});

it("lets a translation grow without calling it a repetition", async () => {
  const { say } = await openLive([exampleLine({ translationStatus: "translating" })]);
  expect(row()).toHaveTextContent("Translating");
  await say(exampleLine({ revision: 2, translationStatus: "translating", translatedText: "Anh làm" }));
  expect(row()).toHaveTextContent("Anh làm…");
  expect(row()).not.toHaveTextContent("Translating");
  await say(translated({ revision: 3 }));
  expect(row()).toHaveTextContent(/Anh làm gì ở đây\?$/);
});

it("shows a draft of the words so far, and of the whole line until a better translation is there", async () => {
  const { say } = await openLive([]);
  const open = { transcriptionStatus: "partial", translationStatus: "draft" } as const;
  await say(exampleLine({ ...open, originalText: "What are you", translatedText: "Anh" }));
  expect(row()).toHaveTextContent("What are you…Anh…");
  await say(exampleLine({ revision: 2, translationStatus: "draft", translatedText: "Anh đang làm gì?" }));
  expect(row()).toHaveTextContent(/Anh đang làm gì\?$/);
  await say(translated({ revision: 3 }));
  expect(row()).toHaveTextContent(/Anh làm gì ở đây\?$/);
});

it("counts the lines that arrive while the user reads further up", async () => {
  const { say } = await openLive([translated()]);
  const feed = screen.getByRole("feed");
  Object.defineProperty(feed, "scrollHeight", { value: 2000 });
  act(() => feed.dispatchEvent(new Event("scroll")));
  await say(translated({ id: "b", sequence: 2 }));
  await say(translated({ id: "c", sequence: 3 }));
  expect(screen.getByRole("button", { name: "Jump to latest 2 new lines" })).toBeInTheDocument();
});

it.each([
  [
    "words are marked",
    () => {
      const words = screen.getByText("What are you doing here?").firstChild!;
      window.getSelection()?.setBaseAndExtent(words, 0, words, 4);
    },
  ],
  ["an editor is open", () => fireEvent.keyDown(row(), { key: "Enter" })],
])("stands still while %s, and follows again after the jump to the latest line", async (_, work) => {
  // Unlike a browser, jsdom removes the selection when a row gets the focus.
  vi.spyOn(HTMLElement.prototype, "focus").mockImplementation(() => {});
  const { feed, settle, next, end } = await openShortList([translated()]);
  act(work);
  settle();
  const before = feed.scrollTop;
  await next(2);
  await next(3);
  expect(feed.scrollTop).toBe(before);
  fireEvent.click(screen.getByRole("button", { name: /^Jump to latest/ }));
  settle();
  expect(feed.scrollTop).toBe(end());
  await next(4);
  expect(feed.scrollTop).toBe(end());
});

it("marks no word when the button of a double click is gone by the second press", async () => {
  await openLive([translated()]);
  const feed = screen.getByRole("feed");
  Object.defineProperty(feed, "scrollHeight", { value: 2000 });
  act(() => feed.dispatchEvent(new Event("scroll")));
  const words = screen.getByText("What are you doing here?");
  // The browser marks a word unless the press is cancelled. Marked text would keep the list from following.
  fireEvent.mouseDown(screen.getByRole("button", { name: /^Jump to latest/ }), { detail: 1 });
  expect(fireEvent.mouseDown(words, { detail: 2 })).toBe(false);
  // Everywhere else a double click marks a word as usual.
  expect(fireEvent.mouseDown(words, { detail: 1 })).toBe(true);
  expect(fireEvent.mouseDown(words, { detail: 2 })).toBe(true);
});

const fortyLines = () =>
  Array.from({ length: 40 }, (_, index) => translated({ id: `${index + 1}`, sequence: index + 1 }));

it("goes to a line that another part of the page names, and stays there while the dialogue goes on", async () => {
  const { transcript, feed, settle, next, end } = await openShortList(fortyLines());
  expect(feed.scrollTop).toBe(end());
  act(() => transcript.current?.goTo("5"));
  settle();
  expect(document.activeElement).toHaveAttribute("data-line", "5");
  const there = feed.scrollTop;
  expect(there).toBeLessThan(end() / 2);
  await next(41);
  expect(feed.scrollTop).toBe(there);
  expect(document.activeElement).toHaveAttribute("data-line", "5");
});

it("moves the list only for a line that is out of sight or under the jump button", async () => {
  const { transcript, feed, settle } = await openShortList(fortyLines(), 200);
  const goTo = (id: string) => {
    act(() => transcript.current?.goTo(id));
    settle();
    return feed.scrollTop;
  };
  // Three rows of 60 px have room, and this one is in the middle.
  const before = goTo("5");
  expect(goTo("4")).toBe(before);
  // The button covers the lower half of the next one.
  expect(goTo("6")).toBe(before + 60);
});

it("stays at the newest line when the list gets smaller", async () => {
  const resize: ResizeObserverCallback[] = [];
  vi.spyOn(window, "ResizeObserver").mockImplementation(
    class implements ResizeObserver {
      constructor(callback: ResizeObserverCallback) {
        resize.push(callback);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  const scrollTo = vi.fn();
  Element.prototype.scrollTo = scrollTo;
  await startApp({ state: { status: exampleStatus("listening"), segments: [translated()] } });
  render(
    <TooltipProvider>
      <LiveTranscript />
    </TooltipProvider>,
  );
  scrollTo.mockClear();
  act(() => resize.forEach((callback) => callback([], new ResizeObserver(() => {}))));
  expect(scrollTo).toHaveBeenCalled();
});
