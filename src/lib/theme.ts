/** Applies the theme to the page. */
import { useSyncExternalStore } from "react";
import { appStore } from "@/stores/backend";
import type { Theme } from "@/types";

export type ShownTheme = "dark" | "light";

const REMEMBERED = "lingua.theme";
const systemIsLight = () => window.matchMedia("(prefers-color-scheme: light)");
const resolve = (theme: Theme): ShownTheme =>
  theme === "system" ? (systemIsLight().matches ? "light" : "dark") : theme;

const listeners = new Set<() => void>();
const shown = (): ShownTheme => (document.documentElement.dataset.theme === "light" ? "light" : "dark");

function show(theme: Theme) {
  const next = resolve(theme);
  if (document.documentElement.dataset.theme === next) return;
  document.documentElement.dataset.theme = next;
  for (const listener of listeners) listener();
}

/** Follows the setting and Windows. Call it once, before the first render. */
export function followTheme(): () => void {
  // The settings arrive later. The last theme avoids a flash of the wrong one until then.
  const remembered = localStorage.getItem(REMEMBERED);
  let theme: Theme = remembered === "light" || remembered === "system" ? remembered : "dark";
  show(theme);
  const stop = appStore.subscribe(({ backend }) => {
    if (!backend || backend.settings.general.theme === theme) return;
    theme = backend.settings.general.theme;
    localStorage.setItem(REMEMBERED, theme);
    show(theme);
  });
  const system = systemIsLight();
  const onSystemChange = () => show(theme);
  system.addEventListener("change", onSystemChange);
  return () => {
    stop();
    system.removeEventListener("change", onSystemChange);
  };
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

/** The theme on screen, for drawings that need real colour values. Everything else uses the colour classes. */
export const useTheme = () => useSyncExternalStore(subscribe, shown);
