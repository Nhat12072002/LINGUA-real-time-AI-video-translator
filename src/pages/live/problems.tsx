import { CloudOff, TriangleAlert, Unplug, type LucideIcon } from "lucide-react";
import { joinWords } from "@/components/providers/services";
import { SetupNeed } from "@/components/providers/setup-need";
import { ErrorNotice } from "@/components/ui/error-notice";
import { plural, sentenceGap, sentences, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useSession } from "@/stores/session";
import { useSetup } from "@/stores/setup";
import type { EngineStatus } from "@/types";
import type { Sound } from "./sound";

function Warning({ icon: Icon, title, text }: { icon: LucideIcon; title: string; text?: string }) {
  return (
    <div role="status" className="flex items-start gap-3 rounded-lg border border-warning/30 bg-warning/8 px-4 py-2.5">
      <Icon className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
      <p className="min-w-0 text-pretty">
        <span className="font-medium">{title}</span>
        {sentenceGap()}
        {text && <span className="text-ink-2">{text}</span>}
      </p>
    </div>
  );
}

/** What stands still without the internet, and what goes on. */
function describeOffline({ recognition, translation, speech }: EngineStatus): string {
  if (recognition && !recognition.isLocal) {
    return t("{service} cannot be reached, so no new lines appear. LINGUA keeps listening and tries again.", {
      service: recognition.name,
    });
  }
  const online = [translation, speech].flatMap((service) => (service && !service.isLocal ? [service.name] : []));
  const names = [...new Set(online)];
  return sentences(
    names.length > 0 &&
      plural(names.length, "{names} cannot be reached.", "{names} cannot be reached.", { names: joinWords(names) }),
    t("You still see the original, and LINGUA tries again by itself."),
  );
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
        <Warning icon={CloudOff} title={t("No internet connection.")} text={describeOffline(status)} />
      )}
      {lost && (
        <Warning
          icon={Unplug}
          title={t("No sound data arrives from Windows.")}
          text={t("Stop and start again, or listen to another source.")}
        />
      )}
      {running && status.capture?.warning && (
        <Warning icon={TriangleAlert} title={fromBackend(status.capture.warning)} />
      )}
      {showNeeds && missing.map((state) => <SetupNeed key={state.service} state={state} />)}
    </div>
  );
}
