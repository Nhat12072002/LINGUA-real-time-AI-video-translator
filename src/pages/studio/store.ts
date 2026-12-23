/** Where the user was in the studio, so that a look at another page does not lose the place. */
import { create } from "zustand";

export type StudioTab = "appearance" | "edit";

interface StudioState {
  tab: StudioTab;
  /** The session that was edited last. `null` means the newest one. */
  sessionId: string | null;
}

export const useStudio = create<StudioState>(() => ({ tab: "appearance", sessionId: null }));

export const showTab = (tab: StudioTab) => useStudio.setState({ tab });
export const editSession = (sessionId: string) => useStudio.setState({ tab: "edit", sessionId });
