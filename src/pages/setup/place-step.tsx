import { KeyRound, Laptop, Plus } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ChoiceCards } from "@/components/controls/choice-cards";
import { ConnectionDialog } from "@/components/providers/connection-dialog";
import { ServiceChoice } from "@/components/providers/service-choice";
import { isLocal } from "@/components/providers/services";
import { SetupNeed } from "@/components/providers/setup-need";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { updateSection, useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import { Downloads } from "./downloads";
import { giveJobs, type PlaceControl } from "./place";
import type { WantedModels } from "./wanted-models";

export function PlaceStep({ control, wanted }: { control: PlaceControl; wanted: WantedModels }) {
  const { place, setPlace } = control;
  return (
    <>
      <ChoiceCards
        label={t("Where LINGUA works")}
        value={place}
        onChange={setPlace}
        className="grid-cols-2"
        options={[
          {
            value: "local",
            label: t("On this computer"),
            description: t(
              "Free, without an account and without internet. Nothing you watch leaves this computer. Needs a download.",
            ),
            picture: (
              <span className="flex items-center justify-between">
                <Laptop className="size-5" aria-hidden />
                <Badge tone="accent">{t("Recommended")}</Badge>
              </span>
            ),
          },
          {
            value: "account",
            label: t("With your own account"),
            description: t(
              "Less work for a slow computer. The provider receives what is said in the video, and may charge you for it.",
            ),
            picture: <KeyRound className="size-5" aria-hidden />,
          },
        ]}
      />
      {place === "local" ? <OnThisComputer wanted={wanted} /> : <WithAccount accounts={control.accounts} />}
    </>
  );
}

function OnThisComputer({ wanted }: { wanted: WantedModels }) {
  const { status, missing } = useSetup();
  const problems = missing.filter((state) => state.service !== "speech" && state.missingModels.length === 0);
  if (!status) return null;
  return (
    <>
      {problems.map((state) => (
        <SetupNeed key={state.service} state={state} offerChoice={false} />
      ))}
      {wanted.models.length === 0 && problems.length === 0 && (
        <p className="text-ink-2">{t("Everything that LINGUA needs is already on your computer.")}</p>
      )}
      <Downloads wanted={wanted} />
    </>
  );
}

/** The button that opened the dialog is gone with the first account. The focus goes to the lists in its place. */
function useFocusOnLists(ready: boolean) {
  const lists = useRef<HTMLDivElement>(null);
  const wasReady = useRef(ready);
  useEffect(() => {
    if (ready && !wasReady.current) lists.current?.querySelector<HTMLElement>("[role=radio][aria-checked=true]")?.focus();
    wasReady.current = ready;
  }, [ready]);
  return lists;
}

function WithAccount({ accounts }: { accounts: PlaceControl["accounts"] }) {
  const [adding, setAdding] = useState(false);
  const lists = useFocusOnLists(accounts.length > 0 && !adding);
  const localOnly = useSettings((settings) => settings.privacy.localOnly);
  const providers = useBackend((backend) => backend.providers);
  // A server on this computer is no online service.
  if (localOnly && !accounts.some((account) => isLocal(account))) {
    return (
      <Panel>
        <p className="font-medium">{t("Online services are switched off")}</p>
        <p className="mt-0.5 text-pretty text-ink-2">
          {t(
            "Your privacy settings keep everything on this computer. If you allow online services, the provider that you choose receives the sound or the text of the video.",
          )}
        </p>
        <Button className="mt-4" onClick={() => void updateSection("privacy", { localOnly: false })}>
          {t("Allow online services")}
        </Button>
      </Panel>
    );
  }
  return (
    <>
      {accounts.length === 0 ? (
        // As flat as the panel of the downloads, so that the button is visible in a small window.
        <Panel>
          <div className="flex flex-wrap items-start gap-x-4 gap-y-3">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-md border border-line bg-raised text-ink-2 shadow-raised">
              <KeyRound className="size-4.5" aria-hidden />
            </span>
            <div className="min-w-0 flex-1 basis-60">
              <h3 className="font-semibold text-md">{t("Add your account")}</h3>
              <p className="text-pretty text-ink-2 text-xs">
                {t(
                  "The provider gives you a key on its website. Paste it into LINGUA once, and Windows keeps it safe. A server of your own works as well, for example Ollama.",
                )}
              </p>
            </div>
            <Button variant="primary" icon={Plus} onClick={() => setAdding(true)}>
              {t("Add an account")}
            </Button>
          </div>
        </Panel>
      ) : (
        <div ref={lists} className="flex flex-col gap-5">
          <Panel title={t("Who recognises the speech")} padded={false}>
            <ServiceChoice service="recognition" />
          </Panel>
          <Panel title={t("Who translates")} padded={false}>
            <ServiceChoice service="translation" />
          </Panel>
        </div>
      )}
      {/* Stays open while the models of a new server are chosen, and by then the server is an account already. */}
      <ConnectionDialog
        open={adding}
        onOpenChange={setAdding}
        service="translation"
        onSaved={(connection) => void giveJobs(connection, providers.find(({ kind }) => kind === connection.kind))}
      />
    </>
  );
}
