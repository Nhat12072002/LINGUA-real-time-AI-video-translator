/** What a double click means when the first click has changed the page. Many people double-click everything. */
import { type MouseEvent, useRef } from "react";

let clicks = 0;
window.addEventListener("click", ({ detail }) => (clicks = detail), { capture: true });

/** Whether the click that is being handled is the second one of a double click. Only the first one was aimed at anything. */
export const isSecondClick = () => clicks > 1;

/** The control under the mouse. React often keeps the element of a button that does something else from now on. */
function aimOf(target: EventTarget | null) {
  const around = (selector: string) => (target instanceof Element ? target.closest(selector) : null);
  const control = around("button, a, input, select, textarea, label") ?? around("[role]");
  const name = control instanceof HTMLButtonElement ? (control.getAttribute("aria-label") ?? control.textContent) : null;
  return { control, name };
}

const POPUPS = "[data-radix-popper-content-wrapper]";

/** An open menu, list or popover keeps everything else from being pressed. Such a press only closes it. */
function closesPopup(target: EventTarget | null) {
  const isOpen = document.querySelector(`${POPUPS} :is([role="menu"], [role="listbox"], [role="dialog"])`) !== null;
  return isOpen && !(target instanceof Element && target.closest(POPUPS));
}

/**
 * The second click of a double click was meant for the control that stood there at the first one. When another one has
 * taken its place, for example the next row of a list, that click is dropped. One call covers the whole window.
 */
export function dropStrayClicks() {
  let first = aimOf(null);
  let onlyCloses = false;
  // The press before has only closed a popup. The browser counts it, but nobody has been clicked yet.
  let isFirst = false;
  window.addEventListener(
    "pointerdown",
    (event) => {
      isFirst = onlyCloses;
      onlyCloses = closesPopup(event.target);
    },
    { capture: true },
  );
  window.addEventListener(
    "click",
    (event) => {
      // A key counts as zero clicks.
      if (event.detail === 1 || isFirst) first = aimOf(event.target);
      if (event.detail < 2) return;
      const { control, name } = aimOf(event.target);
      // Beside every control nothing happens. A dialog that is closed by such a click looks at it itself.
      if (control === null || (control === first.control && name === first.name)) return;
      event.preventDefault();
      event.stopPropagation();
    },
    { capture: true },
  );
}

/**
 * For a button that takes the place of another one, such as "Stop" that of "Play". The second click of a double click
 * still means the button before, so it does nothing.
 */
export const onFirstClick = (action: () => void) => (event: MouseEvent) => {
  // A key counts as zero clicks.
  if (event.detail < 2) action();
};

/**
 * For `onMouseDown` of an area with buttons that disappear when they are pressed. The second press of a double click
 * then lands on what is there instead. `cancel` keeps that press from having an effect.
 */
export function useStrayPress(cancel: (event: MouseEvent) => void) {
  const beganOnButton = useRef(false);
  return (event: MouseEvent) => {
    if (event.detail > 1 && beganOnButton.current) cancel(event);
    else beganOnButton.current = event.target instanceof Element && event.target.closest("button") !== null;
  };
}
