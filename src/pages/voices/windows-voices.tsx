import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import { reloadVoices } from "@/stores/voices";

/** The page of the Windows settings on which voices are added. The backend knows this address. */
const SPEECH_SETTINGS = "ms-settings:speech";

/** Windows has free voices for many languages, but it installs only the ones of its own language. */
export function WindowsVoices() {
  const [opening, setOpening] = useState(false);

  async function open() {
    setOpening(true);
    // Whoever comes back wants to see the new voices.
    window.addEventListener("focus", () => void reloadVoices(), { once: true });
    try {
      await ipc.openUrl(SPEECH_SETTINGS);
    } catch (error) {
      showError(error);
    } finally {
      setOpening(false);
    }
  }

  return (
    <Panel
      title={t("More free voices")}
      description={t("Windows has voices for many languages. Add them in its settings, and they appear here.")}
    >
      <Button icon={ExternalLink} busy={opening} onClick={() => void open()} className="w-full">
        {t("Open Windows settings")}
      </Button>
    </Panel>
  );
}
