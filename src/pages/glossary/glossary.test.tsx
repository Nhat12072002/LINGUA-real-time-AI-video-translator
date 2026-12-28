import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it } from "vitest";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import { giveElementsASize, testConnection, testModel, testProvider } from "@/components/voices/testVoice";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { appError } from "@/test/backend";
import type { GlossaryEntry, GlossaryInput } from "@/types";
import GlossaryPage from ".";
import { glossaryStore } from "./store";

// On a computer that is busy with something else, one search by role can take a second.
configure({ asyncUtilTimeout: 10_000 });
beforeAll(() => {
  giveElementsASize();
  Element.prototype.scrollTo = () => {};
});
afterEach(() => {
  disconnect();
  glossaryStore.setState({ entries: null, error: null });
});

const entry = (id: string, sourceTerm: string, change: Partial<GlossaryEntry> = {}): GlossaryEntry => ({
  id,
  sourceTerm,
  targetTerm: `${sourceTerm} vi`,
  sourceLanguage: "en",
  targetLanguage: "vi",
  kind: "term",
  caseSensitive: false,
  note: null,
  enabled: true,
  createdAt: 1000,
  updatedAt: 1000,
  ...change,
});

const ENTRIES: [GlossaryEntry, GlossaryEntry, GlossaryEntry] = [
  entry("1", "harbour", { note: "Not the airport", createdAt: 3000 }),
  entry("2", "Élise", { kind: "character_name", sourceLanguage: "fr" }),
  entry("3", "LINGUA", { kind: "keep_original", targetTerm: "LINGUA", sourceLanguage: null, targetLanguage: null, createdAt: 2000 }),
];

type Options = NonNullable<Parameters<typeof startApp>[0]>;

async function open(entries: GlossaryEntry[] = ENTRIES, { state, commands }: Options = {}) {
  let count = 0;
  const user = userEvent.setup();
  const backend = await startApp({
    state,
    commands: {
      list_glossary: () => entries,
      save_glossary_entry: ({ input }) => {
        count += 1;
        const { id, ...rest } = input as GlossaryInput;
        return { ...rest, id: id ?? `new-${count}`, createdAt: 9000, updatedAt: 9000 };
      },
      delete_glossary_entry: () => null,
      ...commands,
    },
  });
  render(
    <TooltipProvider>
      <GlossaryPage />
      <Toaster />
    </TooltipProvider>,
  );
  return { user, backend };
}

const rows = () => screen.getAllByRole("row").slice(1);
const terms = () => rows().map((row) => within(row).getAllByRole("gridcell")[0]?.querySelector("span")?.textContent);
const row = (name: string) => screen.getByRole("row", { name: new RegExp(`^${name}`) });

it("sorts by the column that is clicked, and shows only what is searched for", async () => {
  const { user } = await open();
  await waitFor(() => expect(terms()).toEqual(["Élise", "harbour", "LINGUA"]));
  await user.click(screen.getByRole("button", { name: "Original" }));
  expect(terms()).toEqual(["LINGUA", "harbour", "Élise"]);
  await user.click(screen.getByRole("button", { name: "Added" }));
  expect(terms()).toEqual(["harbour", "LINGUA", "Élise"]);
  expect(screen.getByRole("columnheader", { name: "Added" })).toHaveAttribute("aria-sort", "descending");

  const search = screen.getByRole("searchbox", { name: "Search the glossary" });
  await user.type(search, "elis");
  await waitFor(() => expect(terms()).toEqual(["Élise"]));
  await user.clear(search);
  await user.click(screen.getByRole("radio", { name: "Keep original" }));
  expect(terms()).toEqual(["LINGUA"]);
  expect(row("LINGUA")).toHaveTextContent("Stays as it is");
});

it("switches an entry off at once and back on when that cannot be saved", async () => {
  let works = true;
  const { user, backend } = await open(ENTRIES, {
    commands: {
      save_glossary_entry: ({ input }) => {
        if (!works) throw appError("database", "The entry could not be saved.");
        return input;
      },
    },
  });
  const harbour = await screen.findByRole("switch", { name: "Use harbour" });
  await user.click(harbour);
  expect(harbour).not.toBeChecked();
  const { createdAt: _, updatedAt: __, ...input } = entry("1", "harbour", { note: "Not the airport" });
  await waitFor(() => expect(backend.argsOf("save_glossary_entry")).toEqual([{ input: { ...input, enabled: false } }]));
  works = false;
  await user.click(harbour);
  expect(await screen.findByText("The entry could not be saved.")).toBeInTheDocument();
  expect(harbour).not.toBeChecked();
});

it("is used with the keyboard alone: edit, delete and undo", async () => {
  const { user, backend } = await open();
  await waitFor(() => expect(rows()).toHaveLength(3));
  act(() => row("Élise").focus());
  await user.keyboard("{ArrowDown}");
  expect(row("harbour")).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("textbox", { name: "Original" })).toHaveValue("harbour");
  await user.keyboard("{Escape}");
  await waitFor(() => expect(row("harbour")).toHaveFocus());

  await user.keyboard("{Delete}");
  expect(terms()).toEqual(["Élise", "LINGUA"]);
  expect(row("LINGUA")).toHaveFocus();
  await screen.findByText("“harbour” was deleted");
  expect(backend.argsOf("delete_glossary_entry")).toEqual([{ id: "1" }]);
  // The key is still held down, and the next row has the focus.
  expect(fireEvent.keyDown(row("LINGUA"), { key: "Delete", repeat: true })).toBe(false);
  expect(terms()).toEqual(["Élise", "LINGUA"]);
  await user.keyboard("{Control>}z{/Control}");
  await waitFor(() => expect(row("harbour")).toHaveFocus());
  expect(backend.argsOf("save_glossary_entry")).toMatchObject([{ input: { id: null, sourceTerm: "harbour", note: "Not the airport" } }]);
  await user.keyboard("{Control>}z{/Control}");
  expect(backend.argsOf("save_glossary_entry")).toHaveLength(1);
});

it("brings a deleted entry back from the toast", async () => {
  const { user } = await open([ENTRIES[0]]);
  await user.click(await screen.findByRole("button", { name: "Delete harbour" }));
  // Nothing is left, so the page explains itself again.
  expect(screen.getByRole("button", { name: "Add your first entry" })).toBeInTheDocument();
  await user.click(await screen.findByRole("button", { name: "Undo" }));
  await waitFor(() => expect(terms()).toEqual(["harbour"]));
});

it("keeps an entry that could not be deleted", async () => {
  const { user } = await open([ENTRIES[0]], {
    commands: {
      delete_glossary_entry: () => {
        throw appError("database", "The entry could not be deleted.");
      },
    },
  });
  await user.click(await screen.findByRole("button", { name: "Delete harbour" }));
  expect(await screen.findByText("The entry could not be deleted.")).toBeInTheDocument();
  expect(terms()).toEqual(["harbour"]);
});

it("adds the word that was searched for, and shows it although the filter would hide it", async () => {
  const { user, backend } = await open();
  await user.click(await screen.findByRole("radio", { name: "Names" }));
  await user.type(screen.getByRole("searchbox"), "Iron Harbor");
  await user.click(await screen.findByRole("button", { name: "Add it" }));
  const dialog = within(await screen.findByRole("dialog"));
  await user.click(dialog.getByRole("radio", { name: /Keep original/ }));
  await user.click(dialog.getByRole("button", { name: "Add entry" }));
  await waitFor(() => expect(terms()).toHaveLength(4));
  expect(terms()).toContain("Iron Harbor");
  expect(backend.argsOf("save_glossary_entry")).toMatchObject([
    { input: { id: null, sourceTerm: "Iron Harbor", targetTerm: "Iron Harbor", kind: "keep_original", targetLanguage: "vi" } },
  ]);
});

it("says who uses the glossary, and switches it off for all entries", async () => {
  const provider = (glossary: boolean) => {
    const local = testProvider("local");
    return { ...local, services: local.services.map((s) => ({ ...s, service: "translation" as const, capabilities: { ...s.capabilities, glossary } })) };
  };
  const connections = [testConnection("local", "local", { name: "This computer" })];
  const { user } = await open(ENTRIES, { state: { connections, providers: [provider(true)] } });
  expect(await screen.findByText("This computer translates with your glossary.")).toBeInTheDocument();
  await user.click(screen.getByRole("switch", { name: "Use the glossary" }));
  await act(settingsSaved);
  expect(getBackend().settings.translation.useGlossary).toBe(false);
  expect(screen.getByText("The glossary is switched off.")).toBeInTheDocument();
});

it("says that the quick translation ignores the glossary, and offers the model that uses it", async () => {
  const local = testProvider("local");
  const translator = {
    ...local,
    services: local.services.map((s) => ({ ...s, service: "translation" as const, capabilities: { ...s.capabilities, glossary: true } })),
  };
  const models = [
    testModel("large", { kind: "translation", name: "Large model", downloadBytes: 1_300_000_000 }),
    testModel("quick-vi", { kind: "quick_translation", installed: true }),
  ];
  const { user, backend } = await open(ENTRIES, {
    state: { connections: [testConnection("local", "local", { name: "This computer" })], providers: [translator] },
    commands: { list_local_models: () => models, list_voices: () => [], download_models: () => null },
  });
  expect(await screen.findByText("Quick translation cannot use a glossary, so these entries have no effect.")).toBeInTheDocument();
  expect(screen.getByText("It works with the large model.")).toBeInTheDocument();
  await user.click(await screen.findByRole("button", { name: "Download Large model (1.3 GB)" }));
  expect(backend.argsOf("download_models")).toEqual([{ ids: ["large"] }]);
});

it("warns when the chosen translator cannot use a glossary", async () => {
  const local = testProvider("local");
  const translator = { ...local, services: local.services.map((service) => ({ ...service, service: "translation" as const })) };
  await open([], { state: { connections: [testConnection("local", "local")], providers: [translator] } });
  expect(await screen.findByText(/cannot use a glossary/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Change translator" })).toBeInTheDocument();
});
