import { DownloadPanel } from "@/components/models/download-panel";
import { SetupNeed } from "@/components/providers/setup-need";
import { t } from "@/i18n";
import { useSetup } from "@/stores/setup";

/** Before the first session there is no dialogue to show, so what is missing gets its place. */
export function Needs() {
  const { missing, missingModels, optionalModels } = useSetup();
  const others = missing.filter((state) => state.missingModels.length === 0);
  return (
    <section aria-label={t("Before you can start")} className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto">
      {others.map((state) => (
        <SetupNeed key={state.service} state={state} />
      ))}
      {missingModels.length > 0 && (
        <DownloadPanel modelIds={missingModels} optionalIds={optionalModels} className="shrink-0" />
      )}
    </section>
  );
}
