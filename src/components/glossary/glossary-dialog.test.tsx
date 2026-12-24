import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { testConnection, testProvider } from "@/components/voices/testVoice";
import { updateSection } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { appError } from "@/test/backend";
import type { Bootstrap, GlossaryEntry } from "@/types";
import { GlossaryDialog, type GlossaryDialogProps } from "./glossary-dialog";

afterEach(disconnect);

const entry: GlossaryEntry = {
  id: "g1",
  sourceTerm: "harbour",
  targetTerm: "bến cảng",
  sourceLanguage: "en",
  targetLanguage: "vi",
  kind: "term",
  caseSensitive: true,
  note: "Not the airport",
  enabled: false,
  createdAt: 1,
  updatedAt: 2,
};

type Props = Omit<GlossaryDialogProps, "open" | "onOpenChange">;

function Example(props: Props) {
  const [open, setOpen] = useState(false);
  return (
    <TooltipProvider>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      <GlossaryDialog open={open} onOpenChange={setOpen} {...props} />
    </TooltipProvider>
  );
}

async function open(props: Props = {}, save: () => unknown = () => entry, state: Partial<Bootstrap> = {}) {
  const user = userEvent.setup();
  const backend = await startApp({ state, commands: { save_glossary_entry: save } });
  render(<Example {...props} />);
  await user.click(screen.getByRole("button", { name: "Open" }));
  return { user, saved: () => backend.argsOf("save_glossary_entry") };
}

const field = (name: RegExp) => screen.getByRole("textbox", { name });

it("creates an entry from the words and languages of a line", async () => {
  const onSaved = vi.fn();
  const draft = { sourceTerm: "lighthouse ", sourceLanguage: "en", targetLanguage: "vi" };
  const { user, saved } = await open({ draft, onSaved });
  await user.type(field(/Translation/), "ngọn hải đăng");
  await user.click(screen.getByRole("button", { name: "Add entry" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  const input = {
    id: null,
    sourceTerm: "lighthouse",
    targetTerm: "ngọn hải đăng",
    sourceLanguage: "en",
    targetLanguage: "vi",
    kind: "term",
    caseSensitive: false,
    note: null,
    enabled: true,
  };
  expect(saved()).toEqual([{ input }]);
  // The backend answers with an entry that is switched off, so it changes no translation.
  expect(onSaved).toHaveBeenCalledExactlyOnceWith(entry, false);
});

it("needs no translation for a word that keeps its original", async () => {
  const { user, saved } = await open();
  await user.click(screen.getByRole("button", { name: "Add entry" }));
  expect(screen.getByText("Enter the translation.")).toBeInTheDocument();
  expect(saved()).toEqual([]);
  await user.click(screen.getByRole("radio", { name: "Keep original" }));
  expect(screen.queryByRole("textbox", { name: /Translation/ })).not.toBeInTheDocument();
  await user.type(field(/Word or phrase/), "Netflix{Enter}");
  await waitFor(() => expect(saved()).toHaveLength(1));
  expect(saved()[0]).toMatchObject({ input: { kind: "keep_original", sourceTerm: "Netflix", targetTerm: "Netflix" } });
});

it("replaces an entry as a whole and keeps the text when saving fails", async () => {
  const { user, saved } = await open({ entry }, () => {
    throw appError("database", "The entry could not be saved.");
  });
  await user.clear(field(/Original/));
  await user.type(field(/Original/), "port");
  await user.click(screen.getByRole("button", { name: "Save changes" }));
  expect(await screen.findByText(/The entry could not be saved\./)).toBeInTheDocument();
  expect(field(/Original/)).toHaveValue("port");
  const { createdAt: _, updatedAt: __, ...rest } = entry;
  expect(saved()).toEqual([{ input: { ...rest, sourceTerm: "port" } }]);
});

it("starts with fresh fields every time it opens", async () => {
  const { user } = await open();
  await user.type(field(/Original/), "half");
  await user.keyboard("{Escape}");
  await user.click(await screen.findByRole("button", { name: "Open" }));
  expect(field(/Original/)).toHaveValue("");
});

it("promises an effect only when the translator uses the glossary", async () => {
  const works = "LINGUA uses it for every line that is translated from now on.";
  const { user } = await open();
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription(works);
  await user.keyboard("{Escape}");
  await act(() => updateSection("translation", { useGlossary: false }));
  await user.click(await screen.findByRole("button", { name: "Open" }));
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription("The glossary is switched off, so the entry has no effect yet.");
});

it("says so when the translator cannot use a glossary", async () => {
  const provider = testProvider("local");
  const translator = { ...provider, services: provider.services.map((s) => ({ ...s, service: "translation" as const })) };
  const connections = [testConnection("local", "local", { name: "My translator" })];
  await open({}, undefined, { providers: [translator], connections });
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription(
    "My translator cannot use a glossary, so the entry has no effect yet.",
  );
});
