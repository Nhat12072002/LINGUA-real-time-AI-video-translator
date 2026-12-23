import { CloudOff, TriangleAlert, Unplug, type LucideIcon } from "lucide-react";
import { joinWords } from "@/components/providers/services";
import { SetupNeed } from "@/components/providers/setup-need";
import { ErrorNotice } from "@/components/ui/error-notice";
import { useSession } from "@/stores/session";
import { useSetup } from "@/stores/setup";
import type { EngineStatus } from "@/types";
import type { Sound } from "./sound";

function Warning({ icon: Icon, title, text }: { icon: LucideIcon; title: string; text?: string }) {
  return (
    <div role="status" className="flex items-start gap-3 rounded-lg border border-warning/30 bg-warning/8 px-4 py-2.5">
      <Icon className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
      <p className="min-w-0 text-pretty">
        <span className="font-medium">{title}</span> {text && <span className="text-ink-2">{text}</span>}
      </p>
    </div>
  );
}

/** What stands still without the internet, and what goes on. */
function describeOffline({ recognition, translation, speech }: EngineStatus): string {
  if (recognition && !recognition.isLocal) {
    return `${recognition.name} cannot be reached, so no new lines appear. LINGUA keeps listening and tries again.`;
  }
  const names = [translation, speech].flatMap((service) => (service && !service.isLocal ? [service.name] : []));
  const paused = names.length > 0 ? `${joinWords([...new Set(names)])} cannot be reached.` : "";
  return `${paused} You still see the original, and LINGUA tries again by itself.`.trim();
}

/** Everything that is wrong at the moment, with its way out. Draws nothing when all is well. */
export function Problems({ sound, showNeeds }: { sound: Sound; showNeeds: boolean }) {
  const { status, running, active, start } = useSession();
  const { missing, error: checkError, refresh } = useSetup();
  const lost = running && sound === "lost";
  return (
    <div className="flex shrink-0 flex-col gap-2 empty:hidden">
      {!active && status.error && <ErrorNotice compact error={status.error} onRetry={() => void start()} />}
      {!active && checkError && <ErrorNotice compact error={checkError} onRetry={() => void refresh()} />}
      {running && status.offline && (
        <Warning icon={CloudOff} title="No internet connection." text={describeOffline(status)} />
      )}
      {lost && (
        <Warning
          icon={Unplug}
          title="No sound data arrives from Windows."
          text="Stop and start again, or listen to another source."
        />
      )}
      {running && status.capture?.warning && <Warning icon={TriangleAlert} title={status.capture.warning} />}
      {showNeeds && missing.map((state) => <SetupNeed key={state.service} state={state} />)}
    </div>
  );
}
