import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeAll, expect, it } from "vitest";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { dropStrayClicks } from "./click";

beforeAll(dropStrayClicks);

const click = (name: string, detail: number) => fireEvent.click(screen.getByRole("button", { name }), { detail });

function Words() {
  const [words, setWords] = useState(["one", "two", "three"]);
  return words.map((word) => (
    <button key={word} type="button" aria-label={`Delete ${word}`} onClick={() => setWords(words.filter((other) => other !== word))}>
      <svg data-testid={word} />
    </button>
  ));
}

it("spares the row that moves under the mouse when the one before is deleted", () => {
  render(<Words />);
  const rows = () => screen.getAllByRole("button").map((row) => row.getAttribute("aria-label"));
  click("Delete one", 1);
  click("Delete two", 2);
  fireEvent.click(screen.getByTestId("two"), { detail: 3 });
  expect(rows()).toEqual(["Delete two", "Delete three"]);
  fireEvent.click(screen.getByTestId("two"), { detail: 1 });
  expect(rows()).toEqual(["Delete three"]);
});

function Key() {
  const [removed, setRemoved] = useState(false);
  return (
    <button type="button" onClick={() => setRemoved(!removed)}>
      {removed ? "Keep the key" : "Remove the key"}
    </button>
  );
}

it("does not undo with the second click what the first one has done", () => {
  render(<Key />);
  click("Remove the key", 1);
  click("Keep the key", 2);
  expect(screen.getByRole("button")).toHaveTextContent("Keep the key");
  // From the keyboard every press counts.
  click("Keep the key", 0);
  expect(screen.getByRole("button")).toHaveTextContent("Remove the key");
});

function Counter() {
  const [count, setCount] = useState(0);
  return (
    <>
      <button type="button" onClick={() => setCount(count + 1)}>
        Larger
      </button>
      <output>{count}</output>
    </>
  );
}

it("lets a button that stays the same be clicked as fast as one likes", () => {
  render(<Counter />);
  [1, 2, 3].forEach((detail) => click("Larger", detail));
  expect(screen.getByRole("status")).toHaveTextContent("3");
});

it("counts from the second click when the first one has only closed a menu", async () => {
  render(
    <>
      <Key />
      <DropdownMenu trigger={<button type="button">More</button>} items={[{ label: "Rename", onSelect: () => {} }]} />
    </>,
  );
  const key = screen.getByText("Remove the key");
  await userEvent.click(screen.getByText("More"));
  const press = (target: Element, detail: number) => {
    fireEvent.pointerDown(target, { button: 0, pointerType: "mouse" });
    fireEvent.click(target, { detail });
  };
  // The open menu keeps the page from taking the click.
  press(document.documentElement, 1);
  await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
  press(key, 2);
  press(key, 3);
  expect(key).toHaveTextContent("Keep the key");
});
