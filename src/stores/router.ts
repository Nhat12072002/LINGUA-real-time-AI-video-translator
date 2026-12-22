/** Which page is open. A desktop window has no address bar, so the routes are typed values. */
import { create } from "zustand";

export const SETTINGS_SECTIONS = [
  "general",
  "audio",
  "recognition",
  "translation",
  "speech",
  "subtitles",
  "shortcuts",
  "performance",
  "privacy",
  "advanced",
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

export type Route =
  | { page: "dashboard" }
  | { page: "live" }
  | { page: "voices" }
  | { page: "history"; sessionId?: string }
  | { page: "studio"; sessionId?: string }
  | { page: "glossary" }
  | { page: "settings"; section?: SettingsSection }
  | { page: "setup" };

export type PageName = Route["page"];
/** Everything but the page name. The page component receives it as props. */
export type RouteParams<P extends PageName> = Omit<Extract<Route, { page: P }>, "page">;

interface RouterState {
  entries: Route[];
  index: number;
}

const HISTORY_LIMIT = 50;

export const routerStore = create<RouterState>(() => ({ entries: [{ page: "dashboard" }], index: 0 }));

const currentRoute = ({ entries, index }: RouterState): Route => entries[index] ?? { page: "dashboard" };

function sameRoute(a: Route, b: Route): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  const [left, right] = [new Map(Object.entries(a)), new Map(Object.entries(b))];
  return [...keys].every((key) => left.get(key) === right.get(key));
}

/**
 * Opens a page: `navigate({ page: "history", sessionId })`.
 * `replace` takes the place of the current page, so that "back" skips it. Use it for tabs and selections.
 */
export function navigate(route: Route, { replace = false } = {}) {
  routerStore.setState((state) => {
    if (sameRoute(currentRoute(state), route)) return state;
    const past = state.entries.slice(0, replace ? state.index : state.index + 1);
    const entries = [...past, route].slice(-HISTORY_LIMIT);
    return { entries, index: entries.length - 1 };
  });
}

/** Opens a page and forgets the ones before it. */
export const resetRouter = (route: Route) => routerStore.setState({ entries: [route], index: 0 });

const move = (step: number) =>
  routerStore.setState((state) => {
    const index = state.index + step;
    return index >= 0 && index < state.entries.length ? { index } : state;
  });

export const goBack = () => move(-1);
export const goForward = () => move(1);

export const useRoute = () => routerStore(currentRoute);

/** Back and forward with the side buttons of the mouse and with Alt+Left and Alt+Right. */
export function listenForBackAndForward(): () => void {
  const onMouseUp = (event: MouseEvent) => {
    if (event.button !== 3 && event.button !== 4) return;
    event.preventDefault();
    (event.button === 3 ? goBack : goForward)();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (!event.altKey || event.ctrlKey || event.shiftKey || event.metaKey) return;
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    (event.key === "ArrowLeft" ? goBack : goForward)();
  };
  window.addEventListener("mouseup", onMouseUp);
  window.addEventListener("keydown", onKeyDown);
  return () => {
    window.removeEventListener("mouseup", onMouseUp);
    window.removeEventListener("keydown", onKeyDown);
  };
}
