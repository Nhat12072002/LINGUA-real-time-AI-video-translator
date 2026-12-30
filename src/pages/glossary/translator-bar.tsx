import { BookCheck, BookX, TriangleAlert } from "lucide-react";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { joinWords } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { ModelDownload } from "@/components/voices/model-download";
import { sentenceGap, t } from "@/i18n";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";

/** Says in one sentence who uses the glossary, with the switch for all entries. */
export function TranslatorBar() {
  const [{ useGlossary: used }, setTranslation] = useSection("translation");
  const { name, supported, others, download } = useTranslatorCapability("glossary");
  const Icon = !supported ? TriangleAlert : used ? BookCheck : BookX;
  return (
    <div className="flex min-h-13 shrink-0 items-center gap-3 rounded-lg border border-line bg-surface py-2 pr-4 pl-4 shadow-panel">
      <Icon className={supported ? "size-4.5 shrink-0 text-ink-2" : "size-4.5 shrink-0 text-warning"} aria-hidden />
      <p className="min-w-0 flex-1 text-pretty">
        {!supported ? (
          <>
            <span className="font-medium">
              {t("{name} cannot use a glossary, so these entries have no effect.", { name })}
            </span>
            {sentenceGap()}
            {others.length > 0 && (
              <span className="text-ink-2">{t("It works with {names}.", { names: joinWords(others, "or") })}</span>
            )}
          </>
        ) : used ? (
          <>
            <span className="font-medium">{t("{name} translates with your glossary.", { name })}</span>
            {sentenceGap()}
            <span className="text-ink-2">{t("A change counts from the next line on.")}</span>
          </>
        ) : (
          <>
            <span className="font-medium">{t("The glossary is switched off.")}</span>
            {sentenceGap()}
            <span className="text-ink-2">{t("{name} translates every word on its own.", { name })}</span>
          </>
        )}
      </p>
      {supported ? (
        <Switch
          label={t("Use the glossary")}
          checked={used}
          onChange={(next) => void setTranslation({ useGlossary: next })}
        />
      ) : download ? (
        <ModelDownload modelId={download.id} className="w-56 shrink-0" />
      ) : (
        <Button size="sm" onClick={() => navigate({ page: "settings", section: "translation" })}>
          {t("Change translator")}
        </Button>
      )}
    </div>
  );
}
