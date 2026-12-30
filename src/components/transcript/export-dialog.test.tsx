import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { disconnect } from "@/stores/start";
import { startApp } from "@/test/app";
import { appError } from "@/test/backend";
import { ExportDialog, parseShift } from "./export-dialog";

afterEach(disconnect);

async function open(sessionId: string, commands: Parameters<typeof startApp>[0] = {}) {
  const user = userEvent.setup();
  const backend = await startApp({
    commands: {
      render_export: ({ options }) => `preview ${(options as { format: string }).format}`,
      get_session: () => ({ session: { title: "All applications", captureLabel: "All applications" } }),
      ...commands?.commands,
    },
  });
  render(
    <TooltipProvider>
      <ExportDialog sessionId={sessionId} trigger={<button type="button">Export</button>} />
    </TooltipProvider>,
  );
  await user.click(screen.getByRole("button", { name: "Export" }));
  await screen.findByText(/^preview/);
  return { user, backend };
}

const button = (name: string) => screen.getByRole("button", { name });

it("reads seconds in the ways people write them", () => {
  expect(["1.5", "1,5", "-2", "+.25", "", "−3"].map(parseShift)).toEqual([1500, 1500, -2000, 250, 0, -3000]);
  expect(["abc", "1.2.3", "1e3", "-", "99999999"].map(parseShift)).toEqual([null, null, null, null, null]);
});

it("saves what was chosen, and stays open when the user gives no file name", async () => {
  let path: string | null = null;
  const { user, backend } = await open("s1", { commands: { export_session: () => path } });
  await user.click(screen.getByRole("radio", { name: "WebVTT" }));
  await user.click(screen.getByRole("radio", { name: "Both" }));
  await user.click(screen.getByRole("switch", { name: "Speaker names" }));
  await user.clear(screen.getByRole("textbox", { name: "Shift" }));
  await user.type(screen.getByRole("textbox", { name: "Shift" }), "-1,5");
  await user.click(button("Save file"));
  const options = {
    format: "vtt",
    content: "both",
    includeSpeakers: true,
    includeTimestamps: true,
    offsetMs: -1500,
    unnamedSpeaker: "Speaker {number}",
  };
  const names = { kind: "WebVTT subtitles", title: "All applications" };
  await waitFor(() => expect(backend.argsOf("export_session")).toEqual([{ sessionId: "s1", options, ...names }]));
  expect(backend.argsOf("render_export").at(-1)).toEqual({ sessionId: "s1", options });
  await waitFor(() => expect(button("Save file")).toBeEnabled());

  path = "film.vtt";
  await user.click(button("Save file"));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
});

it("remembers the last choice, but shifts only the session it was made for", async () => {
  await open("another");
  expect(screen.getByRole("radio", { name: "WebVTT" })).toBeChecked();
  expect(screen.getByRole("textbox", { name: "Shift" })).toHaveValue("0");
});

it("does not save with a shift that is no number", async () => {
  const { user } = await open("s1");
  await user.type(screen.getByRole("textbox", { name: "Shift" }), "x");
  expect(screen.getByText("Enter seconds, for example 1.5 or -2.")).toBeInTheDocument();
  expect(button("Save file")).toBeDisabled();
  expect(button("Copy")).toBeDisabled();
});

it("copies the format that is chosen, even before its preview has arrived", async () => {
  const { user } = await open("s3");
  await user.click(screen.getByRole("radio", { name: "Text" }));
  await user.click(button("Copy"));
  await vi.waitFor(async () => expect(await navigator.clipboard.readText()).toBe("preview txt"));
});

it("says in the dialog why the file could not be saved", async () => {
  const { user } = await open("s4", {
    commands: {
      export_session: () => {
        throw appError("internal", "The file could not be written.", "Choose another folder.");
      },
    },
  });
  await user.click(button("Save file"));
  expect(await screen.findByText(/The file could not be written\./)).toBeInTheDocument();
  expect(button("Save file")).toBeEnabled();
});
