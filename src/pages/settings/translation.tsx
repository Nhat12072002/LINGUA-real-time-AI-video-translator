import { ContextLinesSetting, TranslationStyleSetting } from "@/components/controls/translation";
import { CapabilityMatrix } from "@/components/providers/capability-matrix";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { ServiceChoice } from "@/components/providers/service-choice";
import { Button } from "@/components/ui/button";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Switch } from "@/components/ui/switch";
import { t } from "@/i18n";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";
import { Column } from "./column";
import { SeeAlso } from "./see-also";

function GlossarySetting() {
  const [{ useGlossary }, setTranslation] = useSection("translation");
  const { name, supported, isSlower } = useTranslatorCapability("glossary");
  return (
    <SettingRow
      label={t("Use my glossary")}
      description={
        !supported
          ? t("{name} cannot use a glossary.", { name })
          : isSlower
            ? t(
                "Names and terms are translated the way you have written them down. A line with one of them takes longer, because only the large model knows your glossary.",
              )
            : t("Names and terms are translated the way you have written them down.")
      }
    >
      <div className="flex items-center gap-4">
        <Button size="sm" variant="ghost" onClick={() => navigate({ page: "glossary" })}>
          {t("Open glossary")}
        </Button>
        {supported ? (
          <Switch checked={useGlossary} onChange={(on) => void setTranslation({ useGlossary: on })} />
        ) : (
          <span className="text-ink-3">{t("Not available")}</span>
        )}
      </div>
    </SettingRow>
  );
}

export function TranslationSection() {
  return (
    <Column>
      <Panel title={t("Who translates")} padded={false}>
        <ServiceChoice service="translation" />
      </Panel>
      <Panel title={t("How it translates")} padded={false}>
        <TranslationStyleSetting />
        <ContextLinesSetting />
        <GlossarySetting />
      </Panel>
      <SeeAlso labels={["Languages", "Models on this computer", "Providers"]} />
      <Panel title={t("Compare translation providers")}>
        <CapabilityMatrix service="translation" />
      </Panel>
    </Column>
  );
}
