import { LocateFixed } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { Switch } from "@/components/ui/switch";
import { rich, t } from "@/i18n";
import { ipc } from "@/lib/ipc";
import { showError, showSuccess } from "@/lib/notify";
import { settingsSaved, useSection, useSettings } from "@/stores/settings";
import { Caution, type CompactProps, Setting } from "./setting";

/** Nobody can click a window that lets clicks through, so the keys that unlock it stand beside the switch. */
function UnlockKeys({ keys, active }: { keys: string; active: boolean }) {
  if (!keys) {
    return (
      <Caution>
        {t("There is no shortcut to unlock the window. Unlock it here, or in the menu of the LINGUA icon beside the clock.")}
      </Caution>
    );
  }
  const shortcut = { keys: <Kbd keys={keys} /> };
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      {active ? rich("{keys} unlocks it again.", shortcut) : rich("{keys} unlocks the window afterwards.", shortcut)}
    </span>
  );
}

/** Everything about the floating window with the subtitles, apart from their look. */
export function OverlayControls({ compact }: CompactProps) {
  const [{ visible, locked, clickThrough }, setOverlay] = useSection("overlay");
  const empty = useSettings(({ features }) => !features.originalSubtitles && !features.translatedSubtitles);
  const unlockKeys = useSettings(
    ({ shortcuts }) => shortcuts.find(({ action }) => action === "toggle_overlay_lock")?.keys ?? "",
  );
  return (
    <>
      <Setting
        compact={compact}
        inline
        label={t("Show the subtitle window")}
        description={t("It floats above the video, and what you type still goes to the program below it.")}
        note={visible && empty && t("It stays empty, because all subtitles are switched off.")}
      >
        <Switch checked={visible} onChange={(on) => void setOverlay({ visible: on })} />
      </Setting>
      <Setting
        compact={compact}
        inline
        label={t("Lock its position")}
        description={t("It cannot be moved or resized by accident. Unlock it to drag it somewhere else.")}
      >
        <Switch checked={locked} onChange={(on) => void setOverlay({ locked: on })} />
      </Setting>
      <Setting
        compact={compact}
        inline
        label={t("Let clicks through")}
        description={t("The mouse reaches the video below the subtitles.")}
        note={
          locked ? <UnlockKeys keys={unlockKeys} active={clickThrough} /> : t("Only while the position is locked.")
        }
      >
        <Switch
          checked={clickThrough}
          disabled={!locked}
          onChange={(on) => void setOverlay({ clickThrough: on })}
        />
      </Setting>
      {compact ? (
        <ResetPosition />
      ) : (
        <Setting
          label={t("Position")}
          description={t("Brings the window back when it is out of sight, for example on a screen that is gone.")}
        >
          <ResetPosition />
        </Setting>
      )}
    </>
  );
}

function ResetPosition() {
  const [busy, setBusy] = useState(false);
  const reset = async () => {
    setBusy(true);
    try {
      // A change of the window that is still on its way would bring the old position back.
      await settingsSaved();
      await ipc.resetOverlayPosition();
      showSuccess(t("The subtitle window is back in its first place"));
    } catch (error) {
      showError(error);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button size="sm" icon={LocateFixed} busy={busy} onClick={() => void reset()} className="self-start">
      {t("Reset position")}
    </Button>
  );
}
