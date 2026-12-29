import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { showError } from "@/lib/notify";

function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const window = getCurrentWindow();
    let active = true;
    const update = () =>
      window.isMaximized().then(
        (value) => active && setMaximized(Boolean(value)),
        (error: unknown) => console.error(error),
      );
    void update();
    // The window can also be maximised by dragging, by a double click or with the keyboard.
    const listening = window.onResized(update);
    listening.catch((error: unknown) => console.error(error));
    return () => {
      active = false;
      listening.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return maximized;
}

/** The symbols of Windows 11, drawn on whole pixels. */
const SYMBOLS = {
  minimize: "M0 5.5h10",
  maximize: "M1.5.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z",
  restore: "M1.5 2.5h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM2.7.5h5.3a1.5 1.5 0 0 1 1.5 1.5v5.3",
  close: "M.5.5l9 9M9.5.5l-9 9",
};

function ControlButton({
  symbol,
  label,
  onClick,
}: {
  symbol: keyof typeof SYMBOLS;
  label: string;
  onClick: () => Promise<void>;
}) {
  return (
    <button
      type="button"
      // The same as in other Windows applications: Tab skips these, Alt+F4 and Win+arrows do their work.
      tabIndex={-1}
      aria-label={label}
      title={label}
      onClick={() => onClick().catch(showError)}
      className={cn(
        "flex h-full w-11.5 items-center justify-center text-ink-2 transition-colors duration-120 hover:bg-hover hover:text-ink",
        symbol === "close" && "hover:bg-[#c42b1c] hover:text-white active:bg-[#b3271a]",
      )}
    >
      <svg viewBox="0 0 10 10" className="size-2.5 overflow-visible" aria-hidden>
        <path d={SYMBOLS[symbol]} fill="none" stroke="currentColor" />
      </svg>
    </button>
  );
}

export function WindowControls() {
  const maximized = useMaximized();
  const window = getCurrentWindow();
  return (
    <div className="flex h-full shrink-0">
      <ControlButton symbol="minimize" label={t("Minimize")} onClick={() => window.minimize()} />
      <ControlButton
        symbol={maximized ? "restore" : "maximize"}
        label={maximized ? t("Restore") : t("Maximize")}
        onClick={() => window.toggleMaximize()}
      />
      <ControlButton symbol="close" label={t("Close")} onClick={() => window.close()} />
    </div>
  );
}
