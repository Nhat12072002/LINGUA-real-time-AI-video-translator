import { LocateFixed } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { Switch } from "@/components/ui/switch";
import { ipc } from "@/lib/ipc";
import { showError, showSuccess } from "@/lib/notify";
import { settingsSaved, useSection, useSettings } from "@/stores/settings";
import { Caution, type CompactProps, Setting } from "./setting";

/** A window that lets clicks through cannot be clicked, so the way back is named where it is switched on. */
function WayBack({ keys, active }: { keys: string; active: boolean }) {
  if (!keys) return <Caution>There is no shortcut to unlock the window. You can only unlock it here.</Caution>;
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      <Kbd keys={keys} />
      {active ? "unlocks it again." : "is the way back."}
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
        label="Show the subtitle window"
        description="It floats above the video and never takes the keyboard."
        note={visible && empty && "It stays empty, because all subtitles are switched off."}
      >
        <Switch checked={visible} onChange={(on) => void setOverlay({ visible: on })} />
      </Setting>
      <Setting
        compact={compact}
        inline
        label="Lock its position"
        description="It cannot be moved or resized by accident. Unlock it to drag it somewhere else."
      >
        <Switch checked={locked} onChange={(on) => void setOverlay({ locked: on })} />
      </Setting>
      <Setting
        compact={compact}
        inline
        label="Let clicks through"
        description="The mouse reaches the video below the subtitles."
        note={
          locked ? <WayBack keys={unlockKeys} active={clickThrough} /> : "Only while the position is locked."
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
          label="Position"
          description="Brings the window back when it is out of sight, for example on a screen that is gone."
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
      showSuccess("The subtitle window is back in its first place");
    } catch (error) {
      showError(error);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button size="sm" icon={LocateFixed} busy={busy} onClick={() => void reset()} className="self-start">
      Reset position
    </Button>
  );
}
