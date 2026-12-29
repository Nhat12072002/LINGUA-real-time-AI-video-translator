/** The subtitle window as it lies over a video. The film is drawn, so that no picture of a real one is needed. */
import { createRoot } from "react-dom/client";
import "@/components/subtitles/fonts.css";
import "@/components/subtitles/stage.css";
import { Overlay } from "@/overlay/Overlay";

/** With `hidden`, the button that hides the subtitles has just been pressed. */
export function showOverlay(hidden: boolean) {
  const root = document.getElementById("root");
  if (!root) return;
  createRoot(root).render(
    <div className="stage h-full" data-scene="dark">
      <div className="absolute inset-x-[8%] bottom-[5%] h-55">
        <Overlay />
      </div>
    </div>,
  );
  if (hidden) hideSubtitles();
}

/** The button is only there while the mouse moves over the window. */
function hideSubtitles() {
  document.querySelector(".overlay")?.dispatchEvent(new PointerEvent("pointermove", { bubbles: true }));
  const button = document.querySelector<HTMLElement>('[aria-label="Hide subtitles"]');
  if (button) button.click();
  else requestAnimationFrame(hideSubtitles);
}
