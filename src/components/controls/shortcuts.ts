/** Names, defaults and rules of the global shortcuts. */
import { type Message, msg, t } from "@/i18n";
import type { Shortcut, ShortcutAction } from "@/types";

/** The same values as in the backend. A test compares them. */
export const DEFAULT_SHORTCUTS: Record<ShortcutAction, string> = {
  toggle_listening: "Ctrl+Shift+S",
  toggle_dual_subtitles: "Ctrl+Shift+D",
  toggle_overlay: "Ctrl+Shift+H",
  cycle_mode: "Ctrl+Shift+M",
  toggle_overlay_lock: "Ctrl+Shift+K",
};

export const SHORTCUT_TEXTS: Record<ShortcutAction, { label: Message; description: Message }> = {
  toggle_listening: { label: msg("Start or stop translating"), description: msg("The same as the start button.") },
  toggle_dual_subtitles: {
    label: msg("Original subtitles on or off"),
    description: msg("Changes between both languages and the translation alone."),
  },
  toggle_overlay: { label: msg("Show or hide the subtitle window"), description: msg("Listening goes on meanwhile.") },
  cycle_mode: { label: msg("Next mode"), description: msg("Subtitles, then voice, then both.") },
  toggle_overlay_lock: {
    label: msg("Lock or unlock the subtitle window"),
    description: msg("Also unlocks it when it lets clicks through."),
  },
};

export const SHORTCUT_ACTIONS: readonly ShortcutAction[] = [
  "toggle_listening",
  "cycle_mode",
  "toggle_dual_subtitles",
  "toggle_overlay",
  "toggle_overlay_lock",
];

/**
 * Windows key numbers and the names LINGUA stores. The number is what Windows compares when a shortcut is
 * pressed. The position of a key (`KeyboardEvent.code`) would name another letter on a French or German keyboard.
 */
const KEY_NAMES = new Map<number, string>([
  [8, "Backspace"],
  [9, "Tab"],
  [13, "Enter"],
  [32, "Space"],
  [33, "PageUp"],
  [34, "PageDown"],
  [35, "End"],
  [36, "Home"],
  [37, "ArrowLeft"],
  [38, "ArrowUp"],
  [39, "ArrowRight"],
  [40, "ArrowDown"],
  [45, "Insert"],
  [46, "Delete"],
  [186, ";"],
  [187, "="],
  [188, ","],
  [189, "-"],
  [190, "."],
  [191, "/"],
  [192, "`"],
  [219, "["],
  [220, "\\"],
  [221, "]"],
  [222, "'"],
  // The digits and letters have the numbers of their characters.
  ...Array.from("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ", (name) => [name.charCodeAt(0), name] as const),
  ...Array.from({ length: 24 }, (_, index) => [112 + index, `F${index + 1}`] as const),
]);

const MODIFIERS = new Set(["Control", "Shift", "Alt", "AltGraph", "Meta"]);

export interface KeyPress {
  key: string;
  keyCode: number;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** The modifiers that are held down, in the order in which LINGUA stores them. */
export const heldModifiers = ({ ctrlKey, altKey, shiftKey }: KeyPress): string[] =>
  [ctrlKey && "Ctrl", altKey && "Alt", shiftKey && "Shift"].filter((name) => name !== false);

export type Reading =
  /** Only modifiers so far. */
  | { type: "incomplete" }
  | { type: "refused"; reason: string }
  | { type: "complete"; keys: string };

/** What a pressed key means while a shortcut is recorded. */
export function readKeys(press: KeyPress): Reading {
  if (MODIFIERS.has(press.key)) return { type: "incomplete" };
  if (press.metaKey) return refuse(t("Windows needs the Windows key for itself. Use Ctrl or Alt."));
  const name = KEY_NAMES.get(press.keyCode);
  if (!name) return refuse(t("This key cannot be used. Try a letter, a digit or F1 to F24."));
  // A global shortcut takes the key away from every other program, so typing has to stay possible.
  if (!press.ctrlKey && !press.altKey && !/^F\d/.test(name)) {
    return refuse(t("Hold Ctrl or Alt as well. {key} alone would not work in other programs any more.", { key: name }));
  }
  return { type: "complete", keys: [...heldModifiers(press), name].join("+") };
}

const refuse = (reason: string): Reading => ({ type: "refused", reason });

/** The order of the modifiers does not matter. */
const normal = (keys: string) =>
  keys
    .toLowerCase()
    .split(/\+(?=.)/)
    .sort()
    .join("+");

/** The other action that already has these keys. */
export const usedBy = (shortcuts: readonly Shortcut[], action: ShortcutAction, keys: string) =>
  shortcuts.find((other) => other.action !== action && other.keys !== "" && normal(other.keys) === normal(keys))?.action;

export const keysOf = (shortcuts: readonly Shortcut[], action: ShortcutAction) =>
  shortcuts.find((shortcut) => shortcut.action === action)?.keys ?? "";

export const withKeys = (shortcuts: readonly Shortcut[], action: ShortcutAction, keys: string): Shortcut[] => [
  ...shortcuts.filter((shortcut) => shortcut.action !== action),
  { action, keys },
];
