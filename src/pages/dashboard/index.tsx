import { LanguageOffer } from "@/components/interface-language";
import { SpeedOffer } from "@/components/models/speed-offer";
import { Page } from "@/components/page";
import { t } from "@/i18n";
import { ipc } from "@/lib/ipc";
import { useAsync } from "@/lib/useAsync";
import { useSession } from "@/stores/session";
import { FavoriteVoices } from "./favorite-voices";
import { ProvidersPanel } from "./providers-panel";
import { RecentSessions } from "./recent-sessions";
import { RunningCard } from "./running-card";
import { StartCard } from "./start-card";
import { Usage } from "./usage";

/** One more than the list shows, because the running session is one of them and has its own place. */
const SESSIONS = 6;

export default function DashboardPage() {
  const { active, status } = useSession();
  // A session that has just ended belongs into the list and into the numbers.
  const sessions = useAsync(() => ipc.listSessions({ limit: SESSIONS }), [active], { keepData: true });
  const statistics = useAsync(ipc.statistics, [active], { keepData: true });
  const ended = sessions.data?.sessions.filter((session) => !active || session.id !== status.sessionId);

  return (
    <Page title={t("Dashboard")} description={t("Start a translation, or go back to an earlier one.")}>
      {!active && <LanguageOffer />}
      {active ? <RunningCard /> : <StartCard sessions={ended ?? (sessions.error ? [] : undefined)} />}
      {!active && <SpeedOffer />}
      <div className="grid grid-cols-[minmax(0,1fr)_minmax(270px,320px)] items-start gap-5">
        <div className="flex min-w-0 flex-col gap-5">
          <RecentSessions sessions={ended?.slice(0, SESSIONS - 1)} error={sessions.error} onRetry={sessions.reload} />
          <Usage statistics={statistics.data} error={statistics.error} onRetry={statistics.reload} />
        </div>
        <div className="flex min-w-0 flex-col gap-5">
          <ProvidersPanel />
          <FavoriteVoices />
        </div>
      </div>
    </Page>
  );
}
