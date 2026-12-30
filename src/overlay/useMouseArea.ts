import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { ipc, type MouseArea } from "@/lib/ipc";

/** Room around the text, so that it is easy to catch. Logical pixels. */
const MARGIN = 10;

/**
 * Tells the backend where this window needs the mouse. Everywhere else the mouse reaches the video below,
 * because an invisible window must not cover the buttons of a player.
 */
export function useMouseArea(overlay: RefObject<HTMLElement | null>, whole: boolean) {
  // A new window lets the mouse through everywhere.
  const told = useRef("null");

  const tell = useEffectEvent(() => {
    if (!overlay.current) return;
    const area = whole ? toArea(overlay.current.getBoundingClientRect(), 0) : areaOfContent(overlay.current);
    const text = JSON.stringify(area);
    if (text === told.current) return;
    told.current = text;
    ipc.setOverlayMouseArea(area).catch((error: unknown) => {
      told.current = "";
      console.error("The mouse area of the overlay could not be changed.", error);
    });
  });

  // Every new line changes the area. The subtitles have done their own layout before this runs.
  useLayoutEffect(() => tell());

  useEffect(() => {
    const observer = new ResizeObserver(() => tell());
    if (overlay.current) observer.observe(overlay.current);
    const again = () => requestAnimationFrame(() => tell());
    document.fonts?.addEventListener("loadingdone", again);
    return () => {
      observer.disconnect();
      document.fonts?.removeEventListener("loadingdone", again);
    };
  }, [overlay]);
}

const CONTENT = ".subtitles-line:not([hidden]) .subtitles-box, .overlay-tools, .overlay-goodbye";

/** The text and the buttons, as far as they are visible. */
function areaOfContent(overlay: HTMLElement): MouseArea | null {
  const boxes = [...overlay.querySelectorAll(CONTENT)]
    .map((element) => element.getBoundingClientRect())
    .filter((box) => box.width > 0 && box.height > 0);
  if (boxes.length === 0) return null;
  const left = Math.min(...boxes.map((box) => box.left));
  const top = Math.min(...boxes.map((box) => box.top));
  const right = Math.max(...boxes.map((box) => box.right));
  const bottom = Math.max(...boxes.map((box) => box.bottom));
  return toArea(new DOMRect(left, top, right - left, bottom - top), MARGIN);
}

/** The backend counts in physical pixels, like the mouse of Windows. */
function toArea(box: DOMRect, margin: number): MouseArea {
  const scale = window.devicePixelRatio;
  const x = Math.floor((box.left - margin) * scale);
  const y = Math.floor((box.top - margin) * scale);
  return {
    x,
    y,
    width: Math.max(Math.ceil((box.right + margin) * scale) - x, 0),
    height: Math.max(Math.ceil((box.bottom + margin) * scale) - y, 0),
  };
}
