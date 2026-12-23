import { create } from "zustand";
import { useMediaQuery } from "@/lib/useMediaQuery";

export type SectionName = "look" | "window" | "voice" | "speakers" | "translation";

/** What the user has opened and closed, for as long as LINGUA runs. */
interface SidebarState {
  /** A small window has no room for both, so it has a choice of its own. */
  narrow: boolean;
  wide: boolean;
  sections: Partial<Record<SectionName, boolean>>;
}

const NARROW = "(max-width: 1199px)";

export const useSidebarState = create<SidebarState>(() => ({ narrow: false, wide: true, sections: {} }));

export function useSidebar() {
  const width = useMediaQuery(NARROW) ? "narrow" : "wide";
  const isOpen = useSidebarState((state) => state[width]);
  return { isOpen, toggle: () => useSidebarState.setState({ [width]: !isOpen }) };
}

/** `standard` counts until the user has touched the section. */
export function useSection(name: SectionName, standard: boolean) {
  const isOpen = useSidebarState((state) => state.sections[name] ?? standard);
  const setOpen = (next: boolean) =>
    useSidebarState.setState(({ sections }) => ({ sections: { ...sections, [name]: next } }));
  return [isOpen, setOpen] as const;
}
