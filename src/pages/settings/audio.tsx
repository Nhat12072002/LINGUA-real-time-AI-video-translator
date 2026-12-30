import { CaptureSourceSetting } from "@/components/controls/capture-source";
import { OriginalSoundSetting, OutputDeviceSetting } from "@/components/controls/playback";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { Column } from "./column";
import { SeeAlso } from "./see-also";

export function AudioSection() {
  return (
    <Column>
      <Panel title={t("What LINGUA hears")} padded={false}>
        <CaptureSourceSetting />
      </Panel>
      <Panel title={t("What you hear")} padded={false}>
        <OutputDeviceSetting />
        <OriginalSoundSetting />
      </Panel>
      <SeeAlso labels={["Voice sensitivity", "Volume", "Wait before speaking"]} />
    </Column>
  );
}
