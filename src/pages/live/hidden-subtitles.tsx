import { EyeOff, X } from "lucide-react";
import { create } from "zustand";
import { keysOf } from "@/components/controls/shortcuts";
import { Button, IconButton } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { rich, t } from "@/i18n";
import { onFirstClick } from "@/lib/click";
import { appStore, getBackend } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { updateSection, useSettings } from "@/stores/settings";

/** Whether the window is to stay hidden. It outlives the page, which is gone while another one is open. */
const useChoice = create(() => ({ leaveHidden: false }));

/** Counts until the window was shown and hidden again, and only for this session. */
function leaveHidden() {
  const { sessionId } = getBackend().status;
  useChoice.setState({ leaveHidden: true });
  const stop = appStore.subscribe(({ backend }) => {
    if (backend && !backend.settings.overlay.visible && backend.status.sessionId === sessionId) return;
    stop();
    useChoice.setState({ leaveHidden: false });
  });
}

/**
 * The way back for everybody who has hidden the subtitles by accident. Others have done it on purpose, so this is no
 * warning, and it can be closed.
 */
export function HiddenSubtitles() {
  const { running } = useSession();
  const isHidden = useSettings(
    ({ overlay, features }) => !overlay.visible && (features.originalSubtitles || features.translatedSubtitles),
  );
  const keys = useSettings(({ shortcuts }) => keysOf(shortcuts, "toggle_overlay"));
  const isWanted = useChoice((choice) => choice.leaveHidden);
  if (!running || !isHidden || isWanted) return null;
  return (
    <div className="flex shrink-0 items-center gap-4 rounded-lg border border-line bg-surface py-2.5 pr-3 pl-4">
      <EyeOff className="size-4 shrink-0 text-ink-2" aria-hidden />
      <p role="status" className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2.5 gap-y-1">
        <span className="font-medium">{t("The subtitle window is hidden.")}</span>{" "}
        {keys && (
          <span className="inline-flex items-center gap-1.5 text-ink-2">
            {rich("{keys} brings it back.", { keys: <Kbd keys={keys} /> })}
          </span>
        )}
      </p>
      <div className="flex gap-2">
        <Button size="sm" onClick={onFirstClick(() => void updateSection("overlay", { visible: true }))}>
          {t("Show it")}
        </Button>
        <IconButton size="sm" icon={X} label={t("Leave it hidden")} onClick={leaveHidden} />
      </div>
    </div>
  );
}
