import { act, cleanup, render, waitFor } from "@testing-library/react";
import { useRef } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { appError, mockBackend } from "@/test/backend";
import { useMouseArea } from "./useMouseArea";

type Box = [left: number, top: number, width: number, height: number];

/** jsdom has no layout, so every element says itself where it is. */
beforeEach(() => {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const [left, top, width, height] = JSON.parse(this.getAttribute("data-place") ?? "[0,0,0,0]") as Box;
    return new DOMRect(left, top, width, height);
  });
});

interface Props {
  whole?: boolean;
  lines?: { box: Box; hidden?: boolean }[];
  tools?: Box;
  goodbye?: Box;
}

function Window({ whole = false, lines = [], tools, goodbye }: Props) {
  const overlay = useRef<HTMLDivElement>(null);
  useMouseArea(overlay, whole);
  return (
    <div ref={overlay} data-place="[0,0,800,240]">
      {lines.map(({ box, hidden }) => (
        <div key={String(box)} className="subtitles-line" hidden={hidden}>
          <div className="subtitles-box" data-place={JSON.stringify(box)} />
        </div>
      ))}
      {tools && <div className="overlay-tools" data-place={JSON.stringify(tools)} />}
      {goodbye && <div className="overlay-goodbye" data-place={JSON.stringify(goodbye)} />}
    </div>
  );
}

function open(props: Props, answer: () => unknown = () => null) {
  const { argsOf } = mockBackend({ set_overlay_mouse_area: answer }, "overlay");
  const view = render(<Window {...props} />);
  return {
    areas: () => argsOf("set_overlay_mouse_area").map(({ area }) => area),
    show: (next: Props) => view.rerender(<Window {...next} />),
  };
}

it("lets the mouse through everywhere until there is something to catch", () => {
  const { areas, show } = open({});
  // A new window does that anyway, so there is nothing to tell.
  expect(areas()).toEqual([]);
  show({ lines: [{ box: [200, 150, 400, 40] }] });
  expect(areas()).toEqual([{ x: 190, y: 140, width: 420, height: 60 }]);
  show({});
  expect(areas().at(-1)).toBeNull();
});

it("covers all visible lines and the tools, and no line that had to make room", () => {
  const { areas } = open({
    lines: [{ box: [0, 0, 700, 40], hidden: true }, { box: [300, 120, 200, 40] }, { box: [200, 170, 400, 60] }],
    tools: [600, 20, 180, 36],
  });
  expect(areas()).toEqual([{ x: 190, y: 10, width: 600, height: 230 }]);
});

it("takes the mouse over the message with the button that brings the subtitles back", () => {
  const { areas } = open({ goodbye: [150, 190, 490, 40] });
  expect(areas()).toEqual([{ x: 140, y: 180, width: 510, height: 60 }]);
});

it("takes the whole window while the user arranges it", () => {
  const { areas } = open({ whole: true, lines: [{ box: [200, 150, 400, 40] }] });
  expect(areas()).toEqual([{ x: 0, y: 0, width: 800, height: 240 }]);
});

it("counts in the pixels of the screen, and never cuts one off", () => {
  vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(1.25);
  const { areas } = open({ lines: [{ box: [101, 101, 101, 21] }] });
  // From 113.75 to 265 and from 113.75 to 165.
  expect(areas()).toEqual([{ x: 113, y: 113, width: 152, height: 52 }]);
});

it("tells an area once, however often the page draws", () => {
  const lines: Props["lines"] = [{ box: [200, 150, 400, 40] }];
  const { areas, show } = open({ lines });
  show({ lines });
  show({ lines: [...lines] });
  expect(areas()).toHaveLength(1);
});

it("tells it again after the backend could not take it", async () => {
  const log = vi.spyOn(console, "error").mockImplementation(() => {});
  let broken = true;
  const lines: Props["lines"] = [{ box: [200, 150, 400, 40] }];
  const { areas, show } = open({ lines }, () => {
    if (broken) throw appError("internal", "No window.");
    return null;
  });
  await waitFor(() => expect(log).toHaveBeenCalled());
  broken = false;
  show({ lines });
  show({ lines });
  expect(areas()).toHaveLength(2);
});

it("measures again when the window changes its size or a font arrives", () => {
  const observed: ResizeObserverCallback[] = [];
  const disconnect = vi.fn();
  vi.spyOn(window, "ResizeObserver").mockImplementation(
    class {
      constructor(callback: ResizeObserverCallback) {
        observed.push(callback);
      }
      observe() {}
      unobserve() {}
      disconnect = disconnect;
    },
  );
  const { areas } = open({ lines: [{ box: [200, 150, 400, 40] }] });
  // The page itself does not draw again when only the layout changes.
  document.querySelector(".subtitles-box")?.setAttribute("data-place", "[100,150,600,40]");
  act(() => observed.forEach((callback) => callback([], new ResizeObserver(() => {}))));
  expect(areas().at(-1)).toEqual({ x: 90, y: 140, width: 620, height: 60 });
  cleanup();
  expect(disconnect).toHaveBeenCalled();
});
