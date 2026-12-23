/** The entries of the glossary. They outlive the page, so that "Undo" in a toast still works after leaving it. */
import { useEffect } from "react";
import { create } from "zustand";
import { toInput } from "@/components/glossary/glossary-dialog";
import { ipc, toAppError } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import type { AppError, GlossaryEntry } from "@/types";

interface GlossaryState {
  /** `null` until the first list has arrived. */
  entries: readonly GlossaryEntry[] | null;
  error: AppError | null;
}

export const glossaryStore = create<GlossaryState>(() => ({ entries: null, error: null }));

const change = (apply: (entries: readonly GlossaryEntry[]) => readonly GlossaryEntry[]) =>
  glossaryStore.setState(({ entries }) => ({ entries: entries && apply(entries) }));

let last: Promise<unknown> = Promise.resolve();

/** One after the other, so that of two quick clicks on a switch the second one counts. */
function inOrder<T>(work: () => Promise<T>): Promise<T> {
  const next = last.then(work);
  last = next.catch(() => undefined);
  return next;
}

export async function loadGlossary(): Promise<void> {
  try {
    glossaryStore.setState({ entries: await inOrder(ipc.listGlossary), error: null });
  } catch (error) {
    glossaryStore.setState({ error: toAppError(error) });
  }
}

/** Other pages add entries as well, so every visit reads the list again. */
export function useGlossary(): GlossaryState {
  useEffect(() => void loadGlossary(), []);
  return glossaryStore();
}

/** Takes over an entry that is already saved. */
export const putEntry = (entry: GlossaryEntry) =>
  change((entries) => [...entries.filter(({ id }) => id !== entry.id), entry]);

/** Shown at once, and taken back with a message when it cannot be saved. */
export async function enableEntry(entry: GlossaryEntry, enabled: boolean): Promise<void> {
  const show = (value: boolean) =>
    change((entries) => entries.map((known) => (known.id === entry.id ? { ...known, enabled: value } : known)));
  show(enabled);
  try {
    await inOrder(() => ipc.saveGlossaryEntry({ ...toInput(entry), enabled }));
  } catch (error) {
    show(!enabled);
    showError(error);
  }
}

/** Resolves to false when it could not be deleted. The entry is back then, and the user has been told why. */
export async function deleteEntry(entry: GlossaryEntry): Promise<boolean> {
  change((entries) => entries.filter(({ id }) => id !== entry.id));
  try {
    await inOrder(() => ipc.deleteGlossaryEntry(entry.id));
    return true;
  } catch (error) {
    putEntry(entry);
    showError(error);
    return false;
  }
}

/** Saves a deleted entry again. It gets a new id, because the old one is gone. */
export async function restoreEntry(entry: GlossaryEntry): Promise<GlossaryEntry | null> {
  try {
    const saved = await inOrder(() => ipc.saveGlossaryEntry({ ...toInput(entry), id: null }));
    putEntry(saved);
    return saved;
  } catch (error) {
    showError(error);
    return null;
  }
}
