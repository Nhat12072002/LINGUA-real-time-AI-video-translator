/** What a double click means for buttons that change with the first click. */
import { type MouseEvent, useRef } from "react";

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
