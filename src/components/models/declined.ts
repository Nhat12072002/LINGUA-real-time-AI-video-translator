/** Models that LINGUA works without and that the user does not want. A "no" stays a "no" after a new start. */
import { create } from "zustand";

const REMEMBERED = "lingua.declined-models";

function read(): readonly string[] {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(REMEMBERED) ?? "[]");
    return Array.isArray(ids) ? ids.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}

const declinedStore = create<{ ids: readonly string[] }>(() => ({ ids: read() }));

export const useDeclined = () => declinedStore(({ ids }) => ids);

/** `wanted` takes an earlier "no" back. */
export function decline(models: readonly string[], wanted = false): void {
  const others = declinedStore.getState().ids.filter((id) => !models.includes(id));
  const ids = wanted ? others : [...others, ...models];
  declinedStore.setState({ ids });
  localStorage.setItem(REMEMBERED, JSON.stringify(ids));
}
