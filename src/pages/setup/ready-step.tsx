import { Cloud, FileText, type LucideIcon, Radio, ShieldCheck } from "lucide-react";
import type { ReactNode } from "react";
import { keysOf, SHORTCUT_TEXTS } from "@/components/controls/shortcuts";
import { chosenService, isLocal } from "@/components/providers/services";
import { SetupNeed } from "@/components/providers/setup-need";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Kbd } from "@/components/ui/kbd";
import { Panel } from "@/components/ui/panel";
import { plural, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { requiredServices, useSetup } from "@/stores/setup";
import type { ShortcutAction } from "@/types";
import { Downloads } from "./downloads";
import type { WantedModels } from "./wanted-models";

/** The ones that help while a video fills the screen. The others are in the settings. */
const SHOWN_SHORTCUTS: readonly ShortcutAction[] = ["toggle_listening", "toggle_overlay", "cycle_mode"];

export function ReadyStep({ wanted }: { wanted: WantedModels }) {
  const { missing, error, refresh } = useSetup();
  const problems = missing.filter((state) => state.missingModels.length === 0);
  return (
    <>
      {error && <ErrorNotice error={error} onRetry={() => void refresh()} />}
      {problems.map((state) => (
        <SetupNeed key={state.service} state={state} />
      ))}
      <Downloads wanted={wanted} />
      <div className="grid grid-cols-2 items-start gap-5">
        <Shortcuts />
        <Privacy />
      </div>
    </>
  );
}

function Shortcuts() {
  const shortcuts = useSettings((settings) => settings.shortcuts);
  const shown = SHOWN_SHORTCUTS.map((action) => ({ action, keys: keysOf(shortcuts, action) })).filter(({ keys }) => keys);
  if (shown.length === 0) return null;
  return (
    <Panel title={t("Shortcuts")} description={t("They also work while you watch the video.")}>
      <dl className="flex flex-col gap-3">
        {shown.map(({ action, keys }) => (
          <div key={action} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
            <dt>{tr(SHORTCUT_TEXTS[action].label)}</dt>
            <dd>
              <Kbd keys={keys} />
            </dd>
          </div>
        ))}
      </dl>
    </Panel>
  );
}

/** What the chosen services receive, in the words of their providers. */
function usePrivacyNotes(): string[] {
  const settings = useSettings((all) => all);
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  const { status } = useSetup();
  const notes = requiredServices(settings.features).flatMap((service) => {
    // The voice of a language can belong to another provider than the general choice, and only the backend knows.
    const id = status?.[service].provider?.connectionId ?? chosenService(settings, service).connectionId;
    const connection = connections.find((entry) => entry.id === id);
    const provider = providers.find((entry) => entry.kind === connection?.kind);
    return connection && provider && !isLocal(connection, provider) ? [provider.privacyNote] : [];
  });
  return [...new Set(notes)];
}

function useHistoryNote(): string {
  const { saveHistory, historyDays } = useSettings((settings) => settings.privacy);
  if (!saveHistory) return t("Neither the sound nor the text is saved.");
  if (historyDays === null) {
    return t("The sound is never saved. The text stays in your history on this computer until you delete it.");
  }
  return plural(
    historyDays,
    "The sound is never saved. The text stays in your history on this computer for one day.",
    "The sound is never saved. The text stays in your history on this computer for {count} days.",
  );
}

function Privacy() {
  const notes = usePrivacyNotes();
  const historyNote = useHistoryNote();
  return (
    <Panel title={t("What happens with the sound")}>
      <ul className="flex flex-col gap-3">
        <Fact icon={Radio}>
          {t("LINGUA listens only while you translate. The top of the window shows it, with a button to stop.")}
        </Fact>
        {notes.length === 0 && <Fact icon={ShieldCheck}>{t("Sound and text never leave this computer.")}</Fact>}
        {notes.map((note) => (
          <Fact key={note} icon={Cloud}>
            {fromBackend(note)}
          </Fact>
        ))}
        <Fact icon={FileText}>{historyNote}</Fact>
      </ul>
    </Panel>
  );
}

const Fact = ({ icon: Icon, children }: { icon: LucideIcon; children: ReactNode }) => (
  <li className="flex gap-2.5">
    <Icon className="mt-0.5 size-4 shrink-0 text-ink-2" aria-hidden />
    <span className="min-w-0 text-pretty">{children}</span>
  </li>
);
