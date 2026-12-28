import { useStrayPress } from "@/lib/click";
import { appStore } from "@/stores/backend";
import { CaptureIndicator } from "./CaptureIndicator";
import { Logo } from "./Logo";
import { WindowControls } from "./WindowControls";

/**
 * Replaces the frame of Windows. Tauri moves the window and maximises it on a double click wherever
 * `data-tauri-drag-region` applies; `deep` includes everything inside except buttons.
 * It stays usable while a dialog is open.
 */
export function TitleBar() {
  const ready = appStore((state) => state.phase === "ready");
  // The button that stops a session goes away with it. The press would maximise the window.
  const onMouseDown = useStrayPress((event) => event.stopPropagation());
  return (
    <header
      data-tauri-drag-region="deep"
      data-stays-usable
      onMouseDown={onMouseDown}
      className="pointer-events-auto relative z-50 grid h-10 shrink-0 grid-cols-[1fr_minmax(0,auto)_1fr] items-center gap-4"
    >
      <div className="flex items-center gap-2.5 pl-4.5">
        <Logo />
        <span className="font-semibold text-sm tracking-[0.08em]">LINGUA</span>
      </div>
      <div className="flex min-w-0 justify-center">{ready && <CaptureIndicator />}</div>
      <div className="flex h-full justify-end">
        <WindowControls />
      </div>
    </header>
  );
}
