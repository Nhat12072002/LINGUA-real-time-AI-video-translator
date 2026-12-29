import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Star } from "lucide-react";
import { type FormEvent, type ReactNode, useState } from "react";
import { expect, it, vi } from "vitest";
import { appError } from "@/test/backend";
import { routerStore } from "@/stores/router";
import { Button, IconButton } from "./button";
import { ColorField, parseHex } from "./color-field";
import { Combobox } from "./combobox";
import { ConfirmDialog, Dialog } from "./dialog";
import { DropdownMenu } from "./dropdown-menu";
import { ErrorNotice } from "./error-notice";
import { Field } from "./field";
import { Input, SearchInput } from "./input";
import { Kbd } from "./kbd";
import { Panel, SettingRow } from "./panel";
import { SegmentedControl } from "./segmented-control";
import { Select } from "./select";
import { Slider } from "./slider";
import { Switch } from "./switch";
import { TooltipProvider } from "./tooltip";

const show = (children: ReactNode) => render(<TooltipProvider>{children}</TooltipProvider>);

it("connects a control with its label, help and error", () => {
  show(
    <Field label="API key" help="From your account page." error="The key is too short.">
      <Input value="" onChange={() => {}} />
    </Field>,
  );
  const input = screen.getByLabelText("API key");
  expect(input).toHaveAccessibleDescription("The key is too short. From your account page.");
  expect(input).toBeInvalid();
});

it("names every kind of control in a setting row", () => {
  show(
    <Panel title="Test" padded={false}>
      <SettingRow label="Voice">
        <Switch checked onChange={() => {}} />
      </SettingRow>
      <SettingRow label="Size">
        <Slider value={20} min={10} max={40} onChange={() => {}} format={(value) => `${value} px`} />
      </SettingRow>
      <SettingRow label="Theme">
        <SegmentedControl value="dark" onChange={() => {}} options={[{ value: "dark", label: "Dark" }]} />
      </SettingRow>
      <SettingRow label="Device">
        <Select value={null} onChange={() => {}} options={[{ value: null, label: "Follow Windows" }]} />
      </SettingRow>
    </Panel>,
  );
  expect(screen.getByRole("switch", { name: "Voice" })).toBeChecked();
  expect(screen.getByRole("slider", { name: "Size" })).toHaveAttribute("aria-valuetext", "20 px");
  expect(screen.getByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: /^Device/ })).toBeInTheDocument();
});

it("ignores clicks while a button is busy, and keeps the focus on it", async () => {
  const onClick = vi.fn();
  const { rerender } = render(<Button onClick={onClick}>Save</Button>);
  const button = screen.getByRole("button", { name: "Save" });
  await userEvent.click(button);
  rerender(
    <Button onClick={onClick} busy>
      Save
    </Button>,
  );
  await userEvent.click(button);
  expect(onClick).toHaveBeenCalledTimes(1);
  expect(button).toHaveFocus();
});

it("presses a button once while the Enter key is held down", async () => {
  const save = vi.fn();
  const mark = vi.fn();
  show(
    <>
      <Button onClick={save}>Save</Button>
      <IconButton icon={Star} label="Mark" onClick={mark} />
    </>,
  );
  await userEvent.tab();
  await userEvent.keyboard("{Enter>3/}");
  await userEvent.tab();
  await userEvent.keyboard("{Enter>3/}{Enter}");
  expect([save.mock.calls.length, mark.mock.calls.length]).toEqual([1, 2]);
});

it("explains an icon button also when it is disabled", async () => {
  const onClick = vi.fn();
  show(<IconButton icon={Star} label="Nothing to swap" disabled onClick={onClick} />);
  await userEvent.tab();
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Nothing to swap");
  await userEvent.click(screen.getByRole("button", { name: "Nothing to swap" }));
  expect(onClick).not.toHaveBeenCalled();
});

it("clears a search with Escape before the dialog around it closes", async () => {
  function Example() {
    const [query, setQuery] = useState("");
    return (
      <Dialog open title="Voices" onOpenChange={onOpenChange}>
        <SearchInput label="Search voices" value={query} onChange={setQuery} />
      </Dialog>
    );
  }
  const onOpenChange = vi.fn();
  show(<Example />);
  const input = screen.getByRole("searchbox", { name: "Search voices" });
  await waitFor(() => expect(input).toHaveFocus());
  await userEvent.type(input, "an{Escape}");
  expect(input).toHaveValue("");
  expect(onOpenChange).not.toHaveBeenCalled();
  await userEvent.keyboard("{Escape}");
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it("keeps a dialog open when the second click of a double click lands beside it", async () => {
  const onOpenChange = vi.fn();
  show(
    <Dialog trigger={<Button>Add</Button>} title="Add a term" onOpenChange={onOpenChange}>
      Text
    </Dialog>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const beside = (await screen.findByRole("dialog")).previousElementSibling as Element;
  const click = async (detail: number) => {
    fireEvent.pointerDown(beside, { button: 0, pointerType: "mouse" });
    await act(async () => fireEvent.click(beside, { detail }));
  };
  // The first one can also have chosen something from a list that hangs over the edge of the dialog.
  await click(2);
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  await click(1);
  expect(onOpenChange.mock.calls).toEqual([[true], [false]]);
});

it("does not send off the form of a dialog with the key that has opened it", async () => {
  const save = vi.fn((event: FormEvent) => event.preventDefault());
  show(
    <Dialog open title="Add a term">
      <form onSubmit={save}>
        <Input label="Term" value="cat" onChange={() => {}} />
        <Button type="submit">Save</Button>
      </form>
    </Dialog>,
  );
  await waitFor(() => expect(screen.getByRole("textbox", { name: "Term" })).toHaveFocus());
  await userEvent.keyboard("{Enter>3/}");
  expect(save).toHaveBeenCalledTimes(1);
});

it("lets a select hold null as a value", async () => {
  const onChange = vi.fn();
  show(
    <Select
      label="Device"
      value="a"
      onChange={onChange}
      options={[
        { value: null, label: "Follow Windows" },
        { value: "a", label: "Speakers" },
      ]}
    />,
  );
  screen.getByRole("combobox", { name: "Device" }).focus();
  await userEvent.keyboard("{Enter}");
  await userEvent.click(await screen.findByRole("option", { name: "Follow Windows" }));
  expect(onChange).toHaveBeenCalledExactlyOnceWith(null);
});

it("saves a slider with the keyboard and names the value with its unit", async () => {
  const onChange = vi.fn();
  show(<Slider label="Size" value={20} min={10} max={40} step={2} onChange={onChange} />);
  screen.getByRole("slider", { name: "Size" }).focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(onChange).toHaveBeenCalledExactlyOnceWith(22);
});

it("follows the saved value again after a slider was dragged away and back", () => {
  const onChange = vi.fn();
  const slider = (value: number) => <Slider label="Size" value={value} min={0} max={100} onChange={onChange} />;
  const { rerender } = render(slider(60));
  const thumb = screen.getByRole("slider", { name: "Size" });
  const track = thumb.parentElement?.parentElement as HTMLElement;
  // One pixel for every step, because there is no layout here.
  track.getBoundingClientRect = () => new DOMRect(0, 0, 100, 20);
  track.hasPointerCapture = () => true;
  fireEvent.pointerDown(track, { clientX: 72 });
  expect(thumb).toHaveAttribute("aria-valuetext", "72");
  fireEvent.pointerMove(track, { clientX: 60 });
  fireEvent.pointerUp(track);
  // A browser reports this after every release.
  fireEvent.lostPointerCapture(track);
  expect(onChange).not.toHaveBeenCalled();

  rerender(slider(20));
  expect(thumb).toHaveAttribute("aria-valuetext", "20");
});

it("moves through a segmented control with the arrow keys", async () => {
  const onChange = vi.fn();
  show(
    <SegmentedControl
      label="Theme"
      value="dark"
      onChange={onChange}
      options={[
        { value: "dark", label: "Dark" },
        { value: "light", label: "Light" },
      ]}
    />,
  );
  await userEvent.tab();
  // Radix chooses only while the key is down, as it is for a moment with a real keyboard.
  await userEvent.keyboard("{ArrowRight>}");
  await waitFor(() => expect(onChange).toHaveBeenCalledWith("light"));
});

it("finds an option without accents and chooses it with Enter", async () => {
  const onChange = vi.fn();
  show(
    <Combobox
      label="Font"
      value={null}
      onChange={onChange}
      options={[
        { value: "a", label: "Cỡ đậm" },
        { value: "b", label: "Dam cam" },
        { value: "c", label: "Inter" },
      ]}
    />,
  );
  await userEvent.click(screen.getByRole("combobox", { name: "Font" }));
  await userEvent.keyboard("co dam");
  expect(screen.getAllByRole("option")).toHaveLength(1);
  await userEvent.keyboard("{Enter}");
  expect(onChange).toHaveBeenCalledExactlyOnceWith("a");
});

it("keeps a confirmation open and shows why the action failed", async () => {
  const onConfirm = vi.fn().mockRejectedValueOnce(appError("database", "The database is locked.")).mockResolvedValue(null);
  show(
    <ConfirmDialog
      trigger={<Button>Delete</Button>}
      title="Delete this session?"
      description="This cannot be undone."
      confirmLabel="Delete session"
      onConfirm={onConfirm}
    />,
  );
  await userEvent.click(screen.getByRole("button", { name: "Delete" }));
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await userEvent.click(screen.getByRole("button", { name: "Delete session" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  await userEvent.click(screen.getByRole("button", { name: "Delete session" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
});

it("returns the focus to the button that opened a dialog without a trigger", async () => {
  function Page() {
    const [open, setOpen] = useState<"form" | "question" | null>(null);
    const onOpenChange = () => setOpen(null);
    return (
      <>
        <Button onClick={() => setOpen("form")}>Add</Button>
        <Button onClick={() => setOpen("question")}>Delete</Button>
        <Dialog open={open === "form"} onOpenChange={onOpenChange} title="Add a term">
          Text
        </Dialog>
        <ConfirmDialog
          open={open === "question"}
          onOpenChange={onOpenChange}
          title="Delete it?"
          description="This cannot be undone."
          confirmLabel="Delete term"
          onConfirm={() => {}}
        />
      </>
    );
  }
  show(<Page />);
  for (const name of ["Add", "Delete"]) {
    await userEvent.click(screen.getByRole("button", { name }));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name })).toHaveFocus());
  }
});

it("returns the focus to the button of a menu whose entry opened a dialog", async () => {
  function Example() {
    const [open, setOpen] = useState(false);
    return (
      <>
        <DropdownMenu trigger={<Button>More</Button>} items={[{ label: "Rename", onSelect: () => setOpen(true) }]} />
        <Dialog open={open} onOpenChange={setOpen} title="Rename">
          Text
        </Dialog>
      </>
    );
  }
  show(<Example />);
  await userEvent.click(screen.getByRole("button", { name: "More" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
  await screen.findByRole("dialog");
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.getByRole("button", { name: "More" })).toHaveFocus());
});

it("opens a menu with the keyboard and shows what is checked", async () => {
  const onSelect = vi.fn();
  show(
    <DropdownMenu
      trigger={<IconButton icon={Star} label="More" />}
      items={[
        { label: "Rename", onSelect: () => {} },
        "separator",
        { label: "Show speakers", checked: true, onSelect },
      ]}
    />,
  );
  await userEvent.tab();
  await userEvent.keyboard("{Enter}");
  const menu = await screen.findByRole("menu");
  expect(within(menu).getByRole("menuitemcheckbox", { name: "Show speakers" })).toBeChecked();
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(onSelect).toHaveBeenCalledTimes(1);
});

it("leads from an error to the place that solves it", async () => {
  show(<ErrorNotice error={appError("no_audio_device", "No playback device was found.", "Connect one.")} />);
  await userEvent.click(screen.getByRole("button", { name: "Audio settings" }));
  expect(routerStore.getState().entries.at(-1)).toEqual({ page: "settings", section: "audio" });
});

it("accepts colours only when they are complete", async () => {
  expect(["#fff", "8b7cff", "#12", "red"].map(parseHex)).toEqual(["#FFFFFF", "#8B7CFF", null, null]);
  const onChange = vi.fn();
  show(<ColorField label="Text colour" value="#FFFFFF" onChange={onChange} />);
  const input = screen.getByRole("textbox", { name: "Text colour" });
  await userEvent.clear(input);
  await userEvent.type(input, "#39D9");
  fireEvent.blur(input);
  expect(onChange).not.toHaveBeenCalled();
  expect(input).toHaveValue("#FFFFFF");
  await userEvent.clear(input);
  await userEvent.type(input, "#39d9c5");
  expect(onChange).toHaveBeenCalledExactlyOnceWith("#39D9C5");
});

it("shows a plus as a key of its own", () => {
  const { container } = render(<Kbd keys="Ctrl++" />);
  expect([...container.querySelectorAll("kbd")].map((key) => key.textContent)).toEqual(["Ctrl", "+"]);
});
