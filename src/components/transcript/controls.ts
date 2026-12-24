/** What the rows of one list share: what is open, and the commands of the backend. */
import { createContext, useContext, useEffect, useMemo, useRef } from "react";
import { createStore, useStore } from "zustand";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import type { GlossaryInput, SegmentPatch, SpeakerProfile, TranscriptSegment } from "@/types";
import { canRetranslate } from "./line";
import type { TranscriptSearchState } from "./search";

/** `comfortable` for reading along, `compact` to see many lines. */
export type Density = "comfortable" | "compact";

export type LineDialog =
  | { kind: "speaker"; line: TranscriptSegment; addNew: boolean }
  | { kind: "term"; line: TranscriptSegment; draft: Partial<GlossaryInput> }
  /** Asks before a translation that the user wrote is replaced. */
  | { kind: "replace"; line: TranscriptSegment };

/** What the user has typed in the editor of a line. A field that was not touched is `null`. */
export interface LineDraft {
  original: string | null;
  translation: string | null;
}

interface ListState {
  /** The row that has the focus, or had it last. The Tab key enters the list here. */
  active: string | null;
  /** Rows with an open editor. More than one, so that opening the next never drops a text. */
  editing: readonly string[];
  /** Lines whose original was corrected after they were translated. */
  outdated: readonly string[];
  /** Lines whose new translation was asked for and has not been answered. */
  translating: readonly string[];
  menuOpen: boolean;
  dialog: LineDialog | null;
}

const without = (list: readonly string[], id: string) => list.filter((other) => other !== id);
const withId = (list: readonly string[], id: string) => (list.includes(id) ? list : [...list, id]);

interface Callbacks {
  /** A line as the backend has saved it. */
  onChange?: (line: TranscriptSegment) => void;
  onSpeaker?: (speaker: SpeakerProfile) => void;
}

function createControls(search: TranscriptSearchState, callbacks: () => Callbacks) {
  const state = createStore<ListState>(() => ({
    active: null,
    editing: [],
    outdated: [],
    translating: [],
    menuOpen: false,
    dialog: null,
  }));

  /** Kept outside of the rows, because a filter can take the row of an open editor out of the list for a while. */
  const drafts = new Map<string, LineDraft>();

  async function translate(line: TranscriptSegment) {
    state.setState(({ translating }) => ({ translating: withId(translating, line.id) }));
    try {
      callbacks().onChange?.(await ipc.retranslateSegment(line.id));
      state.setState(({ outdated }) => ({ outdated: without(outdated, line.id) }));
    } catch (error) {
      showError(error);
    } finally {
      state.setState(({ translating }) => ({ translating: without(translating, line.id) }));
    }
  }

  return {
    state,
    search,
    drafts,

    openEditor: (id: string) => state.setState(({ editing }) => ({ editing: withId(editing, id), active: id })),
    closeEditor(id: string) {
      drafts.delete(id);
      state.setState(({ editing }) => ({ editing: without(editing, id) }));
    },

    /** Rejects when saving failed, so that the editor keeps the text. */
    async save(line: TranscriptSegment, patch: SegmentPatch) {
      const saved = await ipc.updateSegment(line.id, patch);
      drafts.delete(line.id);
      callbacks().onChange?.(saved);
      const isOutdated = patch.originalText !== undefined && patch.translatedText === undefined && canRetranslate(saved);
      state.setState(({ editing, outdated }) => ({
        editing: without(editing, line.id),
        outdated: isOutdated ? withId(outdated, line.id) : without(outdated, line.id),
      }));
    },

    /** Asks first when the user has written the translation. */
    retranslate(line: TranscriptSegment) {
      if (line.translationStatus === "edited") state.setState({ dialog: { kind: "replace", line } });
      else void translate(line);
    },
    translate,
    keepTranslation: (id: string) => state.setState(({ outdated }) => ({ outdated: without(outdated, id) })),

    play: (line: TranscriptSegment, regenerate = false) => void ipc.speakSegment(line.id, regenerate).catch(showError),
    stop: () => void ipc.stopPreview().catch(showError),

    async setSpeaker(line: TranscriptSegment, speakerId: string) {
      callbacks().onChange?.(await ipc.updateSegment(line.id, { speakerId }));
    },
    async addSpeaker(line: TranscriptSegment, name: string): Promise<SpeakerProfile> {
      const speaker = await ipc.addSpeaker(line.sessionId, name);
      callbacks().onSpeaker?.(speaker);
      return speaker;
    },

    openDialog: (dialog: LineDialog) => state.setState({ dialog }),
    closeDialog: () => state.setState({ dialog: null }),
  };
}

export type ListControls = ReturnType<typeof createControls>;

/** The controls stay the same object, so that they never make a row render. */
export function useCreateControls(search: TranscriptSearchState, callbacks: Callbacks): ListControls {
  const latest = useRef(callbacks);
  latest.current = callbacks;
  return useMemo(() => createControls(search, () => latest.current), [search]);
}

export const ControlsContext = createContext<ListControls | null>(null);

export function useControls(): ListControls {
  const controls = useContext(ControlsContext);
  if (!controls) throw new Error("A line of the transcript was drawn outside of a list.");
  return controls;
}

export const useListState = <T>(selector: (state: ListState) => T): T => useStore(useControls().state, selector);

/** The list stands still while a menu of a row is open, because the row would move away from under it. */
export function useHoldList(menuOpen: boolean) {
  const { state } = useControls();
  useEffect(() => {
    if (!menuOpen) return;
    state.setState({ menuOpen: true });
    return () => state.setState({ menuOpen: false });
  }, [menuOpen, state]);
}
