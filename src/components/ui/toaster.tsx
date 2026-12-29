import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from "lucide-react";
import type { CSSProperties } from "react";
import { Toaster as Sonner } from "sonner";
import { t } from "@/i18n";
import { useTheme } from "@/lib/theme";
import { useRoute } from "@/stores/router";

const colors: CSSProperties & Record<`--${string}`, string> = {
  "--normal-bg": "var(--popup)",
  "--normal-border": "var(--line-strong)",
  "--normal-text": "var(--ink)",
  "--border-radius": "12px",
  "--width": "372px",
  // The close button at the right, where Windows has it.
  "--toast-close-button-start": "unset",
  "--toast-close-button-end": "0",
  "--toast-close-button-transform": "translate(35%, -35%)",
};

/** Space around the toasts. */
const EDGE = 16;
/** The setup has its buttons in the corner where the toasts appear, so they stay above them. */
const ABOVE_FOOTER = 84;

/** Draws the toasts of `showError`, `showSuccess` and the backend. Mounted once by the application. */
export function Toaster() {
  const bottom = useRoute().page === "setup" ? ABOVE_FOOTER : EDGE;
  return (
    <Sonner
      theme={useTheme()}
      position="bottom-right"
      offset={{ bottom, right: EDGE }}
      gap={10}
      closeButton
      containerAriaLabel={t("Notifications")}
      style={colors}
      icons={{
        info: <Info className="size-4 text-accent" />,
        success: <CircleCheck className="size-4 text-success" />,
        warning: <TriangleAlert className="size-4 text-warning" />,
        error: <CircleAlert className="size-4 text-danger" />,
        close: <X className="size-3" />,
      }}
      toastOptions={{
        closeButtonAriaLabel: t("Close toast"),
        classNames: {
          toast: "pointer-events-auto! items-start! gap-2.5! p-3.5! font-sans! shadow-popup! border-0!",
          icon: "mt-0.5! m-0!",
          title: "font-medium! text-sm!",
          description: "mt-0.5 text-ink-2! text-xs!",
          actionButton:
            "h-7! self-center rounded-md! border! border-line-strong! border-solid! bg-raised! px-2.5! font-medium! text-ink! text-xs!",
          closeButton: "border-line-strong! bg-popup! text-ink-2!",
        },
      }}
    />
  );
}
