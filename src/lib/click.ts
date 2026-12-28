import type { MouseEvent } from "react";

/**
 * For a button that takes the place of another one, such as "Stop" that of "Play". The second click of a double click
 * still means the button before, so it does nothing.
 */
export const onFirstClick = (action: () => void) => (event: MouseEvent) => {
  // A key counts as zero clicks.
  if (event.detail < 2) action();
};
