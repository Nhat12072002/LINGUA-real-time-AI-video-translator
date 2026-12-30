import { AudioLines, ChartNoAxesColumn, Download, FileText, History, KeyRound, SlidersHorizontal } from "lucide-react";
import { useState } from "react";
import { Caution } from "@/components/controls/setting";
import { PlaceBadge, PrivacyNote, ProviderMark } from "@/components/providers/provider-mark";
import {
  capitalize,
  chosenService,
  connectionName,
  joinWords,
  LOCAL_CONNECTION,
  nameJobs,
} from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/dialog";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { plural, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { ipc } from "@/lib/ipc";
import { showSuccess } from "@/lib/notify";
import { useAsync } from "@/lib/useAsync";
import { forgetSession } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { updateSettings, useSection } from "@/stores/settings";
import type { ServiceKind } from "@/types";
import { Column } from "./column";
import { InfoRow } from "./info-row";
import { SeeAlso } from "./see-also";
import { type UsedService, useUsedServices } from "./use-services";

const moveToThisComputer = (jobs: readonly ServiceKind[]) =>
  updateSettings((settings) => {
    const service = (job: ServiceKind) =>
      jobs.includes(job) ? { connectionId: LOCAL_CONNECTION, model: null } : chosenService(settings, job);
    return {
      recognition: { ...settings.recognition, service: service("recognition") },
      translation: { ...settings.translation, service: service("translation") },
      dubbing: { ...settings.dubbing, service: service("speech") },
    };
  });

function ServiceRow({ connection, provider, local, blocked, jobs }: UsedService) {
  return (
    <li className="flex gap-3.5 border-line border-t px-5 py-3.5 first:border-t-0">
      <ProviderMark kind={connection.kind} name={connection.name} />
      <div className="min-w-0 flex-1">
        <p className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
          <span className="wrap-anywhere min-w-0 font-medium">{connectionName(connection)}</span>
          <PlaceBadge kind={connection.kind} local={local} />
          <span className="text-ink-3 text-xs">{capitalize(nameJobs(jobs))}</span>
        </p>
        {blocked ? (
          <p className="mt-1 text-warning text-xs">{t("Not allowed by the switch below. Nothing is sent.")}</p>
        ) : (
          <>
            <PrivacyNote local={local} text={fromBackend(provider.privacyNote)} className="mt-1" />
            {/* The note speaks of everything that the provider can do. Only recognition needs the sound. */}
            {!local && !jobs.includes("recognition") && (
              <p className="mt-1 pl-5.5 text-ink-2 text-xs">
                {t("For you it does no recognition, so it gets text but no sound.")}
              </p>
            )}
          </>
        )}
      </div>
    </li>
  );
}

function Destinations() {
  const services = useUsedServices();
  const [{ localOnly }, setPrivacy] = useSection("privacy");
  const cloud = services.filter(({ local }) => !local);
  const blocked = cloud.filter((service) => service.blocked);
  const names = joinWords([...new Set(cloud.map(({ connection }) => connectionName(connection)))]);
  const stopped = blocked.flatMap(({ jobs }) => jobs);
  return (
    <Panel
      title={t("Where sound and text go")}
      description={
        cloud.length === 0
          ? t("Your current providers work on this computer. Nothing leaves it.")
          : blocked.length > 0
            ? t("Nothing leaves this computer.")
            : plural(
                cloud.length,
                "While a session runs, {names} gets data from you.",
                "While a session runs, {names} get data from you.",
                { names },
              )
      }
      padded={false}
    >
      <ul>
        {services.map((service) => (
          <ServiceRow key={service.connection.id} {...service} />
        ))}
      </ul>
      <SettingRow
        label={t("Keep everything on this computer")}
        className="first:border-t"
        description={
          <>
            {t("LINGUA refuses every online service, also in a running session.")}
            {!localOnly && cloud.length > 0 && (
              <div className="mt-1">
                <Caution>
                  {t("You can then no longer use {names} for {jobs}.", {
                    names,
                    jobs: nameJobs(cloud.flatMap(({ jobs }) => jobs)),
                  })}
                </Caution>
              </div>
            )}
          </>
        }
      >
        <Switch checked={localOnly} onChange={(on) => void setPrivacy({ localOnly: on })} />
      </SettingRow>
      {stopped.length > 0 && (
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-line border-t px-5 py-3.5 text-xs">
          <div className="min-w-0 flex-1 basis-60">
            <Caution>
              {t("No provider is left for {jobs}. LINGUA can do it with models on this computer.", {
                jobs: nameJobs(stopped),
              })}
            </Caution>
          </div>
          <Button size="sm" onClick={() => void moveToThisComputer(stopped)}>
            {t("Use this computer")}
          </Button>
        </div>
      )}
    </Panel>
  );
}

const PERIODS = [7, 30, 90, 365];

/** The entry of the list, the question before it deletes something, and what it does. */
const describePeriod = (days: number) =>
  days === 365
    ? {
        label: t("After a year"),
        question: t("Delete sessions after a year?"),
        consequence: t(
          "Every session that is older than a year is deleted now, with its transcript. Newer ones follow when they reach that age. This cannot be undone.",
        ),
      }
    : {
        label: plural(days, "After {count} day", "After {count} days"),
        question: plural(days, "Delete sessions after {count} day?", "Delete sessions after {count} days?"),
        consequence: plural(
          days,
          "Every session that is older than {count} day is deleted now, with its transcript. Newer ones follow when they reach that age. This cannot be undone.",
          "Every session that is older than {count} days is deleted now, with its transcript. Newer ones follow when they reach that age. This cannot be undone.",
        ),
      };

function OldSessions({ saved, onDeleted }: { saved: number; onDeleted: () => void }) {
  const [{ historyDays }, setPrivacy] = useSection("privacy");
  const [asked, setAsked] = useState<number | null>(null);
  const periods = [...new Set([...PERIODS, ...(historyDays === null ? [] : [historyDays])])].toSorted((a, b) => a - b);
  const { question, consequence } = describePeriod(asked ?? 0);

  const apply = async (days: number | null) => {
    if (await setPrivacy({ historyDays: days })) onDeleted();
  };
  /**
   * The list closes first, and one timer later it has given the focus back. Otherwise the Enter that chose the
   * entry would press "Cancel" in the question, and the focus would be lost after it.
   */
  const ask = (days: number) => setTimeout(() => setTimeout(() => setAsked(days)));
  const choose = (days: number | null) => {
    // A shorter time deletes sessions at once.
    if (days !== null && saved > 0 && (historyDays === null || days < historyDays)) ask(days);
    else void apply(days);
  };
  return (
    <SettingRow
      label={t("Delete old sessions")}
      description={t("LINGUA looks for them at every start of a session and deletes them for good.")}
    >
      <Select
        value={historyDays}
        onChange={choose}
        options={[
          { value: null, label: t("Never##old sessions are deleted") },
          ...periods.map((days) => ({ value: days, label: describePeriod(days).label })),
        ]}
      />
      <ConfirmDialog
        open={asked !== null}
        onOpenChange={(open) => !open && setAsked(null)}
        title={question}
        description={consequence}
        confirmLabel={t("Delete old sessions")}
        danger
        onConfirm={() => apply(asked)}
      />
    </SettingRow>
  );
}

function HistoryPanel() {
  const [{ saveHistory }, setPrivacy] = useSection("privacy");
  const { active } = useSession();
  // A session that ends adds itself to the history.
  const { data, error, reload } = useAsync(async () => (await ipc.listSessions({ limit: 1 })).total, [active], {
    keepData: true,
  });
  /** Switched on, it also keeps the session that has just ended. Switched off, it forgets the one that runs. */
  const save = async (on: boolean) => {
    if (await setPrivacy({ saveHistory: on })) reload();
  };
  const saved = data ?? 0;
  const amount = plural(saved, "{count} session is saved.", "{count} sessions are saved.");
  const reason = active ? t("Stop the running session first.") : saved === 0 ? t("Nothing is saved.") : null;

  const deleteAll = async () => {
    await ipc.deleteAllSessions();
    forgetSession(null);
    reload();
    showSuccess(t("The history is empty"));
  };
  return (
    <Panel title={t("History")} padded={false}>
      <SettingRow
        label={t("Save the history")}
        description={
          <>
            {saveHistory
              ? t(
                  "The text of every session is kept on this computer, so that you can read, correct and export it later.",
                )
              : t(
                  "A transcript is gone when the next session starts or you quit LINGUA. Sessions that are already saved stay.",
                )}
            {active && saveHistory && (
              <div className="mt-1">{t("Switch it off now, and the running session is not saved either.")}</div>
            )}
          </>
        }
      >
        <Switch checked={saveHistory} onChange={(on) => void save(on)} />
      </SettingRow>
      <OldSessions saved={saved} onDeleted={reload} />
      <SettingRow
        label={t("Delete the whole history")}
        description={data === undefined ? t("All sessions with their transcripts and speakers.") : (reason ?? amount)}
        error={fromBackend(error?.message)}
      >
        <ConfirmDialog
          trigger={
            <Button size="sm" disabled={reason !== null}>
              {t("Delete history")}
            </Button>
          }
          title={t("Delete the whole history?")}
          description={plural(
            saved,
            "{count} session is saved. It is deleted with its transcript, your corrections and the names of the speakers. Your settings and your glossary stay. This cannot be undone.",
            "{count} sessions are saved. They are deleted with their transcripts, your corrections and the names of the speakers. Your settings and your glossary stay. This cannot be undone.",
          )}
          confirmLabel={t("Delete history")}
          danger
          onConfirm={deleteAll}
        />
      </SettingRow>
    </Panel>
  );
}

function Stored() {
  const [{ saveHistory }] = useSection("privacy");
  return (
    <Panel title={t("What LINGUA stores")} padded={false}>
      <InfoRow icon={AudioLines} title={t("Sound: never")}>
        {t("It is only in memory while LINGUA works with it, and never on the disk.")}
      </InfoRow>
      <InfoRow icon={History} title={saveHistory ? t("Transcripts: on this computer") : t("Transcripts: not saved")}>
        {saveHistory
          ? t("Original, translation, times and the names of speakers. They are in the data folder.")
          : t("The history is switched off. The last session is only in memory.")}
      </InfoRow>
      <InfoRow icon={SlidersHorizontal} title={t("Settings, glossary and favourite voices: on this computer")}>
        {t("They are in the data folder as well.")}
      </InfoRow>
      <InfoRow icon={KeyRound} title={t("API keys: in Windows")}>
        {t(
          "The Credential Manager of Windows keeps them for your user account. They go only to the provider they belong to.",
        )}
      </InfoRow>
      <InfoRow icon={FileText} title={t("Technical logs: on this computer")}>
        {t(
          "They help to find errors. They contain neither keys nor anything that was said. Nobody gets them unless you send them.",
        )}
      </InfoRow>
      <InfoRow icon={Download} title={t("Downloads: only when you ask for them")}>
        {t(
          "Models come from Hugging Face and GitHub, and the quick translation from the store of Mozilla at Google. These servers see your IP address, as with every download.",
        )}
      </InfoRow>
      <InfoRow icon={ChartNoAxesColumn} title={t("Analytics: none")}>
        {t(
          "LINGUA does not count what you do and reports nothing to anybody. The numbers on the dashboard come from your own history.",
        )}
      </InfoRow>
    </Panel>
  );
}

export function PrivacySection() {
  return (
    <Column>
      <Destinations />
      <HistoryPanel />
      <Stored />
      <SeeAlso labels={["Providers", "Settings and history", "Technical logs"]} />
    </Column>
  );
}
