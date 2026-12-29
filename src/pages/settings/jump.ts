/** Leads to one setting: opens its section, scrolls to it, and puts the focus on its control. */
import { type RefObject, useEffect } from "react";
import { create } from "zustand";
import { type Message, tr } from "@/i18n";
import { navigate, type SettingsSection } from "@/stores/router";
import { ENTRIES, type Entry, type Label } from "./entries";

const goalStore = create<{ goal: Entry | null }>(() => ({ goal: null }));

export function jumpTo(entry: Entry) {
  goalStore.setState({ goal: entry });
  navigate({ page: "settings", section: entry.section }, { replace: true });
}

export function jumpToLabel<S extends SettingsSection>(section: S, label: Label<S>) {
  const entry = ENTRIES.find((known) => known.section === section && known.label.english === label);
  if (entry) jumpTo(entry);
}

export const findLabel = (page: ParentNode, label: Message): HTMLElement | undefined =>
  [...page.querySelectorAll<HTMLElement>("label, h2")].find((element) => element.textContent === tr(label));

const CONTROLS =
  "button:enabled, input:enabled, textarea:enabled, [role=slider]:not([data-disabled]), [role=combobox]:enabled";

/** The whole row of a setting, which reaches from one edge of its panel to the other. */
function rowOf(title: HTMLElement): HTMLElement {
  const panel = title.closest("section");
  if (!panel || title instanceof HTMLHeadingElement) return panel ?? title;
  let row = title;
  while (row.offsetWidth < panel.clientWidth && row.parentElement && row.parentElement !== panel) row = row.parentElement;
  return row;
}

function controlOf(title: HTMLElement): HTMLElement | null {
  const control = title instanceof HTMLLabelElement ? document.getElementById(title.htmlFor) : null;
  if (control?.matches(CONTROLS)) return control;
  const place = control ?? rowOf(title);
  // In a group of choices the selected one takes the focus.
  return place.querySelector<HTMLElement>("[role=radio][data-state=checked]:enabled") ?? place.querySelector(CONTROLS);
}

/** `scrollIntoView` would move the frame of the application as well. */
function scrollTo(page: HTMLElement, title: HTMLElement) {
  const { top, height } = page.getBoundingClientRect();
  const wanted = title instanceof HTMLHeadingElement ? 24 : height / 2;
  page.scrollTop += title.getBoundingClientRect().top - top - wanted;
}

const GLOW = "color-mix(in srgb, var(--accent-solid) 26%, transparent)";

/** Watches for a goal in the section that is on screen. */
export function useGoal(page: RefObject<HTMLElement | null>, section: SettingsSection) {
  const goal = goalStore((state) => state.goal);
  useEffect(() => {
    if (!goal || goal.section !== section || !page.current) return;
    goalStore.setState({ goal: null });
    const title = findLabel(page.current, goal.label);
    if (!title) return;
    scrollTo(page.current, title);
    // A slider shows its thumb only after its second drawing.
    requestAnimationFrame(() => controlOf(title)?.focus({ preventScroll: true }));
    // Without a last frame the colour fades to what the row has anyway.
    rowOf(title).animate([{ backgroundColor: GLOW }], { duration: 1400, easing: "ease-in" });
  }, [goal, section, page]);
}
